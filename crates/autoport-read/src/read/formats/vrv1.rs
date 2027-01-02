//! Valoria's `recipe.bin` (`VRV1`): a car rebuilt from the player's own `levels.rpf`, read as the
//! pack's `scripts/recipe.cs` reads it.
//!
//! Layout and checks: `FORMATS.md`, "Valoria recipe". The output is what the installer
//! writes: `<at hex>.bin` per block and a `patches.txt` over them (decoded chunks).

use std::fmt;
use std::io::{self, Read};
use std::path::Path;

use flate2::read::DeflateDecoder;
use sha2::{Digest, Sha256};

use crate::files::{Files, ReadSeek};
pub use crate::ir::vrv1::{Block, Op, Recipe};

/// The list of the built blocks, in the output.
pub const LIST: &str = super::patches_txt::LIST;

#[derive(Debug)]
pub enum Error {
    /// The recipe's table or body breaks its own bounds or ends early.
    Damaged,
    Open(io::Error),
    NotVrv1,
    /// The recipe rebuilds an archive other than `levels.rpf`.
    Archive(String),
    /// The game's chunk at `at` is not the stock one the recipe was made from.
    NotStock {
        at: u64,
        /// The game's bytes there are all zero.
        zero: bool,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged => f.write_str("damaged recipe"),
            Self::Open(e) => write!(f, "{e}"),
            Self::NotVrv1 => f.write_str("not a VRV1 recipe"),
            Self::Archive(archive) => write!(f, "unknown archive {archive}"),
            Self::NotStock { at, zero } => write!(
                f,
                "levels.rpf at 0x{at:x} is not the stock 1.0.2.1 chunk the recipe was made from{}",
                if *zero {
                    ": the game's bytes are all zero here (incomplete copy?)"
                } else {
                    ""
                }
            ),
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

/// A recipe's body, after its table: how each block is made, block by block.
pub struct Body(DeflateDecoder<Box<dyn ReadSeek>>);

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Body").finish_non_exhaustive()
    }
}

fn reader(files: &dyn Files, recipe: &Path) -> Result<DeflateDecoder<Box<dyn ReadSeek>>, Error> {
    let mut f = files.open(recipe).map_err(Error::Open)?;
    if bytes::<{ MAGIC.len() }>(&mut f).ok().as_ref() != Some(MAGIC) {
        return Err(Error::NotVrv1);
    }
    Ok(DeflateDecoder::new(f))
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
    DeflateDecoder::new(body)
        .take(b.size + 1)
        .read_to_end(&mut out)
        .map_err(|_| wrong())?;
    if out.len() as u64 != b.size || <[u8; 32]>::from(Sha256::digest(&out)) != b.before {
        return Err(wrong());
    }
    Ok(out)
}

/// The recipe's table, and its body to read block by block ([`Body::block`]).
///
/// # Errors
/// Not a `VRV1` file, or its table is damaged.
pub fn open(files: &dyn Files, recipe: &Path) -> Result<(Recipe, Body), Error> {
    let mut r = reader(files, recipe)?;
    let table = read_table(&mut r)?;
    Ok((table, Body(r)))
}

impl Body {
    /// How the next block, `b`, is made: the recipe's own bytes and copies of the stock blocks'
    /// (decoded and joined), up to its size. A recipe rebuilds up to a gigabyte: it is read a
    /// block at a time.
    ///
    /// # Errors
    /// The body breaks the block's bounds or ends early.
    pub fn block(&mut self, b: &Block) -> Result<Vec<Op>, Error> {
        let r = &mut self.0;
        let size = usize::try_from(b.size).map_err(|_| Error::Damaged)?;
        let mut ops = Vec::new();
        let mut made = 0usize;
        while made < size {
            let fresh = usize::try_from(num(r)?).map_err(|_| Error::Damaged)?;
            if fresh > size - made {
                return Err(Error::Damaged);
            }
            let mut bytes = vec![0; fresh];
            r.read_exact(&mut bytes).map_err(|_| Error::Damaged)?;
            made += fresh;
            ops.push(Op::Fresh(bytes));
            let len = usize::try_from(num(r)?).map_err(|_| Error::Damaged)?;
            if len > 0 {
                let from = usize::try_from(num(r)?).map_err(|_| Error::Damaged)?;
                if len > size - made {
                    return Err(Error::Damaged);
                }
                made += len;
                ops.push(Op::Copy { from, len });
            }
        }
        Ok(ops)
    }
}

// Fixture builders for other modules' tests; other crates' tests take it too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    #![cfg_attr(
        not(test),
        allow(
            dead_code,
            unused_imports,
            reason = "built without its tests for other crates' tests (`test-support`)"
        )
    )]
    #![allow(
        missing_debug_implementations,
        clippy::expect_used,
        clippy::missing_errors_doc,
        clippy::missing_panics_doc,
        clippy::must_use_candidate,
        clippy::panic,
        clippy::too_long_first_doc_paragraph,
        clippy::unwrap_used,
        clippy::wildcard_imports,
        reason = "test helpers: built for other crates' tests too (`test-support`), where clippy does not take them for tests"
    )]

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
    pub type Sample = (Vec<u8>, Vec<(u64, Vec<u8>)>, Vec<Vec<u8>>);

    pub fn sample() -> Sample {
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

    /// The chunks of the recipe at `path` into `out`, over the stored blocks `give` gives.
    #[cfg(test)]
    fn build(
        files: &crate::files::Memory,
        (path, out): (&Path, &Path),
        give: impl Fn(&Block) -> Vec<u8>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (table, mut body) = open(files, path)?;
        let mut stock = Vec::new();
        for b in &table.blocks {
            stock.extend(decode_stock(b, &give(b))?);
        }
        let mut sink = crate::files::MemorySink {
            files,
            root: out.to_path_buf(),
        };
        crate::write::from_game::chunks(&mut sink, (&table, &stock), |b| {
            body.block(b).map_err(Box::from)
        })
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
        let give = |b: &Block| stored.iter().find(|(at, _)| *at == b.at).unwrap().1.clone();
        let out = Path::new("out");
        build(&files, (path, out), give).unwrap();
        assert_eq!(files.get(&out.join("1000.bin")).unwrap(), made[0]);
        assert_eq!(files.get(&out.join("2000.bin")).unwrap(), made[1]);
        let list = String::from_utf8(files.get(&out.join(LIST)).unwrap()).unwrap();
        let ranges = crate::read::formats::patches_txt::read(&files, out, &list).unwrap();
        assert_eq!(
            (ranges[0].file.as_str(), ranges[0].offset, ranges[0].len),
            ("levels.rpf", 0x1000, 16)
        );
        // another game's bytes are refused
        let other = |_: &Block| zlib(b"something else");
        assert!(
            build(&files, (path, Path::new("other")), other)
                .unwrap_err()
                .to_string()
                .contains("not the stock")
        );
        // a cut recipe is refused
        files.put(path, recipe[..recipe.len() - 4].to_vec());
        assert!(build(&files, (path, Path::new("cut")), give).is_err());
        assert!(read(&files, Path::new("nothing")).is_err());
    }
}
