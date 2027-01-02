//! Entries read with the DFX2 edits of their chunks (`ir::dfx2`): the data an `OpenSix`
//! Lite pack appends, as its car fix changes it, decoded straight from the changed blocks. Nothing is
//! packed again: a changed chunk's bytes are what the fix's own tool would unpack from it.

use std::io::Read as _;

use vicerpf_core::rpf::{Archive, Chunk, Entry, Source};

use super::{ChangeError, EditError};
use autoport_ir::game::ZLIB;
use autoport_ir::ir::dfx2::{Block, Edits, Mode};
use autoport_ir::span::Span;

/// A chunk's codec: stored as it is.
const STORED: u8 = 0;
/// Largest block, unpacked: the car fix's largest is 64 MB.
const MAX_BLOCK: u64 = 1 << 28;
/// A damage edit sets 2 bytes, at an even distance from the one before.
const EDIT_LEN: usize = 2;

/// The edits of the data appended to one game file.
pub(super) struct Edited<'a> {
    pub(super) edits: &'a Edits,
    /// Where the appended data starts in the game file.
    pub(super) at: u64,
}

/// Where each of `e`'s chunks starts in the file `ar` is read from: they end its stored bytes, one
/// after the other (as vicerpf-core reads them).
fn starts(ar: &Archive, e: &Entry) -> Vec<u64> {
    let room = |c: &Chunk| u64::from(c.stored) + u64::from(c.pad);
    let chunked: u64 = e.chunks.iter().map(room).sum();
    let mut at = ar.base + e.offset + e.stored.saturating_sub(chunked);
    e.chunks
        .iter()
        .map(|c| {
            let start = at;
            at += room(c);
            start
        })
        .collect()
}

/// `len` bytes at `at` of `src`.
fn read_at(src: &dyn Source, at: u64, len: usize) -> Result<Vec<u8>, EditError> {
    src.read_at(at, len).map_err(EditError::Archive)
}

/// `raw`, a chunk's stored bytes (its padding may follow), decoded.
fn decode(raw: &[u8], c: &Chunk, at: u64) -> Result<Vec<u8>, EditError> {
    let size = usize::try_from(c.size)?;
    let short = |have: usize| EditError::ChunkSize {
        at,
        have,
        size: c.size,
    };
    match c.codec {
        STORED => raw
            .get(..size)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| short(raw.len())),
        ZLIB => {
            let mut out = Vec::with_capacity(size);
            flate2::read::ZlibDecoder::new(raw)
                .take(u64::from(c.size) + 1)
                .read_to_end(&mut out)
                .map_err(|_| EditError::Inflate { at })?;
            Ok(out)
        }
        codec => Err(EditError::Codec { at, codec }),
    }
}

impl Edited<'_> {
    /// The block whose changed form is at `at` of the game file.
    fn block(&self, at: u64) -> Option<&Block> {
        at.checked_sub(self.at).and_then(|t| self.edits.at(t))
    }

    /// Whether the edits change a chunk of `e`.
    pub(super) fn touches(&self, ar: &Archive, e: &Entry) -> bool {
        starts(ar, e).into_iter().any(|s| self.block(s).is_some())
    }

    /// `e` of `ar` decoded, the chunks the edits change as they change them, the others as stored.
    ///
    /// # Errors
    /// `e` is encrypted, a block is not the size or codec of its chunk, or a chunk does not decode.
    pub(super) fn read(&self, ar: &Archive, e: &Entry) -> Result<Vec<u8>, EditError> {
        if e.cipher.is_some() {
            return Err(EditError::Encrypted);
        }
        let mut out = Vec::new();
        for (c, at) in e.chunks.iter().zip(starts(ar, e)) {
            let d = if let Some(b) = self.block(at) {
                self.changed(ar, b, (c, at))?
            } else {
                let room = usize::try_from(c.stored + c.pad)?;
                let raw = read_at(&*ar.src, at, room)?;
                decode(&raw, c, at)?
            };
            if d.len() != usize::try_from(c.size)? {
                return Err(EditError::ChunkSize {
                    at,
                    have: d.len(),
                    size: c.size,
                });
            }
            out.extend(d);
        }
        if out.len() as u64 != e.size {
            return Err(EditError::EntrySize {
                have: out.len(),
                size: e.size,
            });
        }
        Ok(out)
    }

    /// Chunk `c` (at `at`) as block `b` changes it.
    fn changed(
        &self,
        ar: &Archive,
        b: &Block,
        (c, at): (&Chunk, u64),
    ) -> Result<Vec<u8>, EditError> {
        let (_, packed, unpacked) = b.result();
        let whole = b.mode == Mode::Whole;
        if packed != c.stored || (!whole && unpacked != c.size) {
            return Err(EditError::Block {
                at,
                stored: c.stored,
                size: c.size,
            });
        }
        if whole {
            return decode(whole_bytes(self.edits, b)?, c, at);
        }
        let want = if b.mode == Mode::Plain { STORED } else { ZLIB };
        if c.codec != want {
            return Err(EditError::Codec { at, codec: c.codec });
        }
        // the block's stored bytes where it was, before the fix
        let len = usize::try_from(b.packed)?;
        let old = read_at(&*ar.src, self.at + b.at, len)?;
        Ok(changed(self.edits, b, &old)?)
    }
}

