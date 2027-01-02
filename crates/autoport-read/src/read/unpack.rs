//! Archives dropped in the packs folder (zip, 7z, rar, and VI Car Studio's one-file mods) are
//! unpacked once into a cache folder, read and written through the host ([`Host`]) a file at a time.
//!
//! Archives are untrusted: entry names that leave the destination are refused, links are not
//! created, and the total size and entry count are bounded.

use std::io::{self, Read, Write as _};
use std::path::{Component as PathPart, Path, PathBuf};

/// Total bytes one archive may unpack to.
pub const MAX_TOTAL: u64 = 16 << 30;
/// Entries one archive may hold.
pub const MAX_ENTRIES: usize = 200_000;
const DONE: &str = ".autoport-unpacked";

use autoport_ir::cache::Cache;
use autoport_ir::error::FileError;
use autoport_ir::files::{Changes, Files, Host, Op, ReadSeek, Sink};

mod one_file;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a zip, 7z or rar archive or a one-file mod")]
    NotArchive,
    /// A one-file mod's stream does not start with `vcs1`.
    #[error("not VI Car Studio's one-file mod: its data does not start with vcs1")]
    OneFileMagic,
    /// A one-file mod's entry name is longer than its loader takes, or not UTF-8.
    #[error("a one-file mod's entry name is damaged")]
    OneFileName,
    /// A one-file mod's entry, by its name, ends before its size.
    #[error("{0}: cut short")]
    OneFileShort(String),
    /// A file or folder of the unpacking can't be read or written.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// A file or folder, by its path, can't be made.
    #[error("{0}")]
    File(#[from] FileError),
    #[error("{0}")]
    Zip(#[source] rawzip::Error),
    /// The zip says it holds more entries than allowed.
    #[error("{0} entries, more than {MAX_ENTRIES}", MAX_ENTRIES = MAX_ENTRIES)]
    EntriesHint(u64),
    /// The archive holds more entries than allowed.
    #[error("more than {MAX_ENTRIES} entries", MAX_ENTRIES = MAX_ENTRIES)]
    Entries,
    /// A zip entry's compression is neither stored nor deflate.
    #[error("{name}: compression method {method} is not read")]
    Method { name: String, method: u16 },
    /// An entry's name leaves the destination.
    #[error("unsafe entry name: {0}")]
    UnsafeName(String),
    /// An entry can't be unpacked.
    #[error("{name}: {source}")]
    Entry { name: String, source: io::Error },
    /// The archive unpacks to more bytes than allowed.
    #[error("unpacks to more than {MAX_TOTAL} bytes", MAX_TOTAL = MAX_TOTAL)]
    TooLarge,
    #[error("{0}")]
    SevenZip(#[source] sevenz_rust2::Error),
    #[error("{0}")]
    Rar(#[source] rar_reader::Error),
    /// A rar entry can't be unpacked.
    #[error("{}: {error}", .path.display())]
    RarEntry {
        path: PathBuf,
        #[source]
        error: rar_reader::Error,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zip,
    SevenZip,
    Rar,
    /// VI Car Studio's one-file mod (`.dll`, `.so`): told by its end, not its first bytes.
    OneFile,
}

/// Bytes read to tell an archive's kind: its longest signature fits.
const SNIFF_LEN: usize = 8;
/// Characters of an archive's name kept in its cache folder's name.
const MAX_STEM: usize = 80;

/// The archive kind, from the file's first bytes, or its last for a one-file mod (names lie).
#[must_use]
pub fn sniff(files: &dyn Files, path: &Path) -> Option<Kind> {
    let len = files.meta(path).ok().filter(|m| !m.dir)?.len;
    let head = files
        .read_at(
            path,
            0,
            usize::try_from(len).map_or(SNIFF_LEN, |n| n.min(SNIFF_LEN)),
        )
        .ok()?;
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        Some(Kind::Zip)
    } else if head.starts_with(b"7z\xbc\xaf\x27\x1c") {
        Some(Kind::SevenZip)
    } else if head.starts_with(b"Rar!\x1a\x07") {
        Some(Kind::Rar)
    } else {
        one_file::stream(files, path, len).map(|_| Kind::OneFile)
    }
}

/// Folder name in the cache: changes when the archive's size or time changes.
fn cache_name(files: &dyn Files, archive: &Path) -> io::Result<String> {
    let meta = files.meta(archive)?;
    let secs = meta.modified.map_or(0, |d| d.as_secs());
    let stem: String = archive
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(MAX_STEM)
        .collect();
    Ok(format!("{stem}-{:x}-{secs:x}", meta.len))
}

/// Unpacks `archive` under `cache` (once) and returns the folder holding its files. The files go
/// to a `.part` folder first, renamed when all are there.
///
/// # Errors
/// Not an archive kind Autoport reads, an unsafe or oversized archive, or a host error.
pub fn unpack(host: &dyn Host, archive: &Path, cache: Cache<'_>) -> Result<PathBuf, Error> {
    let kind = sniff(host, archive).ok_or(Error::NotArchive)?;
    let name = cache_name(host, archive)?;
    let dest = cache.join(&name);
    if host.is_file(&dest.join(DONE)) {
        return Ok(dest);
    }
    let work = cache.join(format!("{name}.part"));
    host.apply(&Changes {
        ops: vec![Op::Remove(work.clone()), Op::Dir(work.clone())],
        undo: Vec::new(),
    })
    .map_err(|source| FileError {
        path: work.clone(),
        source,
    })?;
    let result = entries(host, archive, kind, &mut *host.sink(&work));
    if let Err(e) = result {
        host.apply(&Changes {
            ops: vec![Op::Remove(work)],
            undo: Vec::new(),
        })
        .ok();
        return Err(e);
    }
    host.apply(&Changes {
        ops: vec![
            Op::Remove(dest.clone()),
            Op::Write {
                at: work.join(DONE),
                bytes: bytes::Bytes::new(),
            },
            Op::Rename {
                from: work.clone(),
                to: dest.clone(),
            },
        ],
        undo: vec![Op::Remove(work)],
    })?;
    Ok(dest)
}

/// The files of `archive` (of kind `kind`), each into `sink`.
///
/// # Errors
/// An unsafe or oversized archive, or `sink`'s error.
pub fn entries(
    files: &dyn Files,
    archive: &Path,
    kind: Kind,
    sink: &mut dyn Sink,
) -> Result<(), Error> {
    match kind {
        Kind::Zip => unzip(files, archive, sink),
        Kind::SevenZip => un7z(files, archive, sink),
        Kind::Rar => unrar(files, archive, sink),
        Kind::OneFile => one_file::unpack(files, archive, sink),
    }
}

/// Only plain names: no root, no `..`, no drive.
fn safe_relative(p: &Path) -> bool {
    p.components().all(|c| matches!(c, PathPart::Normal(_))) && p.components().next().is_some()
}

/// Calls `f` with each entry of a zip: its path (unchecked), whether it is a folder, and a reader of
/// its bytes that checks their CRC and size at the end. Links are left out. Stored and deflate only:
/// what the packs use. `f` returns `false` to stop; its errors, and the zip's as [`Error`], are
/// the caller's `E`.
pub(crate) fn zip_entries<E: From<Error>>(
    files: &dyn Files,
    archive: &Path,
    f: impl FnMut(&str, bool, &mut dyn Read) -> Result<bool, E>,
) -> Result<(), E> {
    let file = files.open(archive).map_err(Error::Io)?;
    zip_reader_entries(file, f)
}

/// [`zip_entries`] of the zip `file` reads, such as one held in memory (a zip inside a zip).
pub(crate) fn zip_reader_entries<E: From<Error>>(
    file: Box<dyn ReadSeek>,
    mut f: impl FnMut(&str, bool, &mut dyn Read) -> Result<bool, E>,
) -> Result<(), E> {
    let mut buf = vec![0u8; rawzip::RECOMMENDED_BUFFER_SIZE];
    let zip = rawzip::ZipArchive::from_seekable(file, &mut buf).map_err(Error::Zip)?;
    if zip.entries_hint() > MAX_ENTRIES as u64 {
        return Err(Error::EntriesHint(zip.entries_hint()).into());
    }
    let mut entries = zip.entries(&mut buf);
    let mut seen = 0usize;
    while let Some(e) = entries.next_entry().map_err(Error::Zip)? {
        seen += 1;
        if seen > MAX_ENTRIES {
            return Err(Error::Entries.into());
        }
        if e.mode().is_symlink() {
            continue;
        }
        // Names that are not UTF-8 (old Windows code pages) are kept, lossily, rather than
        // refusing the pack; the result is checked like any other name.
        let raw = String::from_utf8_lossy(e.file_path().as_bytes()).into_owned();
        let is_dir = e.is_dir();
        let method = e.compression_method();
        let entry = zip.get_entry(e.wayfinder()).map_err(Error::Zip)?;
        let more = if is_dir {
            f(&raw, true, &mut io::empty())?
        } else if method == rawzip::CompressionMethod::STORE {
            f(&raw, false, &mut entry.verifying_reader(entry.reader()))?
        } else if method == rawzip::CompressionMethod::DEFLATE {
            let inflate = flate2::read::DeflateDecoder::new(entry.reader());
            f(&raw, false, &mut entry.verifying_reader(inflate))?
        } else {
            return Err(Error::Method {
                name: raw,
                method: method.as_u16(),
            }
            .into());
        };
        if !more {
            break;
        }
    }
    Ok(())
}

/// A checked relative path of an entry named `name`.
fn checked(name: &str, rel: PathBuf) -> Result<PathBuf, Error> {
    if !safe_relative(&rel) || name.split(['/', '\\']).any(|p| p == "..") {
        return Err(Error::UnsafeName(name.to_owned()));
    }
    Ok(rel)
}

/// Bytes unpacked so far, bounded by [`MAX_TOTAL`].
#[derive(Default)]
struct Total(u64);

impl Total {
    /// Bytes still allowed.
    const fn room(&self) -> u64 {
        MAX_TOTAL.saturating_sub(self.0)
    }

    /// `n` bytes more, refused past [`MAX_TOTAL`].
    fn add(&mut self, n: u64) -> Result<(), Error> {
        self.0 = self.0.saturating_add(n);
        if self.0 > MAX_TOTAL {
            return Err(Error::TooLarge);
        }
        Ok(())
    }

    /// `r` into `sink` as `rel`, counted.
    fn file(
        &mut self,
        sink: &mut dyn Sink,
        rel: &Path,
        name: &str,
        r: &mut dyn Read,
    ) -> Result<(), Error> {
        let n = sink
            .file(rel, &mut Read::take(r, self.room() + 1))
            .map_err(|source| Error::Entry {
                name: name.to_owned(),
                source,
            })?;
        self.add(n)
    }
}

fn unzip(files: &dyn Files, archive: &Path, sink: &mut dyn Sink) -> Result<(), Error> {
    let mut total = Total::default();
    zip_entries(files, archive, |name, is_dir, r| {
        let rel = checked(
            name,
            PathBuf::from(
                rawzip::path::ZipFilePath::from_str(name)
                    .as_ref()
                    .to_owned(),
            ),
        )?;
        if is_dir {
            sink.dir(&rel)?;
        } else {
            total.file(sink, &rel, name, r)?;
        }
        Ok(true)
    })
}

fn un7z(files: &dyn Files, archive: &Path, sink: &mut dyn Sink) -> Result<(), Error> {
    let limits = sevenz_rust2::ExtractLimits::new()
        .max_total_size(MAX_TOTAL)
        .max_entries(MAX_ENTRIES);
    let mut total = Total::default();
    let mut failed = None;
    let reader = files.open(archive)?;
    // The destination is only joined to each name for the callback, which writes through `sink`.
    let done = sevenz_rust2::decompress_with_extract_fn_and_limits(
        reader,
        Path::new(""),
        limits,
        |entry, r, _| {
            // `false` skips only the rest of a block: later blocks are skipped here
            if failed.is_some() {
                return Ok(false);
            }
            if entry.is_anti_item() {
                return Ok(true);
            }
            let name = entry.name();
            let wrote = checked(name, PathBuf::from(name.replace('\\', "/"))).and_then(|rel| {
                if entry.is_directory() {
                    sink.dir(&rel).map_err(Error::Io)
                } else {
                    total.file(sink, &rel, name, r)
                }
            });
            match wrote {
                Ok(()) => Ok(true),
                Err(e) => {
                    failed = Some(e);
                    Ok(false)
                }
            }
        },
    );
    if let Some(e) = failed {
        return Err(e);
    }
    done.map_err(Error::SevenZip)
}

/// rar through `rar-reader` (BSD-2-Clause, no unRAR code). Encrypted entries and the few
/// methods it does not read fail with its error. The other volumes of a set lie beside the first.
fn unrar(files: &dyn Files, archive: &Path, sink: &mut dyn Sink) -> Result<(), Error> {
    let mut limits = rar_reader::Limits::default();
    limits.max_total_size = MAX_TOTAL;
    limits.max_entries = u32::try_from(MAX_ENTRIES).unwrap_or(u32::MAX);
    let next = |n: u32| -> io::Result<Option<Box<dyn ReadSeek>>> {
        let Some(p) = rar_reader::volume_path(archive, n).filter(|p| files.is_file(p)) else {
            return Ok(None);
        };
        Ok(Some(files.open(&p)?))
    };
    let mut rar = rar_reader::Archive::with_volumes(files.open(archive)?, next, limits)
        .map_err(Error::Rar)?;
    // Indices in archive order: solid archives decode front to back.
    let entries: Vec<(usize, PathBuf, bool)> = rar
        .entries()
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.is_link())
        .map(|(i, e)| {
            let rel = e
                .sanitized_path()
                .map_err(|_| Error::UnsafeName(e.name.clone()))?;
            let rel = PathBuf::from(rel);
            if !safe_relative(&rel) {
                return Err(Error::UnsafeName(e.name.clone()));
            }
            Ok((i, rel, e.is_dir()))
        })
        .collect::<Result<_, Error>>()?;
    for (i, rel, is_dir) in entries {
        if is_dir {
            sink.dir(&rel)?;
            continue;
        }
        let mut w = sink.create(&rel)?;
        if let Err(error) = rar.extract(i, &mut w) {
            return Err(Error::RarEntry { path: rel, error });
        }
        w.flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use autoport_testkit::one_file::{Loader, one_file};
    use autoport_testkit::unpack::zip;

    use super::*;
    use autoport_ir::files;

    /// A one-file mod's `mod/` entries are unpacked and the loader's own are not; both trailers.
    #[test]
    fn one_file_mods_unpack_their_mod_folder() {
        let host = files::Memory::new();
        let cache = Cache(Path::new("cache"));
        for (loader, name) in [(Loader::Dll, "car.dll"), (Loader::So, "car.so")] {
            let path = Path::new("packs").join(name);
            let entries: [(&str, &[u8]); 4] = [
                ("vicerpf-0.4.0", b"\x7fELF tool"),
                ("LICENSE", b"GPL"),
                ("mod/vicerpf-mod.json", br#"{"name": "car"}"#),
                ("mod/stream/akane_hi.zft", b"RSC8"),
            ];
            host.put(&path, one_file(loader, &entries).unwrap());
            assert_eq!(sniff(&host, &path), Some(Kind::OneFile));
            let out = unpack(&host, &path, cache).unwrap();
            let got = files::files_under(&host, &out);
            let rel: Vec<PathBuf> = (got.iter())
                .filter_map(|f| Some(f.strip_prefix(&out).ok()?.to_path_buf()))
                .filter(|f| !f.starts_with(DONE))
                .collect();
            let json = Path::new("mod").join("vicerpf-mod.json");
            let zft = Path::new("mod").join("stream").join("akane_hi.zft");
            assert_eq!(rel, [json.clone(), zft]);
            assert_eq!(host.get(&out.join(json)).unwrap(), br#"{"name": "car"}"#);
        }
    }

    /// `body` gzipped behind a `.so` loader stand-in, with its trailer.
    fn so_of(body: &[u8]) -> Vec<u8> {
        let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        io::Write::write_all(&mut z, body).unwrap();
        let stream = z.finish().unwrap();
        let mut out = b"\x7fELF".to_vec();
        let at = u64::try_from(out.len()).unwrap();
        out.extend(&stream);
        out.extend(b"VCSCAR01");
        out.extend(at.to_le_bytes());
        out.extend(u64::try_from(stream.len()).unwrap().to_le_bytes());
        out
    }

    /// An entry head: its name's length, the name, a time and the size it says.
    fn head_of(name: &[u8], len: u32, size: u64) -> Vec<u8> {
        let mut b = len.to_le_bytes().to_vec();
        b.extend(name);
        b.extend([0; 8]);
        b.extend(size.to_le_bytes());
        b
    }

    /// A trailer that does not place the data right before itself, data that is not `vcs1`, a
    /// cut entry, a damaged or unsafe name are refused.
    #[test]
    fn damaged_one_file_mods_are_refused() {
        let host = files::Memory::new();
        let cache = Cache(Path::new("cache"));
        let path = Path::new("packs").join("car.so");
        let mut moved = one_file(Loader::So, &[("mod/a", b"abc")]).unwrap();
        moved.insert(0, 0);
        host.put(&path, moved);
        assert_eq!(sniff(&host, &path), None);
        let unpacked = |bytes: Vec<u8>| {
            host.put(&path, bytes);
            unpack(&host, &path, cache).unwrap_err()
        };
        assert!(matches!(
            unpacked(so_of(b"vcsX\0\0\0\0")),
            Error::OneFileMagic
        ));
        let mut cut = b"vcs1".to_vec();
        cut.extend(head_of(b"mod/a", 5, 100));
        cut.extend(b"abc");
        assert!(matches!(unpacked(so_of(&cut)), Error::OneFileShort(n) if n == "mod/a"));
        let mut long = b"vcs1".to_vec();
        long.extend(head_of(b"mod/a", 5000, 1));
        assert!(matches!(unpacked(so_of(&long)), Error::OneFileName));
        for name in ["mod/../x", "mod\\x"] {
            let bytes = one_file(Loader::So, &[(name, b"x")]).unwrap();
            assert!(matches!(unpacked(bytes), Error::UnsafeName(_)));
        }
        assert_eq!(host.list(&cache).unwrap(), Vec::<PathBuf>::new());
    }

    /// [`zip`] written at `path` on the disk, for the modules whose tests still use it.
    #[test]
    fn zip_round_trip_and_cache() {
        let host = files::Memory::new();
        let path = Path::new("packs").join("car.zip");
        host.put(&path, zip(&[(b"mods/car/s21car.json", b"{}")]).unwrap());
        assert_eq!(sniff(&host, &path), Some(Kind::Zip));
        let cache = Cache(Path::new("cache"));
        let out = unpack(&host, &path, cache).unwrap();
        assert_eq!(
            host.get(&out.join("mods").join("car").join("s21car.json"))
                .unwrap(),
            b"{}"
        );
        assert_eq!(host.list(&cache).unwrap(), std::slice::from_ref(&out));
        // Second call reuses the folder.
        assert_eq!(unpack(&host, &path, cache).unwrap(), out);
    }

    #[test]
    fn zip_slip_refused() {
        let host = files::Memory::new();
        let cache = Cache(Path::new("cache"));
        let escaping: [(&str, &[u8]); 2] = [
            ("bad.zip", b"../evil.txt"),
            ("bad2.zip", b"ok/..\\..\\evil.txt"),
        ];
        for (name, entry) in escaping {
            let path = Path::new("packs").join(name);
            host.put(&path, zip(&[(entry, b"x")]).unwrap());
            assert!(unpack(&host, &path, cache).is_err());
        }
        assert_eq!(host.list(&cache).unwrap(), Vec::<PathBuf>::new());
        assert!(!host.exists(Path::new("evil.txt")));
    }
}
