//! Valoria's `recipe.bin` (`VRV1`): a car rebuilt from the player's own `levels.rpf`, read as the
//! pack's `scripts/recipe.cs` reads it.
//!
//! Layout and checks: `FORMATS.md`, "Valoria recipe". The output is what the installer
//! writes: `<at hex>.bin` per block and a `patches.txt` over them (decoded chunks).

use std::fmt::{self, Write as _};
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::files::{Files, Sink};

/// The list of the built blocks, in the output.
pub const LIST: &str = "patches.txt";

#[derive(Debug)]
pub enum Error {
    /// The recipe's table or body breaks its own bounds or ends early.
    Damaged,
    Open(io::Error),
    NotVrv1,
    /// The recipe rebuilds an archive other than `levels.rpf`.
    Archive(String),
    /// The title's chunk at `at` is not the stock one the recipe was made from.
    NotStock {
        at: u64,
        /// The title's bytes there are all zero.
        zero: bool,
    },
    /// The title's stored bytes of a block can't be read.
    Stored(Box<dyn std::error::Error + Send + Sync>),
    Out(io::Error),
    /// A rebuilt block is not the one the recipe names.
    Rebuilt,
    /// A rebuilt block can't be written.
    WriteBlock {
        name: String,
        source: io::Error,
    },
    WriteList(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged => f.write_str("damaged recipe"),
            Self::Open(e) | Self::WriteList(e) => write!(f, "{e}"),
            Self::NotVrv1 => f.write_str("not a VRV1 recipe"),
            Self::Archive(archive) => write!(f, "unknown archive {archive}"),
            Self::NotStock { at, zero } => write!(
                f,
                "levels.rpf at 0x{at:x} is not the stock 1.0.2.1 chunk the recipe was made from{}",
                if *zero {
                    ": the title's bytes are all zero here (incomplete copy?)"
                } else {
                    ""
                }
            ),
            Self::Stored(e) => write!(f, "{e}"),
            Self::Out(e) => write!(f, "{e}"),
            Self::Rebuilt => {
                f.write_str("damaged recipe: a rebuilt block is not the one the recipe names")
            }
            Self::WriteBlock { name, source } => write!(f, "{name}: {source}"),
        }
    }
}

impl std::error::Error for Error {}

/// Bounds the recipe's own reader enforces (`recipe.cs`).
const MAX_BLOCKS: u64 = 4096;
const MAX_STORED: u64 = 16_000_000;
const MAX_SIZE: u64 = 64_000_000;
const MAX_TOTAL: u64 = 1_000_000_000;
/// Shortest stored block a recipe may hold.
const MIN_STORED: u64 = 8;
/// Longest archive name a recipe may hold.
const MAX_NAME: u64 = 256;
const MAGIC: &[u8; 4] = b"VRV1";
/// A number is stored 7 bits a byte, low bits first; the top bit says more follow.
const DIGIT_BITS: usize = 7;
/// The low bits of a byte of a number.
const DIGIT: u8 = 0x7f;
/// The bit of a byte of a number that says more follow.
const MORE: u8 = 0x80;
/// The shift of the last byte a number may take: nine bytes at most.
const LAST_SHIFT: u32 = 56;

/// One chunk of the archive the recipe rebuilds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub at: u64,
    pub stored: u64,
    pub size: u64,
    pub before: [u8; 32],
    pub after: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub archive: String,
    pub blocks: Vec<Block>,
}

impl Recipe {
    /// Decoded bytes of all stock blocks.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.blocks.iter().map(|b| b.size).sum()
    }
}

fn num(r: &mut impl Read) -> Result<u64, Error> {
    let mut v = 0u64;
    for shift in (0..=LAST_SHIFT).step_by(DIGIT_BITS) {
        let mut b = [0u8];
        r.read_exact(&mut b).map_err(|_| Error::Damaged)?;
        v |= u64::from(b[0] & DIGIT) << shift;
        if b[0] < MORE {
            return Ok(v);
        }
    }
    Err(Error::Damaged)
}

fn bytes<const N: usize>(r: &mut impl Read) -> Result<[u8; N], Error> {
    let mut b = [0u8; N];
    r.read_exact(&mut b).map_err(|_| Error::Damaged)?;
    Ok(b)
}

fn reader(files: &dyn Files, recipe: &Path) -> Result<impl Read, Error> {
    let mut f = files.open(recipe).map_err(Error::Open)?;
    if bytes::<{ MAGIC.len() }>(&mut f).ok().as_ref() != Some(MAGIC) {
        return Err(Error::NotVrv1);
    }
    Ok(flate2::read::DeflateDecoder::new(f))
}

