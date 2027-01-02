//! Czft's `.ctex` texture files and the game's texture pools (`RDS5`, `ETPF`), read into
//! [`crate::ir::ctex`].
//!
//! The `.ctex` layout, what its pieces point at and the pool directory: `FORMATS.md`, "`.ctex`".

use std::io::Read;
use std::path::Path;

use crate::error;
use crate::files::Files;
use crate::ir::ctex::{
    Chunk, Error, GamePool, PAGE, Piece, Pool, PoolCheck, Pools, RECORD, Texture, is_pool,
};
use crate::le::{u32_at, u64_at};

/// Largest `.ctex` read.
pub const MAX_CTEX: u64 = 256 << 20;

const U32: usize = size_of::<u32>();
const U64: usize = size_of::<u64>();

// `.ctex`: a header, then per texture a head, its pieces and its data.
const CTEX_MAGIC: &[u8] = b"CZTX";
const CTEX_VERSION: u32 = 1;
/// In the header: the version, the texture count, the first texture.
const CTEX_VERSION_AT: usize = CTEX_MAGIC.len();
const CTEX_COUNT_AT: usize = CTEX_VERSION_AT + U32;
const CTEX_TEXTURES_AT: usize = CTEX_COUNT_AT + U32;
/// In a texture's head (after its `u64` key): the piece count, the data's length, the pieces.
const TEX_PIECES: usize = U64;
const TEX_BYTES: usize = TEX_PIECES + U32;
const TEX_HEAD: usize = TEX_BYTES + U32;
/// A piece: offset (`u64`), compressed, size, place and a zero (`u32` each).
const PIECE: usize = U64 + 4 * U32;
const PIECE_COMPRESSED: usize = U64;
const PIECE_SIZE: usize = PIECE_COMPRESSED + U32;
const PIECE_PLACE: usize = PIECE_SIZE + U32;

// A `.ttpf` pool's directory: a head, chunk rows, then the `ETPF` table at the next multiple of
// [`TABLE_ALIGN`].
const POOL_MAGIC: &[u8] = b"RDS5";
/// The head: the magic, the row count (`u32`) and a `u64`.
const POOL_HEAD: usize = POOL_MAGIC.len() + U32 + U64;
/// Chunk rows a pool may have.
const MIN_ROWS: u64 = 3;
const MAX_ROWS: u64 = 4_000_000;
const TABLE_ALIGN: u64 = 256;
const TABLE_MAGIC: &[u8] = b"ETPF";
const TABLE_VERSION: u32 = 634;
/// The table's head: the magic, the version, the texture count and a `u32`.
const TABLE_HEAD: usize = TABLE_MAGIC.len() + 3 * U32;
const TABLE_COUNT_AT: usize = TABLE_MAGIC.len() + U32;
/// Textures a table may list.
const MAX_TEXTURES: u64 = 1_000_000;
/// A row: the stored bytes' offset in [`OFF_UNIT`]s in its low bits, the address in pages above
/// [`ROW_VA_SHIFT`].
const ROW_OFF_BITS: u64 = 0x3ff_ffff;
const OFF_UNIT: u64 = 256;
const ROW_VA_SHIFT: u32 = 30;
const ROW_VA_BITS: u64 = 0x3f_ffff;

/// The textures of a `.ctex` file.
///
/// # Errors
/// Not a `CZTX` version 1 file, or cut short.
pub fn read(d: &[u8]) -> Result<Vec<Texture>, Error> {
    if d.get(..CTEX_MAGIC.len()) != Some(CTEX_MAGIC)
        || u32_at(d, CTEX_VERSION_AT) != Ok(CTEX_VERSION)
    {
        return Err(Error::NotCtex);
    }
    let count = u32_at(d, CTEX_COUNT_AT)? as usize;
    let mut at = CTEX_TEXTURES_AT;
    let mut out = Vec::new();
    for _ in 0..count {
        let key = u64_at(d, at)?;
        let n = u32_at(d, at + TEX_PIECES)? as usize;
        let len = u32_at(d, at + TEX_BYTES)? as usize;
        let list = at + TEX_HEAD;
        let data_at = n
            .checked_mul(PIECE)
            .and_then(|l| l.checked_add(list))
            .ok_or(Error::NotCtex)?;
        let end = data_at.checked_add(len).ok_or(Error::NotCtex)?;
        let data = d.get(data_at..end).ok_or(Error::NotCtex)?.to_vec();
        let mut pieces = Vec::new();
        for i in 0..n {
            let p = list + i * PIECE;
            let piece = Piece {
                offset: u64_at(d, p)?,
                compressed: u32_at(d, p + PIECE_COMPRESSED)?,
                size: u32_at(d, p + PIECE_SIZE)?,
                place: u32_at(d, p + PIECE_PLACE)?,
            };
            let fits = (piece.place as usize)
                .checked_add(piece.size as usize)
                .is_some_and(|e| e <= len);
            if !fits {
                return Err(Error::NotCtex);
            }
            pieces.push(piece);
        }
        out.push(Texture { key, pieces, data });
        at = end;
    }
    Ok(out)
}

