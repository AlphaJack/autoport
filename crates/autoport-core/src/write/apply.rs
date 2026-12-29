//! Checks a component's raw ranges against the player's own title files and loads the bytes to
//! serve.

use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use bytes::Bytes;
use sha2::{Digest, Sha256};

use crate::cache::Cache;
use crate::error::{self, FileError};
use crate::files::{Files, Host};
use crate::model::{Component, DataRef, Failure, MadeOver, Pack, Range, Refusal};
use crate::span::Span;

/// Why a range can't be served: the title or the pack can't be read, or their bytes don't match.
#[derive(Debug)]
pub enum Error {
    /// A file can't be opened or read.
    File(FileError),
    /// A range does not fit in memory.
    RangeTooLarge,
    /// A file ends before the range does.
    ReadAt {
        path: PathBuf,
        offset: u64,
        source: io::Error,
    },
    /// A pack's zlib data does not inflate.
    Inflate(io::Error),
    /// A decoded resource, not raw bytes.
    Decoded,
    /// A title file is not in the title folder.
    NotFound(String),
    /// A title file is not the size the pack was made for.
    FileSize { file: String, size: u64, stock: u64 },
    /// A title file is not the stock file the pack was made for.
    NotStockFile(String),
    /// The pack's data is not as long as its range.
    DataSize {
        file: String,
        offset: u64,
        data: usize,
        len: u64,
    },
    /// The title's bytes are neither the stock ones nor the pack's.
    NotStock {
        file: String,
        offset: u64,
        /// The title's bytes there are all zero.
        zero: bool,
    },
    /// The pack's bytes are not the ones it records.
    Damaged { file: String, offset: u64 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(e) => write!(f, "{e}"),
            Self::Inflate(e) => write!(f, "{e}"),
            Self::RangeTooLarge => f.write_str("range too large"),
            Self::ReadAt {
                path,
                offset,
                source,
            } => write!(f, "{} at 0x{offset:x}: {source}", path.display()),
            Self::Decoded => f.write_str("decoded resources can't be served as raw bytes yet"),
            Self::NotFound(file) => write!(f, "{file} not found in the title folder"),
            Self::FileSize { file, size, stock } => write!(
                f,
                "{file} is {size} bytes, the pack was made for {stock} (another title version)"
            ),
            Self::NotStockFile(file) => {
                write!(f, "{file} is not the stock file the pack was made for")
            }
            Self::DataSize {
                file,
                offset,
                data,
                len,
            } => write!(
                f,
                "{file} at 0x{offset:x}: pack data is {data} bytes, range is {len}"
            ),
            Self::NotStock {
                file,
                offset,
                zero: true,
            } => write!(
                f,
                "{file} at 0x{offset:x} is not the stock data the pack was made for: the title's bytes are all zero here (incomplete copy?)"
            ),
            Self::NotStock { file, offset, .. } => write!(
                f,
                "{file} at 0x{offset:x} is not the stock data the pack was made for (another title version, or another tool changed the file)"
            ),
            Self::Damaged { file, offset } => {
                write!(f, "{file} at 0x{offset:x}: the pack's data is damaged")
            }
        }
    }
}

impl std::error::Error for Error {}

/// Bytes to serve for reads of `file` at `offset`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serve {
    pub file: String,
    pub offset: u64,
    pub bytes: Bytes,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub serve: Vec<Serve>,
    /// Ranges whose bytes on disk already are the pack's (installed with its own installer).
    pub already_on_disk: usize,
}

fn read_at(fs: &dyn Files, path: &Path, span: Span<u64>) -> Result<Bytes, Error> {
    let Span { at: offset, len } = span;
    let len = usize::try_from(len).map_err(|_| Error::RangeTooLarge)?;
    fs.read_at(path, offset, len)
        .map_err(|source| Error::ReadAt {
            path: path.to_path_buf(),
            offset,
            source,
        })
}

