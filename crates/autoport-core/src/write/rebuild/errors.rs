//! Why an entry can't be rewritten, and why a component can't be rebuilt from the title.

use std::num::TryFromIntError;
use std::{fmt, io};

use crate::error::FileError;
use crate::read::formats::{ctex, patches_txt};
use crate::read::title::{Error, OpenError};
use crate::write::{apply, rechunk};

/// Why [`crate::read::title::Title::rewrite_entry`] gives no patches.
#[derive(Debug)]
pub enum RewriteError {
    Title(Error),
    /// New data of another size than the entry's.
    EntrySize {
        name: String,
        new: usize,
        old: u64,
    },
    /// A changed chunk does not recompress into its room.
    Rechunk {
        name: String,
        chunk: usize,
        error: rechunk::Error,
    },
    /// A changed chunk uses a codec that is not rewritten.
    Codec {
        name: String,
        chunk: usize,
        codec: u8,
    },
    /// The entry's chunks don't cover all of it.
    Coverage {
        name: String,
    },
    /// The rewritten chunks decode to other bytes.
    ReadBack {
        name: String,
    },
}

impl fmt::Display for RewriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Title(e) => e.fmt(f),
            Self::EntrySize { name, new, old } => write!(
                f,
                "{name}: {new} bytes, the title's are {old} (the archive's chunk table would change)"
            ),
            Self::Rechunk { name, chunk, error } => write!(f, "{name} chunk {chunk}: {error}"),
            Self::Codec { name, chunk, codec } => {
                write!(f, "{name} chunk {chunk}: codec {codec} is not rewritten")
            }
            Self::Coverage { name } => write!(f, "{name}: its chunks do not cover the entry"),
            Self::ReadBack { name } => {
                write!(f, "{name}: the rewritten chunks read back otherwise")
            }
        }
    }
}

impl std::error::Error for RewriteError {}

impl From<Error> for RewriteError {
    fn from(e: Error) -> Self {
        Self::Title(e)
    }
}

/// Why a component's resources or textures can't be rebuilt as files.
#[derive(Debug)]
pub enum RebuildError {
    Open(OpenError),
    Title(Error),
    /// A file of the rebuild can't be read or written.
    File(FileError),
    Apply(apply::Error),
    Ctex(ctex::Error),
    /// An entry's loose file (`name`, with its extension) can't be made.
    Loose {
        name: String,
        error: Error,
    },
    /// A resource's pieces don't go back into it.
    Pieces {
        name: String,
        error: patches_txt::Error,
    },
    /// A patched entry does not decode.
    Patched {
        name: String,
        error: Error,
    },
    /// The pack's chunk is not the title's size (another title version).
    ChunkSize {
        file: String,
        offset: u64,
        pack: u64,
        title: u32,
    },
    /// The title's files already hold the pack.
    Installed,
    /// A title file is not the one an `OpenSix` Lite pack was made for.
    NotStock(String),
    /// No archive of the title has a redirect's archive id.
    NoArchive(u64),
    /// A range runs past its resource.
    SpansPast {
        file: String,
        offset: u64,
        resource: u64,
    },
    /// A range changes an archive's index.
    ChangesIndex {
        file: String,
        offset: u64,
        archive: String,
    },
    /// The title has no such texture pool.
    NoPool(String),
    /// A changed chunk of a pool is in no texture.
    ChunkOwner {
        file: String,
        chunk: usize,
    },
    /// The pool has no texture of that key.
    NoTexture {
        file: String,
        key: u64,
    },
    /// A range is not whole chunks of the pool (another title version?).
    NotWholeChunks {
        file: String,
        at: u64,
    },
    /// A size does not fit its field.
    Size(TryFromIntError),
    /// A texture has no address in its pool.
    NotPlaced {
        file: String,
        key: u64,
    },
    /// A pool chunk has no end.
    ChunkEnd,
    /// A texture's chunk does not inflate.
    Inflate {
        file: String,
        chunk: usize,
        key: u64,
        source: io::Error,
    },
    /// A texture's chunk inflates to another size.
    InflateSize {
        file: String,
        chunk: usize,
        key: u64,
    },
    Read(io::Error),
    /// A pool ends before the chunk.
    CutShort {
        offset: u64,
    },
    /// Some entries can't be written as files: why, for each.
    Partial(Vec<String>),
    /// Nothing could be rebuilt: why, for each.
    Nothing(Vec<String>),
}

