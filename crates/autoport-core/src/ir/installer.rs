//! An installer's `modifs.zip` + `liste.txt` (Seat Leon), decoded: every file it makes over
//! vicerpf's `car copy` output, and how. A node of the car IR.
//!
//! The reader (`read/formats/vicerpf.rs`) decodes the list and its diffs when scanned; the writer
//! (`write/copies/sources.rs`) makes each file from the copy's, the game's or its own bytes.
//! Layout: FORMATS.md -> "vicerpf".

use crate::text::SHA_LEN;

/// A SHA-256 digest.
pub type Sha = [u8; SHA_LEN];

/// Every file an installer lists, in its order (`CopySource::Liste`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installer {
    pub files: Vec<File>,
}

/// A file an installer makes: its path in the mod, its size and digest, and how it is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub size: usize,
    pub sha256: Sha,
    pub make: Make,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Make {
    /// The zip's own bytes.
    New(Vec<u8>),
    /// `car copy` output, as it is.
    Copied,
    /// `car copy` output with a diff.
    CopiedDiff(Patch),
    /// The game's stock entry of the same path with a diff.
    StockDiff(Patch),
}

/// A diff: the digest its source must have, and the pieces of the result in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    pub source: Sha,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// `len` bytes of the source from `at`.
    Source { at: usize, len: usize },
    /// The diff's own bytes.
    Own(Vec<u8>),
}