/// The bytes a pack stores for a range.
///
/// # Errors
/// The pack file cannot be read there, or its zlib data does not inflate.
pub fn load(fs: &dyn Files, data: &DataRef) -> Result<Bytes, Error> {
    let stored = read_at(
        fs,
        &data.path,
        Span {
            at: data.offset,
            len: data.len,
        },
    )?;
    if !data.zlib {
        return Ok(stored);
    }
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(&stored[..])
        .read_to_end(&mut out)
        .map_err(Error::Inflate)?;
    Ok(out.into())
}

/// All of `raw` (a component's cars' ranges, [`crate::ir::Car::raw`]), checked against
/// `title_dir`, or why they can't load.
///
/// A car is all or nothing: one range that doesn't match stops the whole component. `cache` keeps
/// the whole-file checks some packs need, so a title file is read whole once, not at every start.
///
/// # Errors
/// A title file is missing, or a range's bytes are neither the stock ones nor the pack's.
pub fn prepare<'a>(
    host: &dyn Host,
    raw: impl IntoIterator<Item = &'a Range>,
    title_dir: &Path,
    cache: Cache<'_>,
) -> Result<Prepared, Error> {
    let mut out = Prepared::default();
    for r in raw {
        check(host, r, title_dir, cache, &mut out)?;
    }
    Ok(out)
}

fn not_stock(r: &Range, now: &[u8]) -> Error {
    Error::NotStock {
        file: r.file.clone(),
        offset: r.offset,
        zero: !now.is_empty() && now.iter().all(|&b| b == 0),
    }
}

/// The bytes a range serves, by SHA-256: recorded, or hashed from the pack's data (not for a
/// delta, whose result depends on the title).
fn new_hash(fs: &dyn Files, r: &Range) -> Option<[u8; 32]> {
    r.new_sha256.or_else(|| {
        (!r.data.xor)
            .then(|| load(fs, &r.data).ok())
            .flatten()
            .map(|b| Sha256::digest(&b).into())
    })
}

/// The other pack whose output a range of `c` (in pack `me`) expects as the title's own bytes.
///
/// As `id / label`: the pack was made with that one installed, so it fails on a stock title.
#[must_use]
pub fn made_over(fs: &dyn Files, packs: &[Pack], me: usize, c: &Component) -> Option<String> {
    for r in &c.ranges {
        let Some(old) = r.old_sha256 else { continue };
        for (i, p) in packs.iter().enumerate() {
            if i == me {
                continue;
            }
            for oc in &p.components {
                let hit = oc.ranges.iter().any(|o| {
                    (o.file.as_str(), o.offset, o.len) == (r.file.as_str(), r.offset, r.len)
                        && new_hash(fs, o) == Some(old)
                });
                if hit {
                    return Some(format!("{} / {}", p.id, oc.label));
                }
            }
        }
    }
    None
}

/// `error` with the pack `c` was made over named, when there is one ([`made_over`]).
#[must_use]
pub fn explain(
    fs: &dyn Files,
    error: impl fmt::Display,
    packs: &[Pack],
    me: usize,
    c: &Component,
) -> String {
    match made_over(fs, packs, me, c) {
        Some(pack) => MadeOver { error, pack }.to_string(),
        None => error.to_string(),
    }
}

/// Why `c` (in pack `me`) is refused after `error`: with the pack it was made over, when there is
/// one ([`made_over`]).
#[must_use]
pub fn refusal(
    fs: &dyn Files,
    error: impl Into<Failure>,
    packs: &[Pack],
    me: usize,
    c: &Component,
) -> Refusal {
    let error = error.into();
    match made_over(fs, packs, me, c) {
        Some(pack) => Refusal::MadeOver(MadeOver { error, pack }),
        None => Refusal::Failed(error),
    }
}

