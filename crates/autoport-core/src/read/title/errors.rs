//! Why the title can't be opened or read, and why a component can't be rebuilt from it.

use std::fmt;
use std::sync::Arc;

use super::EXE;

/// Why the title can't be opened. Kept with the title it was for, so it is cloned.
#[derive(Debug, Clone)]
pub enum OpenError {
    NoExe,
    /// vicerpf can't read the executable's keys.
    Exe(Arc<anyhow::Error>),
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoExe => write!(f, "{EXE} not found in the title folder"),
            Self::Exe(e) => write!(f, "{EXE}: {e:#}"),
        }
    }
}

impl std::error::Error for OpenError {}

/// Why the title's archives don't give what was asked of them.
#[derive(Debug)]
pub enum Error {
    /// A title file is not in the title folder.
    NotFound(String),
    /// vicerpf-core can't open an archive or decode an entry.
    Archive(anyhow::Error),
    /// No entry or index holds the byte.
    Nothing { file: String, offset: u64 },
    /// The archives nest deeper than any real one.
    TooDeep { file: String, offset: u64 },
    /// Not exactly one entry has the key.
    Entries {
        file: String,
        count: usize,
        key: u64,
    },
    /// The byte is in an archive's index.
    Index { file: String, offset: u64 },
    /// The byte is inside a resource but starts none of its chunks (another title version).
    NotAChunk {
        file: String,
        offset: u64,
        resource: u64,
    },
    /// A resource's data is not the size its index gives.
    LooseSize { key: u64, len: usize, size: u64 },
    /// A nested archive is not rebuilt as a file of its own.
    Nested(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(file) => write!(f, "{file} not found in the title folder"),
            Self::Archive(e) => write!(f, "{e:#}"),
            Self::Nothing { file, offset } => write!(f, "{file} has nothing at 0x{offset:x}"),
            Self::TooDeep { file, offset } => {
                write!(f, "{file} at 0x{offset:x}: archives nested too deep")
            }
            Self::Entries { file, count, key } => {
                write!(f, "{file} has {count} entries {key:016x}")
            }
            Self::Index { file, offset } => write!(
                f,
                "{file} at 0x{offset:x} is an archive's index, not a resource"
            ),
            Self::NotAChunk {
                file,
                offset,
                resource,
            } => write!(
                f,
                "{file} at 0x{offset:x} is inside resource {resource:016x} but not at one of its chunks (another title version)"
            ),
            Self::LooseSize { key, len, size } => write!(
                f,
                "resource {key:016x} is {len} bytes, its index says {size}"
            ),
            Self::Nested(label) => write!(f, "{label} is a nested archive, not rebuilt whole"),
        }
    }
}

impl std::error::Error for Error {}
