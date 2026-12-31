//! Entries read with the DFX2 edits of their chunks (`read::formats::dfx2`): the data an `OpenSix`
//! Lite pack appends, as its car fix changes it, decoded straight from the changed blocks. Nothing is
//! packed again: a changed chunk's bytes are what the fix's own tool would unpack from it.

use std::io::Read as _;

use vicerpf_core::rpf::{Archive, Chunk, Entry, Source};

use super::EditError;
use crate::read::formats::dfx2::{Block, Edits, Mode};
use crate::read::game::ZLIB;

/// A chunk's codec: stored as it is.
const STORED: u8 = 0;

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
            let d = match self.block(at) {
                Some(b) => self.changed(ar, b, (c, at))?,
                None => {
                    let room = usize::try_from(c.stored + c.pad)?;
                    let raw = read_at(&*ar.src, at, room)?;
                    decode(&raw, c, at)?
                }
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
            return decode(self.edits.whole(b)?, c, at);
        }
        let want = if b.mode == Mode::Plain { STORED } else { ZLIB };
        if c.codec != want {
            return Err(EditError::Codec { at, codec: c.codec });
        }
        // the block's stored bytes where it was, before the fix
        let len = usize::try_from(b.packed)?;
        let old = read_at(&*ar.src, self.at + b.at, len)?;
        Ok(self.edits.changed(b, &old)?)
    }
}
