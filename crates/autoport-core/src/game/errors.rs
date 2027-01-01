//! Why the game can't be opened or read, and why a component can't be rebuilt from it.

use std::sync::Arc;

use super::EXE;

/// Why the game can't be opened. Kept with the game it was for, so it is cloned.
#[derive(Debug, Clone, thiserror::Error)]
pub enum OpenError {
    #[error("{EXE} not found in the game folder", EXE = EXE)]
    NoExe,
    /// vicerpf can't read the executable's keys.
    #[error("{EXE}: {0:#}", EXE = EXE)]
    Exe(#[source] Arc<anyhow::Error>),
}

/// Why the game's archives don't give what was asked of them.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A game file is not in the game folder.
    #[error("{0} not found in the game folder")]
    NotFound(String),
    /// vicerpf-core can't open an archive or decode an entry.
    #[error("{0:#}")]
    Archive(#[source] anyhow::Error),
    /// No entry or index holds the byte.
    #[error("{file} has nothing at 0x{offset:x}")]
    Nothing { file: String, offset: u64 },
    /// The archives nest deeper than any real one.
    #[error("{file} at 0x{offset:x}: archives nested too deep")]
    TooDeep { file: String, offset: u64 },
    /// Not exactly one entry has the key.
    #[error("{file} has {count} entries {key:016x}")]
    Entries {
        file: String,
        count: usize,
        key: u64,
    },
    /// The byte is in an archive's index.
    #[error("{file} at 0x{offset:x} is an archive's index, not a resource")]
    Index { file: String, offset: u64 },
    /// The byte is inside a resource but starts none of its chunks (another game version).
    #[error(
        "{file} at 0x{offset:x} is inside resource {resource:016x} but not at one of its chunks (another game version)"
    )]
    NotAChunk {
        file: String,
        offset: u64,
        resource: u64,
    },
    /// A resource's data is not the size its index gives.
    #[error("resource {key:016x} is {len} bytes, its index says {size}")]
    LooseSize { key: u64, len: usize, size: u64 },
    /// A nested archive is not rebuilt as a file of its own.
    #[error("{0} is a nested archive, not rebuilt whole")]
    Nested(String),
}