/// The stored bytes a whole-block replacement puts in place of `b`'s.
///
/// # Errors
/// `b` is not one patch at its start of its stored size.
pub(super) fn whole_bytes<'e>(edits: &'e Edits, b: &Block) -> Result<&'e [u8], ChangeError> {
    let not_whole = || ChangeError::Whole { at: b.at };
    let [p] = b.patches.as_slice() else {
        return Err(not_whole());
    };
    let packed = usize::try_from(b.packed).map_err(|_| not_whole())?;
    if b.mode != Mode::Whole || !b.damage.is_empty() || p.skip != 0 || p.bytes.len != packed {
        return Err(not_whole());
    }
    edits.bytes(p).ok_or_else(not_whole)
}

/// The unpacked bytes of `b` once changed, from its stored bytes `old` where it was: unpacked
/// (zlib, unless plain), made longer when moved, then its damage edits (2 bytes set to `ff ff`
/// or `00 00`) and its patches applied (`carfix.c` `work`).
///
/// # Errors
/// A whole-block replacement (see [`whole_bytes`]), `old` does not unpack to the block's size,
/// or a change falls outside it.
pub(super) fn changed(edits: &Edits, b: &Block, old: &[u8]) -> Result<Vec<u8>, ChangeError> {
    let mut raw = match b.mode {
        Mode::Whole => return Err(ChangeError::Whole { at: b.at }),
        Mode::Plain => old.to_vec(),
        Mode::Zlib | Mode::Moved { .. } => {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(old)
                .take(MAX_BLOCK)
                .read_to_end(&mut out)
                .map_err(|_| ChangeError::Inflate)?;
            out
        }
    };
    let size = |have: usize| ChangeError::BlockSize {
        at: b.at,
        have,
        size: b.unpacked,
    };
    if u32::try_from(raw.len()).ok() != Some(b.unpacked) {
        return Err(size(raw.len()));
    }
    if let Mode::Moved { unpacked, .. } = b.mode {
        let longer = usize::try_from(unpacked).map_err(|_| size(raw.len()))?;
        raw.resize(longer.max(raw.len()), 0);
    }
    apply(edits, b, &mut raw)?;
    Ok(raw)
}

/// `b`'s damage edits, then its patches, on its unpacked bytes `raw`.
fn apply(edits: &Edits, b: &Block, raw: &mut [u8]) -> Result<(), ChangeError> {
    let outside = || ChangeError::Outside { at: b.at };
    let mut o = 0usize;
    for d in &b.damage {
        let pairs = usize::try_from(d.pairs).map_err(|_| outside())?;
        let step = pairs.checked_mul(EDIT_LEN).ok_or_else(outside)?;
        o = o.checked_add(step).ok_or_else(outside)?;
        let fill = if d.set { u8::MAX } else { 0 };
        let span = Span {
            at: o,
            len: EDIT_LEN,
        };
        span.of_mut(raw).ok_or_else(outside)?.fill(fill);
    }
    o = 0;
    for p in &b.patches {
        o = o.checked_add(p.skip).ok_or_else(outside)?;
        let new = edits.bytes(p).ok_or_else(outside)?;
        let span = Span {
            at: o,
            len: p.bytes.len,
        };
        span.of_mut(raw).ok_or_else(outside)?.copy_from_slice(new);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