fn read_table(r: &mut impl Read) -> Result<Recipe, Error> {
    let len = num(r)?;
    if len > MAX_NAME {
        return Err(Error::Damaged);
    }
    let mut name = vec![0u8; usize::try_from(len).map_err(|_| Error::Damaged)?];
    r.read_exact(&mut name).map_err(|_| Error::Damaged)?;
    let archive = String::from_utf8(name).map_err(|_| Error::Damaged)?;
    if !archive.eq_ignore_ascii_case("levels.rpf") {
        return Err(Error::Archive(archive));
    }
    let n = num(r)?;
    if !(1..=MAX_BLOCKS).contains(&n) {
        return Err(Error::Damaged);
    }
    let mut blocks = Vec::new();
    for _ in 0..n {
        let b = Block {
            at: num(r)?,
            stored: num(r)?,
            size: num(r)?,
            before: bytes(r)?,
            after: bytes(r)?,
        };
        if !(MIN_STORED..=MAX_STORED).contains(&b.stored) || !(1..=MAX_SIZE).contains(&b.size) {
            return Err(Error::Damaged);
        }
        blocks.push(b);
    }
    let recipe = Recipe {
        archive: archive.to_ascii_lowercase(),
        blocks,
    };
    if recipe.total() > MAX_TOTAL {
        return Err(Error::Damaged);
    }
    Ok(recipe)
}

/// The recipe's table, without building anything.
///
/// # Errors
/// Not a `VRV1` file, or its table is damaged.
pub fn read(files: &dyn Files, recipe: &Path) -> Result<Recipe, Error> {
    read_table(&mut reader(files, recipe)?)
}

/// The decoded bytes of a stock block, given its stored (zlib) bytes; checked against `before`.
///
/// # Errors
/// The bytes do not inflate to the block's size, or are not the stock ones.
pub fn decode_stock(b: &Block, stored: &[u8]) -> Result<Vec<u8>, Error> {
    let zero = !stored.is_empty() && stored.iter().all(|&x| x == 0);
    let wrong = || Error::NotStock { at: b.at, zero };
    let body = stored.get(2..).ok_or_else(wrong)?;
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(body)
        .take(b.size + 1)
        .read_to_end(&mut out)
        .map_err(|_| wrong())?;
    if out.len() as u64 != b.size || <[u8; 32]>::from(Sha256::digest(&out)) != b.before {
        return Err(wrong());
    }
    Ok(out)
}

