//! DFX2 edits (`edits-*.bin`): changes to the data an `OpenSix` Lite pack appends to a game file,
//! decoded into the IR's [`Edits`].
//!
//! They go block by block, as the real vehicles pack's car fix ships them (`carfix.c`). Layout:
//! `FORMATS.md`, "`OpenSix` Lite car fix".

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::files::Files;
use crate::ir::dfx2::{Block, Damage, Edits, Mode, Patch};
use crate::span::Span;

/// The decoded edits start so.
const MAGIC: &[u8; 4] = b"DFX2";
/// A block's head: position (u64), packed and unpacked sizes, mode, edits and patches (u32 each).
const HEAD: usize = 28;
const U32: usize = size_of::<u32>();
const U64: usize = size_of::<u64>();
/// Largest decoded edits: the car fix's are 145 MB.
const MAX_EDITS: u64 = 1 << 30;
/// Bytes of a varint: 7 bits each, enough for a u64.
const MAX_VARINT: usize = 10;
const VARINT_BITS: u32 = 7;
const VARINT_MORE: u8 = 0x80;
const VARINT_VALUE: u8 = 0x7f;
/// The words of a block's head after its position: packed and unpacked sizes, mode, how many
/// damage edits and patches.
const PACKED: usize = 0;
const UNPACKED: usize = 1;
const MODE: usize = 2;
const EDITS: usize = 3;
const PATCHES: usize = 4;
/// The modes (`carfix.c`).
const ZLIB: u32 = 0;
const PLAIN: u32 = 1;
const WHOLE: u32 = 2;
const MOVED: u32 = 3;
/// The files' names: `edits[-<stem>][-<n>].bin`, for `<stem>.o6tail` (`levels` when none).
const PREFIX: &str = "edits";
const EXT: &str = "bin";
const DEFAULT_STEM: &str = "levels";
/// Bytes read to tell a file of edits by its magic: room for the zlib stream's first block head.
const SNIFF: usize = 4096;

