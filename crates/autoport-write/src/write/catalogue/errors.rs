//! Why the catalogue can't be read from the game, understood, or extended.

use std::fmt;

use autoport_ir::game::{self, OpenError};
use autoport_ir::le;

use super::{ARCHIVE, NAME};

/// What a read back of the extended table found wrong.
#[derive(Debug)]
pub enum Readback {
    PoolCount,
    /// Pool `.0` (from 1) is shorter than before.
    Shrank(usize),
    /// Pool `.0` (from 1) has other old bytes.
    Changed(usize),
    RootVector,
    /// A vehicle's rows don't read.
    Vehicle(Box<Error>),
    /// The add-on or its donor has other rows than expected.
    Rows(String),
    /// The add-on does not depend on its `vehicleinfostr`.
    NoInfoStr(String),
}

impl fmt::Display for Readback {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PoolCount => f.write_str("pool count changed"),
            Self::Shrank(pool) => write!(f, "pool {pool} shrank"),
            Self::Changed(pool) => write!(f, "pool {pool} changed"),
            Self::RootVector => f.write_str("root vector"),
            Self::Vehicle(e) => write!(f, "{e}"),
            Self::Rows(name) => write!(f, "{name} or its donor"),
            Self::NoInfoStr(name) => write!(f, "{name} has not its vehicleinfostr"),
        }
    }
}

/// Why the catalogue can't be read, understood or extended. Pools are numbered from 1.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Open(#[from] OpenError),
    #[error("{0}")]
    Archives(#[from] game::Error),
    #[error("{NAME} in {ARCHIVE} is not a .zmt", NAME = NAME, ARCHIVE = ARCHIVE)]
    NotZmt,
    /// The game's table is not one the writer understands.
    #[error("{NAME}: {0}", NAME = NAME)]
    InTable(#[source] Box<Self>),
    /// A read past the end of the table.
    #[error("read past the table at 0x{at:x}")]
    PastEnd { at: usize },
    /// A value does not fit in memory.
    #[error("0x{0:x} does not fit")]
    TooLarge(u64),
    /// A pointer outside the virtual section.
    #[error("pointer 0x{0:x} is not in the virtual section")]
    NotVirtual(u64),
    #[error("offset too large")]
    OffsetTooLarge,
    /// An offset a pointer can't hold.
    #[error("0x{0:x} is past what a pointer holds")]
    PastPointer(u64),
    /// A pool number a reference can't hold.
    #[error("pool number {0}")]
    PoolNumber(usize),
    #[error("not a PSO resource (no 0DRP at +0x10)")]
    NotPso,
    #[error("pool {0} runs past the table")]
    PoolPastEnd(usize),
    #[error("the root vector is not its whole pool")]
    RootVector,
    #[error("type {0:08x} is in the schema twice")]
    TypeTwice(u32),
    #[error("type {0:08x} is not in the schema")]
    NoType(u32),
    /// A row type of another size (another game version).
    #[error("{what} rows are {size} bytes, not {want} (another game version)")]
    RowSize {
        what: &'static str,
        size: usize,
        want: usize,
    },
    /// A field of another type (another game version).
    #[error("{what} field at +{offset} is not what the writer expects (another game version)")]
    Field { what: &'static str, offset: usize },
    /// A reference to no pool.
    #[error("reference 0x{0:x} is not a pool's")]
    NotAPool(u64),
    /// A reference past its pool.
    #[error("reference 0x{0:x} runs past its pool")]
    PastPool(u64),
    #[error("a name that is not in a string pool")]
    NotString,
    #[error("a name without its NUL")]
    NoNul,
    #[error("{what} pool {pool} is not whole rows")]
    NotWholeRows { what: &'static str, pool: usize },
    /// A pool that does not follow the one before it.
    #[error("pool {0} does not follow the one before it")]
    NotContiguous(usize),
    #[error("the pools do not end at the directory")]
    PoolsEnd,
    /// Not exactly one pool of that kind where pools can grow.
    #[error("no single {0} pool where pools can grow")]
    NoGrowPool(&'static str),
    /// No row of what was looked for.
    #[error("no {0}")]
    NoneOf(String),
    /// More than one row of what was looked for.
    #[error("{count} {what}s")]
    Many { count: usize, what: String },
    #[error("a dependency array that is not a key list")]
    NotKeyList,
    /// A vehicle's rows are not one family.
    #[error("{0}: its rows are not one family")]
    NotFamily(String),
    /// A pool would pass the 1 MiB limit.
    #[error("pool {0} would pass 1 MiB")]
    PoolLimit(usize),
    /// A new row's reference `.0` is to none of the new bytes (a register fragment's).
    #[error("reference {0:#x}: to none of the new rows")]
    NotAdded(u64),
    #[error("{name}: donor key {key:08x} twice")]
    DonorKeyTwice { name: String, key: u32 },
    #[error("{name}: no free key for {key:08x}")]
    NoFreeKey { name: String, key: u32 },
    #[error("donor {0}: no dependencies")]
    NoDependencies(String),
    /// The donor's dependency lists are not one allocation.
    #[error("donor {0}: its dependency lists are not one allocation")]
    NotOneAllocation(String),
    /// A dependency key is not in the donor's lists exactly once.
    #[error("donor {donor}: dependency {key:08x} is not there exactly once")]
    Dependency { donor: String, key: u32 },
    /// The donor's model has another handling id.
    #[error("donor {0}: another handling id")]
    HandlingId(String),
    #[error("{0}: not a valid vehicle name")]
    InvalidName(String),
    /// The add-on's hash is already in the table.
    #[error("{0}: its hash is already in the table")]
    HashTaken(String),
    /// The donor's rows don't read.
    #[error("donor {donor}: {error}")]
    Donor {
        donor: String,
        #[source]
        error: Box<Self>,
    },
    #[error("donor {0}: an appearance with another handling id")]
    AppearanceHandling(String),
    #[error("donor {0}: a preset with another handling id")]
    PresetHandling(String),
    /// A key another add-on has.
    #[error("{0}: a key another add-on has")]
    KeyShared(String),
    #[error("{0}: added twice")]
    AddedTwice(String),
    #[error("too many rows")]
    TooManyRows,
    #[error("the new rows do not fit in the table")]
    NoFit,
    #[error("pool too large")]
    PoolTooLarge,
    /// Not exactly one field of that name in the row type (or one too short).
    #[error("{count} {what} fields named {field}")]
    NamedField {
        what: &'static str,
        field: String,
        count: usize,
    },
    /// A field of another type than the value set in it.
    #[error("{what} field {field} is not of the value's type")]
    FieldKind { what: &'static str, field: String },
    /// Not exactly one enum of that hash.
    #[error("enum {0:08x} is not in the table once")]
    NoEnum(u32),
    /// Not exactly one entry of that name in the enum.
    #[error("enum {tag:08x} has no single entry {entry}")]
    NoEntry { tag: u32, entry: String },
    #[error("readback: {0}")]
    Readback(Readback),
    /// A Vehicle Forge own body that the donor's rows do not make (`write/catalogue/body.rs`).
    #[error("own body: {0}")]
    OwnBody(&'static str),
}

impl From<le::Short> for Error {
    fn from(e: le::Short) -> Self {
        Self::PastEnd { at: e.at }
    }
}

impl From<Readback> for Error {
    fn from(r: Readback) -> Self {
        Self::Readback(r)
    }
}
