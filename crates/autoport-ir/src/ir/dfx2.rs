//! DFX2 edits, decoded (`read/formats/dfx2.rs`).
//!
//! How an `OpenSix` Lite pack's car fix changes the data the pack appends to a game file, block by
//! block (`carfix.c`); `write/rebuild/edited.rs` applies them. Layout: `FORMATS.md`, "`OpenSix`
//! Lite car fix".

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::span::Span;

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

/// A damage edit: 2 bytes set, `pairs` pairs of bytes past the one before (the first from the
/// block's start).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Damage {
    pub pairs: u64,
    /// Set to `ff ff`, or else to `00 00`.
    pub set: bool,
}

/// A patch: bytes put `skip` bytes past the one before's start (the first from the block's start).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    pub skip: usize,
    /// Its bytes, in [`Edits::data`].
    pub bytes: Span,
}

/// One block of the data the edits change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Where it is in the appended data.
    pub at: u64,
    pub packed: u32,
    pub unpacked: u32,
    pub mode: Mode,
    /// Its damage edits, applied first.
    pub damage: Vec<Damage>,
    /// Its patches, applied after them.
    pub patches: Vec<Patch>,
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

/// The edits of one appended file: their blocks by where each changed one is, and the bytes their
/// patches put.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edits {
    pub data: Vec<u8>,
    pub blocks: BTreeMap<u64, Block>,
}

impl Edits {
    /// The block whose changed form is at `at` of the appended data.
    #[must_use]
    pub fn at(&self, at: u64) -> Option<&Block> {
        self.blocks.get(&at)
    }

    /// The bytes `p` puts, if the edits hold them.
    #[must_use]
    pub fn bytes(&self, p: &Patch) -> Option<&[u8]> {
        p.bytes.of(&self.data)
    }
}

/// The DFX2 edits of the data an `OpenSix` Lite pack appends to a game file (its car fix's).
#[derive(Debug)]
pub struct FileEdits {
    /// The game file, e.g. `levels.rpf`.
    pub file: String,
    /// The files of edits, joined in this order.
    pub parts: Vec<PathBuf>,
    pub edits: Edits,
}