/// Reads a `.ttpf` pool's directory (not its texture data) from `r`.
///
/// # Errors
/// Not an `RDS5` pool with an `ETPF` table (version 634), or cut short.
pub fn read_pool(r: &mut impl Read) -> Result<Pool, Error> {
    let mut head = [0u8; POOL_HEAD];
    r.read_exact(&mut head)
        .map_err(|_| Error::NotPool(PoolCheck::Short))?;
    if &head[..POOL_MAGIC.len()] != POOL_MAGIC {
        return Err(Error::NotPool(PoolCheck::Magic));
    }
    let count = u64::from(u32_at(&head, POOL_MAGIC.len()).unwrap_or(0));
    if !(MIN_ROWS..=MAX_ROWS).contains(&count) {
        return Err(Error::NotPool(PoolCheck::ChunkCount));
    }
    let (head_len, row) = (POOL_HEAD as u64, U64 as u64);
    let etpf = (head_len + count * row).div_ceil(TABLE_ALIGN) * TABLE_ALIGN;
    let mut dir = Vec::new();
    r.take(etpf - head_len)
        .read_to_end(&mut dir)
        .map_err(Error::Read)?;
    let mut tail = [0u8; TABLE_HEAD];
    r.read_exact(&mut tail)
        .map_err(|_| Error::NotPool(PoolCheck::Short))?;
    if &tail[..TABLE_MAGIC.len()] != TABLE_MAGIC
        || u32_at(&tail, TABLE_MAGIC.len()) != Ok(TABLE_VERSION)
    {
        return Err(Error::NotPool(PoolCheck::Table));
    }
    let n = u64::from(u32_at(&tail, TABLE_COUNT_AT).unwrap_or(0));
    if n == 0 || n > MAX_TEXTURES {
        return Err(Error::NotPool(PoolCheck::TextureCount));
    }
    let listed_len = n * (RECORD + U64) as u64;
    let mut listed = Vec::new();
    r.take(listed_len)
        .read_to_end(&mut listed)
        .map_err(Error::Read)?;
    if listed.len() as u64 != listed_len {
        return Err(Error::NotPool(PoolCheck::Short));
    }
    let n = usize::try_from(n).map_err(|_| Error::NotPool(PoolCheck::TextureCount))?;
    let records: Vec<[u8; RECORD]> = listed[..n * RECORD].as_chunks::<RECORD>().0.to_vec();
    let keys: Vec<u64> = listed[n * RECORD..]
        .as_chunks::<U64>()
        .0
        .iter()
        .map(|c| u64::from_le_bytes(*c))
        .collect();
    if keys.windows(2).any(|w| w[0] >= w[1]) {
        return Err(Error::NotPool(PoolCheck::KeyOrder));
    }
    let rows: Vec<u64> = dir
        .as_chunks::<U64>()
        .0
        .iter()
        .take(usize::try_from(count).unwrap_or(0))
        .map(|c| u64::from_le_bytes(*c))
        .collect();
    if rows.len() as u64 != count {
        return Err(Error::NotPool(PoolCheck::Short));
    }
    let chunks = rows
        .windows(2)
        .map(|w| {
            let va = |x: u64| ((x >> ROW_VA_SHIFT) & ROW_VA_BITS) * u64::from(PAGE);
            let off = |x: u64| (x & ROW_OFF_BITS) * OFF_UNIT;
            Chunk {
                off: off(w[0]),
                stored: off(w[1]).saturating_sub(off(w[0])),
                va: va(w[0]),
                size: va(w[1]).saturating_sub(va(w[0])),
            }
        })
        .collect();
    Ok(Pool {
        chunks,
        keys,
        records,
        records_at: etpf + TABLE_HEAD as u64,
    })
}

/// Reads the directory of the pool at `path`.
///
/// # Errors
/// The file can't be read or is no pool.
pub fn read_pool_file(files: &dyn Files, path: &Path) -> Result<Pool, Error> {
    let mut f = files
        .open(path)
        .map_err(error::at(path))
        .map_err(Error::Open)?;
    read_pool(&mut f).map_err(|e| Error::Pool {
        path: path.to_path_buf(),
        error: Box::new(e),
    })
}

