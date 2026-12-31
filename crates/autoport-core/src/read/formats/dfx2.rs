//! DFX2 edits (`edits-*.bin`): changes to the data an `OpenSix` Lite pack appends to a game file.
//!
//! They go block by block, as the real vehicles pack's car fix ships them (`carfix.c`). Layout:
//! `FORMATS.md`, "`OpenSix` Lite car fix".

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::{fmt, ops::Range};

use crate::files::Files;
use crate::span::Span;

/// The decoded edits start so.
const MAGIC: &[u8; 4] = b"DFX2";
/// A block's head: position (u64), packed and unpacked sizes, mode, edits and patches (u32 each).
const HEAD: usize = 28;
const U32: usize = size_of::<u32>();
const U64: usize = size_of::<u64>();
/// Largest decoded edits: the car fix's are 145 MB.
const MAX_EDITS: u64 = 1 << 30;
/// Largest block, unpacked: the car fix's largest is 64 MB.
const MAX_BLOCK: u64 = 1 << 28;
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
/// A damage edit sets 2 bytes, at an even distance from the one before.
const EDIT_LEN: usize = 2;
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
    /// A block's change falls outside its bytes.
    Outside {
        at: u64,
    },
    /// A block does not unpack to the size its head gives.
    BlockSize {
        at: u64,
        have: usize,
        size: u32,
    },
    /// A whole-block replacement that is not one patch of the block's size.
    Whole {
        at: u64,
    },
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
            Self::Outside { at } => {
                write!(f, "DFX2 edits: the block at {at} changes bytes outside it")
            }
            Self::BlockSize { at, have, size } => write!(
                f,
                "DFX2 edits: the block at {at} unpacks to {have} bytes, not {size}; the data is not the one the edits are for"
            ),
            Self::Whole { at } => write!(
                f,
                "DFX2 edits: the block at {at} is replaced by other than one patch of its size"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// How a block is changed (`carfix.c` `mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// 0: a zlib stream, unpacked, changed and packed again in its room.
    Zlib,
    /// 1: bytes stored as they are, changed in place.
    Plain,
    /// 2: the stored bytes replaced whole by the one patch.
    Whole,
    /// 3: a zlib stream unpacked, made `unpacked` bytes long (zeros), changed and packed into
    /// `packed` bytes at `to`, past the end of the data; the block itself stays.
    Moved { to: u64, packed: u32, unpacked: u32 },
}

/// One block of the data the edits change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Where it is in the appended data.
    pub at: u64,
    pub packed: u32,
    pub unpacked: u32,
    pub mode: Mode,
    edits: u32,
    patches: u32,
    /// Its damage edits and patches in the decoded edits.
    ops: Range<usize>,
}

impl Block {
    /// Where the changed block is, its stored and its unpacked size: where it was, or, moved,
    /// where it went. A whole-block replacement's unpacked size is not given (0).
    #[must_use]
    pub const fn result(&self) -> (u64, u32, u32) {
        match self.mode {
            Mode::Moved {
                to,
                packed,
                unpacked,
            } => (to, packed, unpacked),
            Mode::Zlib | Mode::Plain | Mode::Whole => (self.at, self.packed, self.unpacked),
        }
    }
}

/// The decoded edits of one appended file, and their blocks by where each changed one is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edits {
    data: Vec<u8>,
    blocks: BTreeMap<u64, Block>,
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
fn head(d: &[u8], at: usize) -> Result<Block, Error> {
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
    Ok(Block {
        at: u64_at(d, at)?,
        packed: word(PACKED)?,
        unpacked: word(UNPACKED)?,
        mode,
        edits: word(EDITS)?,
        patches: word(PATCHES)?,
        ops: 0..0,
    })
}

/// Walks block `b`'s data from `at` (`carfix.c` `wmain`): its new place when moved, then its damage
/// edits and patches. Where its data ends.
fn walk(d: &[u8], b: &mut Block, mut at: usize) -> Result<usize, Error> {
    if matches!(b.mode, Mode::Moved { .. }) {
        let to = varint(d, &mut at)?;
        let packed = varint_u32(d, &mut at)?;
        let unpacked = varint_u32(d, &mut at)?;
        b.mode = Mode::Moved {
            to,
            packed,
            unpacked,
        };
    }
    let start = at;
    for _ in 0..b.edits {
        varint(d, &mut at)?;
    }
    for _ in 0..b.patches {
        varint(d, &mut at)?;
        let len = varint_index(d, &mut at)?;
        at += bytes(d, Span { at, len })?.len();
    }
    b.ops = start..at;
    Ok(at)
}