/// Builds the recipe into `out`: `<at hex>.bin` per block and `patches.txt` (decoded chunks of
/// `levels.rpf`). `stored(block)` gives the title's stored bytes of a block. Each block goes to
/// `out` as it is made: a recipe rebuilds up to a gigabyte.
///
/// # Errors
/// The title's blocks are not the stock ones, the recipe is damaged, or `out` can't be written.
pub fn build(
    files: &dyn Files,
    recipe: &Path,
    out: &mut dyn Sink,
    mut stored: impl FnMut(&Block) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>>,
) -> Result<Recipe, Error> {
    let mut r = reader(files, recipe)?;
    let table = read_table(&mut r)?;
    let mut src = Vec::with_capacity(usize::try_from(table.total()).unwrap_or(0));
    for b in &table.blocks {
        let bytes = stored(b).map_err(Error::Stored)?;
        src.extend(decode_stock(b, &bytes)?);
    }
    out.dir(Path::new("")).map_err(Error::Out)?;
    let mut list = format!("# rebuilt from a {} recipe\n", table.archive);
    for b in &table.blocks {
        let size = usize::try_from(b.size).map_err(|_| Error::Damaged)?;
        let mut made = Vec::with_capacity(size);
        while made.len() < size {
            let fresh = usize::try_from(num(&mut r)?).map_err(|_| Error::Damaged)?;
            if fresh > size - made.len() {
                return Err(Error::Damaged);
            }
            let at = made.len();
            made.resize(at + fresh, 0);
            r.read_exact(&mut made[at..]).map_err(|_| Error::Damaged)?;
            let copy = usize::try_from(num(&mut r)?).map_err(|_| Error::Damaged)?;
            if copy > 0 {
                let from = usize::try_from(num(&mut r)?).map_err(|_| Error::Damaged)?;
                let piece = from
                    .checked_add(copy)
                    .and_then(|end| src.get(from..end))
                    .filter(|_| copy <= size - made.len())
                    .ok_or(Error::Damaged)?;
                made.extend_from_slice(piece);
            }
        }
        if <[u8; 32]>::from(Sha256::digest(&made)) != b.after {
            return Err(Error::Rebuilt);
        }
        let name = format!("{:x}.bin", b.at);
        if let Err(source) = out.file(Path::new(&name), &mut made.as_slice()) {
            return Err(Error::WriteBlock { name, source });
        }
        writeln!(list, "{}\t0x{:x}\t{}\t{name}", table.archive, b.at, b.size).ok();
    }
    out.file(Path::new(LIST), &mut list.as_bytes())
        .map_err(Error::WriteList)?;
    Ok(table)
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: fixture builders for other modules' tests"
)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    fn put_num(out: &mut Vec<u8>, mut v: u64) {
        loop {
            let b = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }

    fn zlib(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    /// A recipe over two stock blocks at `at`, each stored as zlib; returns (recipe, stored blocks,
    /// expected outputs).
    pub(crate) type Sample = (Vec<u8>, Vec<(u64, Vec<u8>)>, Vec<Vec<u8>>);

    pub(crate) fn sample() -> Sample {
        let stock = [b"stock block one!".to_vec(), b"and the second".to_vec()];
        let stored: Vec<(u64, Vec<u8>)> =
            vec![(0x1000, zlib(&stock[0])), (0x2000, zlib(&stock[1]))];
        // block 0: "NEW" + stock[0][6..11] ("block") + "XXXXXXXX"; block 1: stock[1] whole
        // (a block's stock and rebuilt bytes have the same size)
        let made = [b"NEWblockXXXXXXXX".to_vec(), stock[1].clone()];
        let mut body = Vec::new();
        put_num(&mut body, 10);
        body.extend_from_slice(b"levels.rpf");
        put_num(&mut body, 2);
        for ((at, z), (s, m)) in stored.iter().zip(stock.iter().zip(&made)) {
            put_num(&mut body, *at);
            put_num(&mut body, z.len() as u64);
            put_num(&mut body, m.len() as u64);
            body.extend_from_slice(&Sha256::digest(s));
            body.extend_from_slice(&Sha256::digest(m));
        }
        put_num(&mut body, 3);
        body.extend_from_slice(b"NEW");
        put_num(&mut body, 5);
        put_num(&mut body, 6);
        put_num(&mut body, 8);
        body.extend_from_slice(b"XXXXXXXX");
        put_num(&mut body, 0);
        put_num(&mut body, 0);
        put_num(&mut body, stock[1].len() as u64);
        put_num(&mut body, stock[0].len() as u64);
        let mut e =
            flate2::write::DeflateEncoder::new(b"VRV1".to_vec(), flate2::Compression::default());
        e.write_all(&body).unwrap();
        (e.finish().unwrap(), stored, made.to_vec())
    }

    #[test]
    fn builds_from_stock_blocks() {
        let files = crate::files::Memory::new();
        let (recipe, stored, made) = sample();
        let path = Path::new("recipe.bin");
        files.put(path, recipe.clone());
        let t = read(&files, path).unwrap();
        assert_eq!(
            (t.archive.as_str(), t.blocks.len(), t.blocks[1].at),
            ("levels.rpf", 2, 0x2000)
        );
        let give = |b: &Block| Ok(stored.iter().find(|(at, _)| *at == b.at).unwrap().1.clone());
        let out = Path::new("out");
        let mut sink = crate::files::MemorySink {
            files: &files,
            root: out.to_path_buf(),
        };
        build(&files, path, &mut sink, give).unwrap();
        assert_eq!(files.get(&out.join("1000.bin")).unwrap(), made[0]);
        assert_eq!(files.get(&out.join("2000.bin")).unwrap(), made[1]);
        let list = String::from_utf8(files.get(&out.join(LIST)).unwrap()).unwrap();
        let ranges = crate::read::formats::patches_txt::read(&files, out, &list).unwrap();
        assert_eq!(
            (ranges[0].file.as_str(), ranges[0].offset, ranges[0].len),
            ("levels.rpf", 0x1000, 16)
        );
        // another title's bytes are refused
        let other = |_: &Block| Ok(zlib(b"something else"));
        let mut bad = crate::files::MemorySink {
            files: &files,
            root: "bad".into(),
        };
        assert!(
            build(&files, path, &mut bad, other)
                .unwrap_err()
                .to_string()
                .contains("not the stock")
        );
        // a cut recipe is refused
        files.put(path, recipe[..recipe.len() - 4].to_vec());
        let mut cut = crate::files::MemorySink {
            files: &files,
            root: "cut".into(),
        };
        assert!(build(&files, path, &mut cut, give).is_err());
        assert!(read(&files, Path::new("nothing")).is_err());
    }
}