/// The pools of the game in `game_dir` that `files` (game-relative, `/`-separated) name, read.
#[must_use]
pub fn game_pools<'a>(
    fs: &dyn Files,
    game_dir: &Path,
    files: impl Iterator<Item = &'a str>,
) -> Pools {
    let mut out = Pools::new();
    for file in files.filter(|f| is_pool(f)) {
        if out.contains_key(file) {
            continue;
        }
        if let Some(path) = crate::game::find_game_file(fs, game_dir, file) {
            let pool = read_pool_file(fs, &path);
            out.insert(file.to_owned(), GamePool { path, pool });
        }
    }
    out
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

    #[cfg(test)]
    use super::*;

    pub fn ctex(key: u64, pieces: &[(u64, u32, u32)], data: &[u8]) -> Vec<u8> {
        let mut f = b"CZTX".to_vec();
        f.extend_from_slice(&1u32.to_le_bytes());
        f.extend_from_slice(&1u32.to_le_bytes());
        f.extend_from_slice(&key.to_le_bytes());
        f.extend_from_slice(&u32::try_from(pieces.len()).unwrap().to_le_bytes());
        f.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        for &(off, size, place) in pieces {
            f.extend_from_slice(&off.to_le_bytes());
            f.extend_from_slice(&0x100u32.to_le_bytes());
            f.extend_from_slice(&size.to_le_bytes());
            f.extend_from_slice(&place.to_le_bytes());
            f.extend_from_slice(&0u32.to_le_bytes());
        }
        f.extend_from_slice(data);
        f
    }

    /// A pool with 3 chunks: two of key 0x20's texture (at page 0x10), one other.
    #[test]
    fn finds_textures_and_chunks() {
        let p = read_pool(&mut pool().as_slice()).unwrap();
        // chunks: 0x1000 -> 0x10000 (4 KiB), 0x1800 -> 0x11000 (8 KiB), 0x2000 -> 0x13000 (4 KiB)
        assert_eq!(p.stored_chunk(0x1000), Some((0, 0x800)));
        assert_eq!(p.stored_chunk(0x2000), Some((2, 0x400)));
        assert_eq!(p.stored_chunk(0x1100), None);
        assert_eq!(p.base(0x20), Some(0x10000));
        assert_eq!(p.texture_of(0x13000), Some(0x20));
        assert_eq!(p.texture_of(0x14000), Some(0x30));
        assert_eq!(p.texture_of(0xF000), None);
        assert_eq!(p.chunks_of(0x20), [0, 1, 2]);
        assert_eq!(p.chunks_of(0x30), Vec::<usize>::new());
    }

    pub fn pool() -> Vec<u8> {
        let row = |off: u64, page: u64| (off / 256) | (8 << 26) | (page << 30);
        let rows = [
            row(0x1000, 0x10),
            row(0x1800, 0x11),
            row(0x2000, 0x13),
            row(0x2400, 0x14),
        ];
        let mut f = b"RDS5".to_vec();
        f.extend_from_slice(&4u32.to_le_bytes());
        f.extend_from_slice(&0u64.to_le_bytes());
        for r in rows {
            f.extend_from_slice(&r.to_le_bytes());
        }
        f.resize(256, 0);
        f.extend_from_slice(b"ETPF");
        for v in [634u32, 2, 16] {
            f.extend_from_slice(&v.to_le_bytes());
        }
        let rec = |page: u32| {
            let mut r = [0u8; 16];
            r[4..8].copy_from_slice(&(72u32 << 3).to_le_bytes());
            r[8..12].copy_from_slice(&(page | 0xabc0_0000).to_le_bytes());
            r
        };
        f.extend_from_slice(&rec(0x10));
        f.extend_from_slice(&rec(0x14));
        f.extend_from_slice(&0x20u64.to_le_bytes());
        f.extend_from_slice(&0x30u64.to_le_bytes());
        f
    }

    #[test]
    fn reads_textures_and_pools() {
        let data: Vec<u8> = (0..3 * 4096u32)
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect();
        let file = ctex(0x20, &[(0x1800, 8192, 4096), (0x1000, 4096, 0)], &data);
        let t = read(&file).unwrap();
        assert_eq!((t.len(), t[0].key, t[0].pieces.len()), (1, 0x20, 2));
        assert!(read(&file[..file.len() - 1]).is_err());
        assert!(read(b"RSC8....").is_err());
        let p = read_pool(&mut &pool()[..]).unwrap();
        assert_eq!(
            p.chunks[1],
            Chunk {
                off: 0x1800,
                stored: 0x800,
                va: 0x11 * 4096,
                size: 8192
            }
        );
        assert!(p.record(0x40).is_none());
        assert!(read_pool(&mut &b"RDS5"[..]).is_err());
    }
}