impl fmt::Display for RebuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e) => write!(f, "{e}"),
            Self::Title(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::Apply(e) => write!(f, "{e}"),
            Self::Ctex(e) => write!(f, "{e}"),
            Self::Loose { name, error } | Self::Patched { name, error } => {
                write!(f, "{name}: {error}")
            }
            Self::Pieces { name, error } => write!(f, "{name}: {error}"),
            Self::ChunkSize {
                file,
                offset,
                pack,
                title,
            } => write!(
                f,
                "{file} at 0x{offset:x}: the pack's chunk is {pack} bytes, the title's {title} (another title version)"
            ),
            Self::NotStock(file) => write!(
                f,
                "{file} is not the one the pack was made for (another title version, or another tool changed it)"
            ),
            Self::NoArchive(id) => write!(f, "no archive of the title has id {id:016x}"),
            Self::Installed => {
                f.write_str("the title's files already hold it (installed by its own installer)")
            }
            Self::SpansPast {
                file,
                offset,
                resource,
            } => write!(
                f,
                "{file} at 0x{offset:x}: spans past resource {resource:016x}"
            ),
            Self::ChangesIndex {
                file,
                offset,
                archive,
            } => write!(f, "{file} at 0x{offset:x}: changes the index of {archive}"),
            Self::NoPool(file) => write!(f, "the title has no {file}"),
            Self::ChunkOwner { file, chunk } => {
                write!(f, "{file}: chunk {chunk} belongs to no texture")
            }
            Self::NoTexture { file, key } => write!(f, "{file}: no texture {key:016x}"),
            Self::NotWholeChunks { file, at } => write!(
                f,
                "{file} at 0x{at:x}: not whole chunks of the pool (another title version?)"
            ),
            Self::Size(e) => write!(f, "{e}"),
            Self::NotPlaced { file, key } => write!(f, "{file}: texture {key:016x} not placed"),
            Self::ChunkEnd => f.write_str("pool chunk without an end"),
            Self::Inflate {
                file,
                chunk,
                key,
                source,
            } => write!(f, "{file}: chunk {chunk} of texture {key:016x}: {source}"),
            Self::InflateSize { file, chunk, key } => write!(
                f,
                "{file}: chunk {chunk} of texture {key:016x} decodes to another size"
            ),
            Self::Read(e) => write!(f, "{e}"),
            Self::CutShort { offset } => write!(f, "cut short at 0x{offset:x}"),
            Self::Partial(skipped) => {
                write!(f, "can't write all of it as files: {}", skipped.join("; "))
            }
            Self::Nothing(skipped) => write!(f, "nothing to rebuild: {}", skipped.join("; ")),
        }
    }
}

impl std::error::Error for RebuildError {}

impl From<OpenError> for RebuildError {
    fn from(e: OpenError) -> Self {
        Self::Open(e)
    }
}

impl From<Error> for RebuildError {
    fn from(e: Error) -> Self {
        Self::Title(e)
    }
}

impl From<FileError> for RebuildError {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

impl From<apply::Error> for RebuildError {
    fn from(e: apply::Error) -> Self {
        Self::Apply(e)
    }
}

impl From<ctex::Error> for RebuildError {
    fn from(e: ctex::Error) -> Self {
        Self::Ctex(e)
    }
}

impl From<TryFromIntError> for RebuildError {
    fn from(e: TryFromIntError) -> Self {
        Self::Size(e)
    }
}