fn check(
    host: &dyn Host,
    r: &Range,
    title_dir: &Path,
    cache: Cache<'_>,
    out: &mut Prepared,
) -> Result<(), Error> {
    if !r.raw {
        return Err(Error::Decoded);
    }
    let path = crate::read::title::find_title_file(host, title_dir, &r.file)
        .ok_or_else(|| Error::NotFound(r.file.clone()))?;
    if let Some(stock) = r.file_stock {
        let meta = host
            .meta(&path)
            .map_err(error::at(&path))
            .map_err(Error::File)?;
        let size = meta.len;
        if size != stock.size {
            return Err(Error::FileSize {
                file: r.file.clone(),
                size,
                stock: stock.size,
            });
        }
        if let Some(sha) = stock.sha256 {
            whole_file_check(host, &path, &sha, cache)
                .map_err(|e| e.map_or_else(|| Error::NotStockFile(r.file.clone()), Error::File))?;
        }
    }
    let now = read_at(
        host,
        &path,
        Span {
            at: r.offset,
            len: r.len,
        },
    )?;
    let sha = |b: &[u8]| -> [u8; 32] { Sha256::digest(b).into() };
    let stored = load(host, &r.data)?;
    if stored.len() as u64 != r.len {
        return Err(Error::DataSize {
            file: r.file.clone(),
            offset: r.offset,
            data: stored.len(),
            len: r.len,
        });
    }
    let on_disk = if r.data.xor {
        r.new_sha256.is_some_and(|n| sha(&now) == n)
    } else {
        now == stored
    };
    if on_disk {
        out.already_on_disk += 1;
        return Ok(());
    }
    if r.old_sha256.is_some_and(|old| sha(&now) != old) {
        return Err(not_stock(r, &now));
    }
    let bytes = if r.data.xor {
        now.iter()
            .zip(stored.iter())
            .map(|(a, b)| a ^ b)
            .collect::<Vec<u8>>()
            .into()
    } else {
        stored
    };
    if r.new_sha256.is_some_and(|n| sha(&bytes) != n) {
        return Err(if r.data.xor {
            not_stock(r, &now)
        } else {
            Error::Damaged {
                file: r.file.clone(),
                offset: r.offset,
            }
        });
    }
    out.serve.push(Serve {
        file: r.file.clone(),
        offset: r.offset,
        bytes,
    });
    Ok(())
}

/// File with the whole-file checks already passed: `sha256 size mtime_ns path` per line.
const HASHES: &str = "title-hashes.tsv";

/// Bytes read at a time to hash a whole file.
const READ_CHUNK: usize = 1 << 20;

/// Whether `path` hashes to `sha`, reading the whole file only when its size or date changed
/// since it last passed. `Err(None)`: it does not match; `Err(Some(_))`: it could not be read.
fn whole_file_check(
    host: &dyn Host,
    path: &Path,
    sha: &[u8; 32],
    cache: Cache<'_>,
) -> Result<(), Option<FileError>> {
    let unreadable = |e| Some(error::at(path)(e));
    let meta = host.meta(path).map_err(unreadable)?;
    let stamp = meta.modified_nanos();
    let line = format!("{}\t{}\t{stamp}\t{}", hex(sha), meta.len, path.display());
    let file = cache.join(HASHES);
    let mut passed = host.read_string(&file).unwrap_or_default();
    if passed.lines().any(|l| l == line) {
        return Ok(());
    }
    let mut f = host.open(path).map_err(unreadable)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let n = f.read(&mut buf).map_err(unreadable)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    if h.finalize().as_slice() != sha {
        return Err(None);
    }
    passed.push_str(&line);
    passed.push('\n');
    // a cache: not kept, the file is hashed again next time
    crate::files::write(host, &file, passed).ok();
    Ok(())
}