#[derive(Debug)]
pub enum Error {
    Read {
        name: String,
        source: io::Error,
    },
    /// The decoded edits would be larger than any real ones.
    TooBig(u64),
    /// The zlib stream does not decode, or not to the size it gives.
    Inflate,
    Magic,
    /// The edits end inside a block's head or data.
    Short,
    /// A block of a mode `carfix.c` does not know.
    Mode(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { name, source } => write!(f, "{name}: {source}"),
            Self::TooBig(n) => write!(f, "DFX2 edits: {n} bytes decoded, more than any real ones"),
            Self::Inflate => f.write_str("DFX2 edits: the zlib stream does not decode to its size"),
            Self::Magic => f.write_str("DFX2 edits: no DFX2 magic"),
            Self::Short => f.write_str("DFX2 edits: cut short"),
            Self::Mode(m) => write!(
                f,
                "DFX2 edits: a block of mode {m}, which carfix.c does not know"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// A block's head, its data not yet read: the block and how many damage edits and patches it has.
struct Head {
    block: Block,
    edits: u32,
    patches: u32,
}

/// The varint at `*at` of `d` (`carfix.c` `var`), moving `*at` past it.
fn varint(d: &[u8], at: &mut usize) -> Result<u64, Error> {
    let mut v = 0u64;
    for i in 0..MAX_VARINT {
        let b = *d.get(*at).ok_or(Error::Short)?;
        *at += 1;
        let shift = VARINT_BITS * u32::try_from(i).map_err(|_| Error::Short)?;
        v |= u64::from(b & VARINT_VALUE)
            .checked_shl(shift)
            .unwrap_or_default();
        if b & VARINT_MORE == 0 {
            return Ok(v);
        }
    }
    Err(Error::Short)
}

/// `n` as an index; one past `usize` is past any data.
fn index(n: u64) -> Result<usize, Error> {
    usize::try_from(n).map_err(|_| Error::Short)
}

/// The varint at `*at` of `d` as an index.
fn varint_index(d: &[u8], at: &mut usize) -> Result<usize, Error> {
    let v = varint(d, at)?;
    index(v)
}

/// The varint at `*at` of `d` as a size.
fn varint_u32(d: &[u8], at: &mut usize) -> Result<u32, Error> {
    let v = varint(d, at)?;
    u32::try_from(v).map_err(|_| Error::Short)
}

/// The bytes of `d` in `span`.
fn bytes(d: &[u8], span: Span) -> Result<&[u8], Error> {
    span.of(d).ok_or(Error::Short)
}

fn u32_at(d: &[u8], at: usize) -> Result<u32, Error> {
    let b = d.get(at..at + U32).ok_or(Error::Short)?;
    Ok(u32::from_le_bytes(b.try_into().map_err(|_| Error::Short)?))
}

fn u64_at(d: &[u8], at: usize) -> Result<u64, Error> {
    let b = d.get(at..at + U64).ok_or(Error::Short)?;
    Ok(u64::from_le_bytes(b.try_into().map_err(|_| Error::Short)?))
}

/// A block's head at `at` of `d`, its data not yet read.
fn head(d: &[u8], at: usize) -> Result<Head, Error> {
    let word = |k: usize| u32_at(d, at + U64 + k * U32);
    let mode = match word(MODE)? {
        ZLIB => Mode::Zlib,
        PLAIN => Mode::Plain,
        WHOLE => Mode::Whole,
        // its new place comes first in its data
        MOVED => Mode::Moved {
            to: 0,
            packed: 0,
            unpacked: 0,
        },
        m => return Err(Error::Mode(m)),
    };
    let block = Block {
        at: u64_at(d, at)?,
        packed: word(PACKED)?,
        unpacked: word(UNPACKED)?,
        mode,
        damage: Vec::new(),
        patches: Vec::new(),
    };
    Ok(Head {
        block,
        edits: word(EDITS)?,
        patches: word(PATCHES)?,
    })
}

/// Walks a block's data from `at` (`carfix.c` `wmain`): its new place when moved, then its damage
/// edits and patches. The block, and where its data ends.
fn walk(d: &[u8], h: Head, mut at: usize) -> Result<(Block, usize), Error> {
    let Head {
        mut block,
        edits,
        patches,
    } = h;
    if matches!(block.mode, Mode::Moved { .. }) {
        let to = varint(d, &mut at)?;
        let packed = varint_u32(d, &mut at)?;
        let unpacked = varint_u32(d, &mut at)?;
        block.mode = Mode::Moved {
            to,
            packed,
            unpacked,
        };
    }
    for _ in 0..edits {
        let v = varint(d, &mut at)?;
        block.damage.push(Damage {
            pairs: v >> 1,
            set: v & 1 == 1,
        });
    }
    for _ in 0..patches {
        let skip = varint_index(d, &mut at)?;
        let len = varint_index(d, &mut at)?;
        let span = Span { at, len };
        at += bytes(d, span)?.len();
        block.patches.push(Patch { skip, bytes: span });
    }
    Ok((block, at))
}

/// Edits from their stored form, the files joined: a u32 decoded size, then a zlib stream of
/// `DFX2`, a u32 block count, the blocks' heads, then each block's data.
///
/// # Errors
/// The stream does not decode to its size, or the edits are malformed.
pub fn parse(stored: &[u8]) -> Result<Edits, Error> {
    let size = u64::from(u32_at(stored, 0)?);
    if size > MAX_EDITS {
        return Err(Error::TooBig(size));
    }
    let mut data = Vec::new();
    flate2::read::ZlibDecoder::new(&stored[U32..])
        .take(size.saturating_add(1))
        .read_to_end(&mut data)
        .map_err(|_| Error::Inflate)?;
    if data.len() as u64 != size {
        return Err(Error::Inflate);
    }
    if !data.starts_with(MAGIC) {
        return Err(Error::Magic);
    }
    let count = u32_at(&data, MAGIC.len())?;
    let count = index(u64::from(count))?;
    let heads = MAGIC.len() + U32;
    let mut at = count
        .checked_mul(HEAD)
        .and_then(|n| n.checked_add(heads))
        .filter(|e| *e <= data.len())
        .ok_or(Error::Short)?;
    let mut blocks = BTreeMap::new();
    for i in 0..count {
        let h = head(&data, heads + i * HEAD)?;
        let (b, end) = walk(&data, h, at)?;
        at = end;
        blocks.insert(b.result().0, b);
    }
    Ok(Edits { data, blocks })
}

/// The files of edits in `dir`, by the stem of the data they change (`levels`, `packs`).
///
/// Each in the order to join them: `edits[-<stem>][-<n>].bin` (the real vehicles pack's
/// `fix-cars.ps1` pairs `edits-1.bin` ... with `levels.o6tail`, `edits-packs-1.bin` ... with
/// `packs.o6tail`). Only those whose first file decodes to the `DFX2` magic.
#[must_use]
pub fn files(fs: &dyn Files, dir: &Path) -> BTreeMap<String, Vec<PathBuf>> {
    let mut found: BTreeMap<String, Vec<(u32, PathBuf)>> = BTreeMap::new();
    for f in fs.list(dir).into_iter().flatten() {
        let Some(name) = f
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
        else {
            continue;
        };
        let Some(rest) = name
            .strip_suffix(EXT)
            .and_then(|s| s.strip_suffix('.'))
            .and_then(|s| s.strip_prefix(PREFIX))
        else {
            continue;
        };
        let mut parts: Vec<&str> = rest.split('-').skip(1).collect();
        if !rest.is_empty() && !rest.starts_with('-') {
            continue;
        }
        let n = parts
            .last()
            .copied()
            .map(str::parse::<u32>)
            .and_then(Result::ok);
        if n.is_some() {
            parts.pop();
        }
        let stem = match parts[..] {
            [] => DEFAULT_STEM.to_owned(),
            [s] if s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => s.to_owned(),
            _ => continue,
        };
        found
            .entry(stem)
            .or_default()
            .push((n.unwrap_or_default(), f));
    }
    found
        .into_iter()
        .map(|(stem, mut parts)| {
            parts.sort();
            (stem, parts.into_iter().map(|(_, p)| p).collect::<Vec<_>>())
        })
        .filter(|(_, parts)| parts.first().is_some_and(|f| sniff(fs, f)))
        .collect()
}

/// Whether `f` starts with a decoded size and a zlib stream of `DFX2`.
fn sniff(fs: &dyn Files, f: &Path) -> bool {
    let Ok(len) = fs.meta(f).map(|m| m.len) else {
        return false;
    };
    let want = usize::try_from(len).map_or(SNIFF, |n| n.min(SNIFF));
    let Ok(head) = fs.read_at(f, 0, want) else {
        return false;
    };
    let mut magic = [0u8; MAGIC.len()];
    head.get(U32..).is_some_and(|z| {
        flate2::read::ZlibDecoder::new(z)
            .read_exact(&mut magic)
            .is_ok()
    }) && magic == *MAGIC
}

/// Reads the edits of `parts`, joined in that order.
///
/// # Errors
/// A file does not read, or the edits do not ([`parse`]).
pub fn read(fs: &dyn Files, parts: &[PathBuf]) -> Result<Edits, Error> {
    let mut stored = Vec::new();
    for p in parts {
        let b = fs.read(p).map_err(|source| Error::Read {
            name: p.display().to_string(),
            source,
        })?;
        stored.extend_from_slice(&b);
    }
    parse(&stored)
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: edits builders for the rebuild's tests"
)]
pub(crate) mod tests;
