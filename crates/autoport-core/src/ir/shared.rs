//! What the new cars' shared tables become, as a build leaves them in the cache
//! (`write/shared.rs`) and a later start reads them back (`read/copies.rs` `cached`): the files
//! staged, the byte ranges served and the game files rebuilt whole.

use bytes::Bytes;

use crate::vise::Staged;

/// Bytes to serve for reads of `file` at `offset`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serve {
    pub file: String,
    pub offset: u64,
    pub bytes: Bytes,
}

/// A game file rebuilt whole ([`crate::game::Archives::rebuild_file`]).
#[derive(Debug, Clone)]
pub struct Unsigned {
    /// The game file (`common.rpf`).
    pub file: String,
    /// Where it is, and its path in the package (`overrides/g/common.rpf`).
    pub staged: Staged,
}

/// The shared tables' cache, read back: its files for the VISE package, its byte ranges, the
/// vehicle catalogue decoded (when s21 cars changed it) and the game files rebuilt whole.
#[derive(Debug, Default)]
pub struct Cached {
    pub staged: Vec<Staged>,
    pub serve: Vec<Serve>,
    pub catalogue: Option<Vec<u8>>,
    pub unsigned: Vec<Unsigned>,
}