impl Edits {
    /// Reads edits from their stored form, the files joined: a u32 decoded size, then a zlib stream
    /// of `DFX2`, a u32 block count, the blocks' heads, then each block's data.
    ///
    /// # Errors
    /// The stream does not decode to its size, or the edits are malformed.
    pub fn read(stored: &[u8]) -> Result<Self, Error> {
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
            let mut b = head(&data, heads + i * HEAD)?;
            at = walk(&data, &mut b, at)?;
            blocks.insert(b.result().0, b);
        }
        Ok(Self { data, blocks })
    }

    /// The block whose changed form is at `at` of the appended data.
    #[must_use]
    pub fn at(&self, at: u64) -> Option<&Block> {
        self.blocks.get(&at)
    }

    /// How many blocks there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// The stored bytes a whole-block replacement puts in place of `b`'s.
    ///
    /// # Errors
    /// `b` is not one patch at its start of its stored size.
    pub fn whole(&self, b: &Block) -> Result<&[u8], Error> {
        let d = &self.data;
        let mut at = b.ops.start;
        let off = varint(d, &mut at)?;
        let len = varint_index(d, &mut at)?;
        let one = b.edits == 0 && b.patches == 1 && off == 0;
        if b.mode != Mode::Whole || !one || index(u64::from(b.packed))? != len {
            return Err(Error::Whole { at: b.at });
        }
        bytes(d, Span { at, len })
    }

    /// The unpacked bytes of `b` once changed, from its stored bytes `old` where it was: unpacked
    /// (zlib, unless plain), made longer when moved, then its damage edits (2 bytes set to `ff ff`
    /// or `00 00`) and its patches applied (`carfix.c` `work`).
    ///
    /// # Errors
    /// A whole-block replacement (see [`Self::whole`]), `old` does not unpack to the block's size,
    /// or a change falls outside it.
    pub fn changed(&self, b: &Block, old: &[u8]) -> Result<Vec<u8>, Error> {
        let mut raw = match b.mode {
            Mode::Whole => return Err(Error::Whole { at: b.at }),
            Mode::Plain => old.to_vec(),
            Mode::Zlib | Mode::Moved { .. } => {
                let mut out = Vec::new();
                flate2::read::ZlibDecoder::new(old)
                    .take(MAX_BLOCK)
                    .read_to_end(&mut out)
                    .map_err(|_| Error::Inflate)?;
                out
            }
        };
        if raw.len() != index(u64::from(b.unpacked))? {
            return Err(Error::BlockSize {
                at: b.at,
                have: raw.len(),
                size: b.unpacked,
            });
        }
        if let Mode::Moved { unpacked, .. } = b.mode {
            let longer = index(u64::from(unpacked))?.max(raw.len());
            raw.resize(longer, 0);
        }
        self.apply(b, &mut raw)?;
        Ok(raw)
    }

    /// `b`'s damage edits, then its patches, on its unpacked bytes `raw`.
    fn apply(&self, b: &Block, raw: &mut [u8]) -> Result<(), Error> {
        let d = &self.data;
        let outside = || Error::Outside { at: b.at };
        let mut at = b.ops.start;
        let mut o = 0usize;
        for _ in 0..b.edits {
            let v = varint(d, &mut at)?;
            let step = index(v >> 1)?.checked_mul(EDIT_LEN).ok_or_else(outside)?;
            o = o.checked_add(step).ok_or_else(outside)?;
            let fill = if v & 1 == 1 { u8::MAX } else { 0 };
            let span = Span {
                at: o,
                len: EDIT_LEN,
            };
            span.of_mut(raw).ok_or_else(outside)?.fill(fill);
        }
        o = 0;
        for _ in 0..b.patches {
            let step = varint_index(d, &mut at)?;
            o = o.checked_add(step).ok_or_else(outside)?;
            let len = varint_index(d, &mut at)?;
            let new = bytes(d, Span { at, len })?;
            at += len;
            let span = Span { at: o, len };
            span.of_mut(raw).ok_or_else(outside)?.copy_from_slice(new);
        }
        Ok(())
    }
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
/// A file does not read, or the edits do not ([`Edits::read`]).
pub fn read(fs: &dyn Files, parts: &[PathBuf]) -> Result<Edits, Error> {
    let mut stored = Vec::new();
    for p in parts {
        let b = fs.read(p).map_err(|source| Error::Read {
            name: p.display().to_string(),
            source,
        })?;
        stored.extend_from_slice(&b);
    }
    Edits::read(&stored)
}

#[cfg(test)]
mod tests;
