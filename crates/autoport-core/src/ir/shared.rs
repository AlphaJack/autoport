//! What the new cars' shared tables become: files staged, byte ranges served.
//!
//! As a build leaves them in the cache (`write/shared.rs`) and a later start reads them back
//! (`read/copies.rs` `cached`).

use bytes::Bytes;

use crate::vise::Staged;

/// Bytes to serve for reads of `file` at `offset`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Serve {
    pub file: String,
    pub offset: u64,
    pub bytes: Bytes,
}

/// The shared tables' cache, read back: its files for the VISE package, its byte ranges, the
/// vehicle catalogue decoded (when s21 cars changed it).
#[derive(Debug, Default)]
pub struct Cached {
    pub staged: Vec<Staged>,
    pub serve: Vec<Serve>,
    pub catalogue: Option<Vec<u8>>,
}
