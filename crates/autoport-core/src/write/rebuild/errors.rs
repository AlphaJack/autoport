//! Why an entry can't be rewritten, and why a component can't be rebuilt from the game.

use std::num::TryFromIntError;
use std::{fmt, io};

use super::pieces::PiecesError;
use crate::error::FileError;
use crate::game::{Error, OpenError};
use crate::read::formats::ctex;
use crate::write::{apply, rechunk};

/// Why [`crate::game::Archives::rewrite_entry`] gives no patches.
#[derive(Debug)]
pub enum RewriteError {
    Archives(Error),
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
            Self::Archives(e) => e.fmt(f),
            Self::EntrySize { name, new, old } => write!(
                f,
                "{name}: {new} bytes, the game's are {old} (the archive's chunk table would change)"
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
        Self::Archives(e)
    }
}

/// Why a block of DFX2 edits can't change its bytes.
#[derive(Debug)]
pub enum ChangeError {
    /// The block's bytes do not inflate.
    Inflate,
    /// A block's change falls outside its bytes.
    Outside { at: u64 },
    /// A block does not unpack to the size its head gives.
    BlockSize { at: u64, have: usize, size: u32 },
    /// A whole-block replacement that is not one patch of the block's size.
    Whole { at: u64 },
}

impl fmt::Display for ChangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Inflate => f.write_str("DFX2 edits: the zlib stream does not decode to its size"),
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

impl std::error::Error for ChangeError {}

/// Why an entry can't be read with the DFX2 edits of its chunks.
#[derive(Debug)]
pub enum EditError {
    /// vicerpf-core can't read the entry's bytes.
    Archive(anyhow::Error),
    Dfx2(ChangeError),
    /// The entry is encrypted: the edits are for data in the clear.
    Encrypted,
    /// The chunk's codec is not the block's.
    Codec {
        at: u64,
        codec: u8,
    },
    /// The block there is not the chunk's size: the edits are for other data.
    Block {
        at: u64,
        stored: u32,
        size: u32,
    },
    /// The chunk decodes to another size than its own.
    ChunkSize {
        at: u64,
        have: usize,
        size: u32,
    },
    /// The chunk does not inflate.
    Inflate {
        at: u64,
    },
    /// The chunks decode to another size than the entry's.
    EntrySize {
        have: usize,
        size: u64,
    },
    Size(TryFromIntError),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Archive(e) => write!(f, "{e:#}"),
            Self::Dfx2(e) => write!(f, "{e}"),
            Self::Size(e) => write!(f, "{e}"),
            Self::Encrypted => {
                f.write_str("encrypted, and the edits change it (they are for data in the clear)")
            }
            Self::Codec { at, codec } => write!(
                f,
                "the chunk at 0x{at:x} is of codec {codec}, not the one its edits are for"
            ),
            Self::Block { at, stored, size } => write!(
                f,
                "the chunk at 0x{at:x} ({stored} bytes stored, {size} decoded) is not the size its edits give; they are for other data"
            ),
            Self::ChunkSize { at, have, size } => write!(
                f,
                "the chunk at 0x{at:x} decodes to {have} bytes, not {size}"
            ),
            Self::Inflate { at } => write!(f, "the chunk at 0x{at:x} does not inflate"),
            Self::EntrySize { have, size } => {
                write!(f, "its chunks decode to {have} bytes, not {size}")
            }
        }
    }
}

impl std::error::Error for EditError {}

impl From<ChangeError> for EditError {
    fn from(e: ChangeError) -> Self {
        Self::Dfx2(e)
    }
}

impl From<TryFromIntError> for EditError {
    fn from(e: TryFromIntError) -> Self {
        Self::Size(e)
    }
}

/// Why a component's resources or textures can't be rebuilt as files.
#[derive(Debug)]
pub enum RebuildError {
    Open(OpenError),
    Archives(Error),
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
        error: PiecesError,
    },
    /// A patched entry does not decode.
    Patched {
        name: String,
        error: Error,
    },
    /// An entry the DFX2 edits change can't be read with them.
    Edited {
        name: String,
        error: EditError,
    },
    /// The pack's chunk is not the game's size (another game version).
    ChunkSize {
        file: String,
        offset: u64,
        pack: u64,
        game: u32,
    },
    /// The game's files already hold the pack.
    Installed,
    /// A game file is not the one an `OpenSix` Lite pack was made for.
    NotStock(String),
    /// No archive of the game has a redirect's archive id.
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
    /// The game has no such texture pool.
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
    /// A range is not whole chunks of the pool (another game version?).
    NotWholeChunks {
        file: String,
        at: u64,
    },
    /// A range puts a record at another address in place of a texture's.
    RecordMoved {
        file: String,
        key: u64,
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
            Self::Archives(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::Apply(e) => write!(f, "{e}"),
            Self::Ctex(e) => write!(f, "{e}"),
            Self::Loose { name, error } | Self::Patched { name, error } => {
                write!(f, "{name}: {error}")
            }
            Self::Pieces { name, error } => write!(f, "{name}: {error}"),
            Self::Edited { name, error } => write!(f, "{name}: {error}"),
            Self::ChunkSize {
                file,
                offset,
                pack,
                game,
            } => write!(
                f,
                "{file} at 0x{offset:x}: the pack's chunk is {pack} bytes, the game's {game} (another game version)"
            ),
            Self::NotStock(file) => write!(
                f,
                "{file} is not the one the pack was made for (another game version, or another tool changed it)"
            ),
            Self::NoArchive(id) => write!(f, "no archive of the game has id {id:016x}"),
            Self::Installed => {
                f.write_str("the game's files already hold it (installed by its own installer)")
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
            Self::NoPool(file) => write!(f, "the game has no {file}"),
            Self::ChunkOwner { file, chunk } => {
                write!(f, "{file}: chunk {chunk} belongs to no texture")
            }
            Self::NoTexture { file, key } => write!(f, "{file}: no texture {key:016x}"),
            Self::NotWholeChunks { file, at } => write!(
                f,
                "{file} at 0x{at:x}: not whole chunks of the pool (another game version?)"
            ),
            Self::Size(e) => write!(f, "{e}"),
            Self::RecordMoved { file, key } => write!(
                f,
                "{file}: texture {key:016x}: a new record that moves its data, which only its chunks may change"
            ),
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
        Self::Archives(e)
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
