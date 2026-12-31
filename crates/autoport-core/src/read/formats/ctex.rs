//! Czft's `.ctex` texture files, and their conversion to vise-textures' `.dgtex` (DGTX v2).
//!
//! The `.ctex` layout, what its pieces point at and the pool directory (`RDS5`, `ETPF`):
//! `FORMATS.md`, "`.ctex`". A `.dgtex` that replaces the stock texture needs the pool's path
//! and the texture's 16-byte record; the pieces are checked against the pool's chunks: same
//! offsets, same sizes, one after the other from the texture's address.

use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::error::{self, FileError};

/// Which check of a texture pool's directory failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolCheck {
    Short,
    /// No `RDS5` magic.
    Magic,
    ChunkCount,
    /// No `ETPF` table of version 634.
    Table,
    TextureCount,
    /// The texture keys are not in ascending order.
    KeyOrder,
}

impl fmt::Display for PoolCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Short => "short",
            Self::Magic => "RDS5",
            Self::ChunkCount => "chunk count",
            Self::Table => "ETPF 634",
            Self::TextureCount => "texture count",
            Self::KeyOrder => "keys not sorted",
        })
    }
}

/// Why a `.ctex`, a texture pool or a `.dgtex` could not be read or made.
#[derive(Debug)]
pub enum Error {
    /// Not a `CZTX` version 1 file, or cut short.
    NotCtex,
    /// Not a pool directory of the game's version.
    NotPool(PoolCheck),
    /// Reading the pool failed.
    Read(io::Error),
    /// The pool file can't be opened.
    Open(FileError),
    /// The pool at `path` does not read.
    Pool { path: PathBuf, error: Box<Self> },
    /// A texture's pieces are not the chunks of `pool` (another game version).
    Pieces { key: u64, pool: String },
    /// A texture's pieces are not whole 4 KiB pages.
    Pages { key: u64 },
    /// The pool's path does not fit a `.dgtex`.
    PoolPath(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotCtex => f.write_str("not a Czft .ctex (CZTX 1) file, or cut short"),
            Self::NotPool(check) => {
                write!(f, "not a texture pool the game's version has ({check})")
            }
            Self::Read(e) => write!(f, "{e}"),
            Self::Open(e) => write!(f, "{e}"),
            Self::Pool { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Pieces { key, pool } => write!(
                f,
                "texture {key:016x}: its pieces are not the chunks of {pool} (another game version)"
            ),
            Self::Pages { key } => {
                write!(f, "texture {key:016x}: pieces are not whole 4 KiB pages")
            }
            Self::PoolPath(pool) => write!(f, "{pool}: not a path .dgtex can hold"),
        }
    }
}

impl std::error::Error for Error {}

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
/// Bytes of a texture's record; the table lists every record, then every key (`u64`).
pub const RECORD: usize = 16;
/// A row: the stored bytes' offset in [`OFF_UNIT`]s in its low bits, the address in pages above
/// [`ROW_VA_SHIFT`].
const ROW_OFF_BITS: u64 = 0x3ff_ffff;
const OFF_UNIT: u64 = 256;
const ROW_VA_SHIFT: u32 = 30;
const ROW_VA_BITS: u64 = 0x3f_ffff;
/// Bytes of a page: the unit of addresses and of the small tile alignment.
const PAGE: u32 = 4096;
/// In a record: the word with the mode bits (above [`MODE_SHIFT`]), and the word with the address
/// in pages (its [`PAGE_BITS`]; all set: not placed).
const RECORD_MODE_AT: usize = U32;
const MODE_SHIFT: u32 = 24;
const RECORD_PAGE_AT: usize = 2 * U32;
const PAGE_BITS: u32 = 0x1f_ffff;
/// Low mode bits that, all zero, make a pool of large tiles.
const LARGE_TILE_MODE: u32 = 4;
const LARGE_TILE: u32 = 64 << 10;

