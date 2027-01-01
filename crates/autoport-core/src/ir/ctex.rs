//! A Czft `.ctex`'s textures and the directory of a game texture pool (`.ttpf`), decoded
//! (`read/formats/ctex.rs`); `write/dgtex.rs` makes vise-textures' `.dgtex` of them.
//!
//! Layouts: `FORMATS.md`, "`.ctex`".

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::PathBuf;

use crate::error::FileError;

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

/// Bytes of a texture's record; the table lists every record, then every key (`u64`).
pub const RECORD: usize = 16;
/// Bytes of a page: the unit of addresses and of the small tile alignment.
pub const PAGE: u32 = 4096;
/// In a record: the word with the address in pages (its [`PAGE_BITS`]; all set: not placed).
pub const RECORD_PAGE_AT: usize = 2 * size_of::<u32>();
pub const PAGE_BITS: u32 = 0x1f_ffff;

/// The little-endian `u32` at `at` of `d`, when it has one there.
#[must_use]
pub fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(size_of::<u32>())?;
    let bytes = d.get(at..end)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes))
}

/// The little-endian `u64` at `at` of `d`, when it has one there.
#[must_use]
pub fn u64_at(d: &[u8], at: usize) -> Option<u64> {
    let end = at.checked_add(size_of::<u64>())?;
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
    pub records: Vec<[u8; RECORD]>,
    /// Where the first record starts in the pool file.
    pub records_at: u64,
}

impl Pool {
    #[must_use]
    pub fn record(&self, key: u64) -> Option<[u8; RECORD]> {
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
    pub fn set_record(&mut self, key: u64, record: [u8; RECORD]) -> bool {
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

/// The texture's address in its pool, from its record (`None`: not placed).
#[must_use]
pub fn base_of(record: &[u8; RECORD]) -> Option<u64> {
    let page = u32_at(record, RECORD_PAGE_AT)? & PAGE_BITS;
    (page != 0 && page != PAGE_BITS).then_some(u64::from(page) * u64::from(PAGE))
}

/// A texture pool (`.ttpf`), not an archive, by its game-relative name.
#[must_use]
pub fn is_pool(file: &str) -> bool {
    std::path::Path::new(file)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("ttpf"))
}

/// A game texture pool as read for a writer: its file, and its directory or why that did not read.
#[derive(Debug)]
pub struct GamePool {
    pub path: PathBuf,
    pub pool: Result<Pool, Error>,
}

/// The game's texture pools some ranges name, by the ranges' file name (`/`-separated); a pool
/// the game lacks is not there.
pub type Pools = BTreeMap<String, GamePool>;