pub(crate) fn hex(b: &[u8]) -> String {
    use std::fmt::Write;
    b.iter().fold(String::new(), |mut s, x| {
        write!(s, "{x:02x}").ok();
        s
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Memory;
    use crate::model::Format;

    #[test]
    fn checks_against_title() {
        let host = Memory::new();
        let dir = PathBuf::from("apply");
        let levels = dir.join("Title").join("Levels.RPF");
        host.put(&levels, *b"0123456789");
        host.put(&dir.join("pack.bin"), *b"..AB..");
        let mut c = Component::new(Format::RangeDat, PathBuf::new(), "t");
        let range = |old: &[u8]| Range {
            file: "levels.rpf".into(),
            offset: 4,
            len: 2,
            raw: true,
            old_sha256: Some(Sha256::digest(old).into()),
            new_sha256: None,
            file_stock: None,
            table: false,
            data: DataRef {
                path: dir.join("pack.bin"),
                offset: 2,
                len: 2,
                zlib: false,
                xor: false,
            },
        };
        c.ranges = vec![range(b"45")];
        let p = prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).unwrap();
        assert_eq!(
            p.serve,
            vec![Serve {
                file: "levels.rpf".into(),
                offset: 4,
                bytes: b"AB".to_vec().into()
            }]
        );
        c.ranges = vec![range(b"zz")];
        assert!(prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).is_err());
        // A hole of a sparse copy reads as zeros.
        host.put(&levels, *b"0123\x00\x006789");
        let e = prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).unwrap_err();
        assert!(e.to_string().contains("all zero here"), "{e}");
        // Made with another pack installed: its "stock" bytes are that pack's.
        let mut other = Component::new(Format::RangeDat, PathBuf::new(), "first");
        other.ranges = vec![range(b"45")];
        let mut over = Component::new(Format::RangeDat, PathBuf::new(), "second");
        over.ranges = vec![range(b"AB")];
        let pack = |id: &str, c: Component| Pack {
            id: id.into(),
            root: PathBuf::new(),
            components: vec![c],
            skipped: Vec::new(),
            errors: Vec::new(),
        };
        let packs = vec![pack("a", other), pack("b", over.clone())];
        assert_eq!(
            made_over(&host, &packs, 1, &over).as_deref(),
            Some("a / first")
        );
        assert_eq!(made_over(&host, &packs, 0, &packs[0].components[0]), None);
        host.put(&levels, *b"0123AB6789");
        assert_eq!(
            prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir))
                .unwrap()
                .already_on_disk,
            1
        );
    }

    #[test]
    fn xor_delta_and_whole_file() {
        let host = Memory::new();
        let dir = PathBuf::from("xor");
        let stock = b"0123456789";
        let packs = dir.join("Title").join("packs.rpf");
        host.put(&packs, *stock);
        host.put(&dir.join("d.pmdelta"), [1u8, 1]);
        let mut c = Component::new(Format::XorDelta, PathBuf::new(), "t");
        let range = |sha: [u8; 32]| Range {
            file: "packs.rpf".into(),
            offset: 2,
            len: 2,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: Some(crate::model::FileStock {
                size: 10,
                sha256: Some(sha),
            }),
            table: false,
            data: DataRef {
                path: dir.join("d.pmdelta"),
                offset: 0,
                len: 2,
                zlib: false,
                xor: true,
            },
        };
        c.ranges = vec![range(Sha256::digest(stock).into())];
        let p = prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).unwrap();
        assert_eq!(p.serve[0].bytes, b"32".to_vec());
        assert!(
            host.read_string(&dir.join(HASHES))
                .unwrap()
                .starts_with(&hex(&Sha256::digest(stock)))
        );
        // Passed once: the cache answers while the file's size and date stay.
        assert!(prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).is_ok());
        c.ranges = vec![range([0; 32])];
        assert!(prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).is_err());

        // A range checked by its own hashes: stock, or already the result.
        let mut r = range([0; 32]);
        r.file_stock = None;
        r.old_sha256 = Some(Sha256::digest(b"23").into());
        r.new_sha256 = Some(Sha256::digest(b"32").into());
        c.ranges = vec![r];
        assert_eq!(
            prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir))
                .unwrap()
                .serve[0]
                .bytes,
            b"32".to_vec()
        );
        host.put(&packs, *b"0132456789");
        assert_eq!(
            prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir))
                .unwrap()
                .already_on_disk,
            1
        );
        host.put(&packs, *b"01xx456789");
        assert!(prepare(&host, &c.ranges, &dir.join("Title"), Cache(&dir)).is_err());
    }
}