// `.dgtex` (DGTX v2): a 512-byte head, then the data.
const DGTX_MAGIC: &[u8] = b"DGTX";
const DGTX_VERSION: u32 = 2;
const DGTX_REPLACE: u32 = 1;
const DGTX_HEAD: usize = 512;
/// Most pieces a head lists.
const MAX_PIECES: usize = 32;
/// Longest pool path written.
const MAX_POOL_PATH: usize = 300;
/// In the head: version, action, alignment, key (`u64`), record, data length, piece count, the
/// pieces' sizes, the pool path's length (`u16`), the pool path.
const D_VERSION: usize = DGTX_MAGIC.len();
const D_ACTION: usize = D_VERSION + U32;
const D_ALIGN: usize = D_ACTION + U32;
const D_KEY: usize = D_ALIGN + U32;
const D_RECORD: usize = D_KEY + U64;
const D_LEN: usize = D_RECORD + RECORD;
const D_COUNT: usize = D_LEN + U32;
const D_SIZES: usize = D_COUNT + U32;
const D_PATH_LEN: usize = D_SIZES + MAX_PIECES * U32;
const D_PATH: usize = D_PATH_LEN + size_of::<u16>();

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(U32)?;
    let bytes = d.get(at..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

fn u64_at(d: &[u8], at: usize) -> Option<u64> {
    let end = at.checked_add(U64)?;
    let bytes = d.get(at..end)?.try_into().ok()?;
    Some(u64::from_le_bytes(bytes))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub offset: u64,
    pub compressed: u32,
    pub size: u32,
    pub place: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub key: u64,
    pub pieces: Vec<Piece>,
    pub data: Vec<u8>,
}

/// The textures of a `.ctex` file.
///
/// # Errors
/// Not a `CZTX` version 1 file, or cut short.
pub fn read(d: &[u8]) -> Result<Vec<Texture>, Error> {
    if d.get(..CTEX_MAGIC.len()) != Some(CTEX_MAGIC)
        || u32_at(d, CTEX_VERSION_AT) != Some(CTEX_VERSION)
    {
        return Err(Error::NotCtex);
    }
    let count = u32_at(d, CTEX_COUNT_AT).ok_or(Error::NotCtex)? as usize;
    let mut at = CTEX_TEXTURES_AT;
    let mut out = Vec::new();
    for _ in 0..count {
        let key = u64_at(d, at).ok_or(Error::NotCtex)?;
        let n = u32_at(d, at + TEX_PIECES).ok_or(Error::NotCtex)? as usize;
        let len = u32_at(d, at + TEX_BYTES).ok_or(Error::NotCtex)? as usize;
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
                offset: u64_at(d, p).ok_or(Error::NotCtex)?,
                compressed: u32_at(d, p + PIECE_COMPRESSED).ok_or(Error::NotCtex)?,
                size: u32_at(d, p + PIECE_SIZE).ok_or(Error::NotCtex)?,
                place: u32_at(d, p + PIECE_PLACE).ok_or(Error::NotCtex)?,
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

/// One chunk of a pool: where its stored bytes are, and where it decodes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    pub off: u64,
    /// Stored bytes, up to the next chunk's.
    pub stored: u64,
    pub va: u64,
    pub size: u64,
}

/// What `.dgtex` needs of a stock texture pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    pub chunks: Vec<Chunk>,
    pub keys: Vec<u64>,
    pub records: Vec<[u8; 16]>,
    /// Where the first record starts in the pool file.
    pub records_at: u64,
}

impl Pool {
    #[must_use]
    pub fn record(&self, key: u64) -> Option<[u8; 16]> {
        self.keys.binary_search(&key).ok().map(|i| self.records[i])
    }

    /// The address texture `key` starts at.
    #[must_use]
    pub fn base(&self, key: u64) -> Option<u64> {
        base_of(&self.record(key)?)
    }

    /// The texture whose bytes hold address `va`: the placed texture with the highest base at
    /// or below it.
    #[must_use]
    pub fn texture_of(&self, va: u64) -> Option<u64> {
        self.keys
            .iter()
            .zip(&self.records)
            .filter_map(|(k, r)| Some((base_of(r)?, *k)))
            .filter(|&(b, _)| b <= va)
            .max_by_key(|&(b, _)| b)
            .map(|(_, k)| k)
    }

    /// The chunks of texture `key`, in address order: from its base up to the next texture's.
    #[must_use]
    pub fn chunks_of(&self, key: u64) -> Vec<usize> {
        let Some(base) = self.base(key) else {
            return Vec::new();
        };
        let mut ids: Vec<usize> = (0..self.chunks.len())
            .filter(|&i| {
                self.chunks[i].va >= base && self.texture_of(self.chunks[i].va) == Some(key)
            })
            .collect();
        ids.sort_by_key(|&i| self.chunks[i].va);
        ids
    }

    /// The texture whose record starts at file offset `off`.
    #[must_use]
    pub fn record_key_at(&self, off: u64) -> Option<u64> {
        let from = off.checked_sub(self.records_at)?;
        let len = RECORD as u64;
        if from % len != 0 {
            return None;
        }
        self.keys.get(usize::try_from(from / len).ok()?).copied()
    }

    /// Puts `record` in place of texture `key`'s when it keeps the texture's address (a patch may
    /// change its format, not where its data lies); `false` when it does not, or no such texture.
    #[must_use]
    pub fn set_record(&mut self, key: u64, record: [u8; 16]) -> bool {
        let Ok(i) = self.keys.binary_search(&key) else {
            return false;
        };
        if base_of(&record) != base_of(&self.records[i]) {
            return false;
        }
        self.records[i] = record;
        true
    }

    /// The chunk whose stored bytes start at file offset `off`, and their length (up to the next
    /// chunk's).
    #[must_use]
    pub fn stored_chunk(&self, off: u64) -> Option<(usize, u64)> {
        let i = self.chunks.iter().position(|c| c.off == off)?;
        Some((i, self.chunks[i].stored))
    }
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
        || u32_at(&tail, TABLE_MAGIC.len()) != Some(TABLE_VERSION)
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
    let records: Vec<[u8; 16]> = listed[..n * RECORD].as_chunks::<RECORD>().0.to_vec();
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

/// The texture's address in its pool, from its record (`None`: not placed).
fn base_of(record: &[u8; 16]) -> Option<u64> {
    let page = u32_at(record, RECORD_PAGE_AT)? & PAGE_BITS;
    (page != 0 && page != PAGE_BITS).then_some(u64::from(page) * u64::from(PAGE))
}

/// The `.dgtex` (DGTX v2, action replace) for `tex` in `pool`, found at `pool_rel` (a
/// game-relative path, `\`-separated). `None` when the pool has no texture of that key.
///
/// # Errors
/// The texture's pieces are not that pool's chunks (another game version), or don't fit DGTX v2.
#[must_use]
pub fn to_dgtex(tex: &Texture, pool: &Pool, pool_rel: &str) -> Option<Result<Vec<u8>, Error>> {
    let record = pool.record(tex.key)?;
    Some(dgtex(tex, &record, pool, pool_rel))
}

fn dgtex(tex: &Texture, record: &[u8; 16], pool: &Pool, pool_rel: &str) -> Result<Vec<u8>, Error> {
    let wrong = || Error::Pieces {
        key: tex.key,
        pool: pool_rel.to_owned(),
    };
    let mut pieces = tex.pieces.clone();
    pieces.sort_by_key(|p| p.place);
    let mut va = base_of(record).ok_or_else(wrong)?;
    let mut place = 0u64;
    let mut sizes = Vec::new();
    for p in &pieces {
        let c = pool
            .chunks
            .iter()
            .find(|c| c.off == p.offset)
            .ok_or_else(wrong)?;
        if c.va != va || c.size != u64::from(p.size) || u64::from(p.place) != place {
            return Err(wrong());
        }
        va += c.size;
        place += c.size;
        sizes.push(p.size);
    }
    if place != tex.data.len() as u64 || sizes.is_empty() || sizes.len() > MAX_PIECES {
        return Err(wrong());
    }
    if sizes.iter().any(|s| s % PAGE != 0) {
        return Err(Error::Pages { key: tex.key });
    }
    if !pool_rel.is_ascii() || pool_rel.len() > MAX_POOL_PATH {
        return Err(Error::PoolPath(pool_rel.to_owned()));
    }
    let b = u32_at(record, RECORD_MODE_AT).unwrap_or(0);
    // vise's ttpf.py: mode 0 pools use 64 KiB tiles, others 4 KiB
    let align = if (b >> MODE_SHIFT).trailing_zeros() >= LARGE_TILE_MODE {
        LARGE_TILE
    } else {
        PAGE
    };
    let mut rec = *record;
    let word = u32_at(&rec, RECORD_PAGE_AT).unwrap_or(0) & !PAGE_BITS;
    rec[RECORD_PAGE_AT..RECORD_PAGE_AT + U32].copy_from_slice(&word.to_le_bytes());
    let mut head = vec![0u8; DGTX_HEAD];
    head[..D_VERSION].copy_from_slice(DGTX_MAGIC);
    head[D_VERSION..D_ACTION].copy_from_slice(&DGTX_VERSION.to_le_bytes());
    head[D_ACTION..D_ALIGN].copy_from_slice(&DGTX_REPLACE.to_le_bytes());
    head[D_ALIGN..D_KEY].copy_from_slice(&align.to_le_bytes());
    head[D_KEY..D_RECORD].copy_from_slice(&tex.key.to_le_bytes());
    head[D_RECORD..D_LEN].copy_from_slice(&rec);
    let len = u32::try_from(tex.data.len()).map_err(|_| wrong())?;
    head[D_LEN..D_COUNT].copy_from_slice(&len.to_le_bytes());
    head[D_COUNT..D_SIZES].copy_from_slice(&u32::try_from(sizes.len()).unwrap_or(0).to_le_bytes());
    for (i, s) in sizes.iter().enumerate() {
        let at = D_SIZES + U32 * i;
        head[at..at + U32].copy_from_slice(&s.to_le_bytes());
    }
    let rel = pool_rel.as_bytes();
    head[D_PATH_LEN..D_PATH].copy_from_slice(&u16::try_from(rel.len()).unwrap_or(0).to_le_bytes());
    head[D_PATH..D_PATH + rel.len()].copy_from_slice(rel);
    let mut data = tex.data.clone();
    // the pieces in place order are the data in order (checked above)
    head.append(&mut data);
    Ok(head)
}

/// Reads the directory of the pool at `path`.
///
/// # Errors
/// The file can't be read or is no pool.
pub fn read_pool_file(files: &dyn crate::files::Files, path: &Path) -> Result<Pool, Error> {
    let mut f = files
        .open(path)
        .map_err(error::at(path))
        .map_err(Error::Open)?;
    read_pool(&mut f).map_err(|e| Error::Pool {
        path: path.to_path_buf(),
        error: Box::new(e),
    })
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: fixture builders for other modules' tests"
)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn ctex(key: u64, pieces: &[(u64, u32, u32)], data: &[u8]) -> Vec<u8> {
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

    pub(crate) fn pool() -> Vec<u8> {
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
    fn reads_and_converts() {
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
        let rel = r"data\ttdb\vehicles\ttdb_vehicles_loose_0_1.ttpf";
        let d = to_dgtex(&t[0], &p, rel).unwrap().unwrap();
        assert_eq!(&d[..4], b"DGTX");
        assert_eq!(u32_at(&d, 8), Some(1));
        assert_eq!(u32_at(&d, 12), Some(65536));
        assert_eq!(u64_at(&d, 16), Some(0x20));
        assert_eq!(u32_at(&d, 32), Some(0xabc0_0000), "address bits cleared");
        assert_eq!((u32_at(&d, 40), u32_at(&d, 44)), (Some(3 * 4096), Some(2)));
        assert_eq!((u32_at(&d, 48), u32_at(&d, 52)), (Some(4096), Some(8192)));
        assert_eq!(&d[178..178 + rel.len()], rel.as_bytes());
        assert_eq!(&d[512..], &data[..]);
        // a piece elsewhere: another game version
        let moved = read(&ctex(
            0x20,
            &[(0x1000, 4096, 0), (0x2000, 8192, 4096)],
            &data,
        ))
        .unwrap();
        assert!(to_dgtex(&moved[0], &p, rel).unwrap().is_err());
        assert!(read_pool(&mut &b"RDS5"[..]).is_err());
    }
}
