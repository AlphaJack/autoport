//! Why the catalogue can't be read from the game, understood, or extended.

use std::fmt;

use crate::game::{self, OpenError};
use crate::le;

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
#[derive(Debug)]
pub enum Error {
    Open(OpenError),
    Archives(game::Error),
    NotZmt,
    /// The game's table is not one the writer understands.
    InTable(Box<Self>),
    /// A read past the end of the table.
    PastEnd {
        at: usize,
    },
    /// A value does not fit in memory.
    TooLarge(u64),
    /// A pointer outside the virtual section.
    NotVirtual(u64),
    OffsetTooLarge,
    /// An offset a pointer can't hold.
    PastPointer(u64),
    /// A pool number a reference can't hold.
    PoolNumber(usize),
    NotPso,
    PoolPastEnd(usize),
    RootVector,
    TypeTwice(u32),
    NoType(u32),
    /// A row type of another size (another game version).
    RowSize {
        what: &'static str,
        size: usize,
        want: usize,
    },
    /// A field of another type (another game version).
    Field {
        what: &'static str,
        offset: usize,
    },
    /// A reference to no pool.
    NotAPool(u64),
    /// A reference past its pool.
    PastPool(u64),
    NotString,
    NoNul,
    NotWholeRows {
        what: &'static str,
        pool: usize,
    },
    /// A pool that does not follow the one before it.
    NotContiguous(usize),
    PoolsEnd,
    /// Not exactly one pool of that kind where pools can grow.
    NoGrowPool(&'static str),
    /// No row of what was looked for.
    NoneOf(String),
    /// More than one row of what was looked for.
    Many {
        count: usize,
        what: String,
    },
    NotKeyList,
    /// A vehicle's rows are not one family.
    NotFamily(String),
    /// A pool would pass the 1 MiB limit.
    PoolLimit(usize),
    /// A new row's reference `.0` is to none of the new bytes (a register fragment's).
    NotAdded(u64),
    DonorKeyTwice {
        name: String,
        key: u32,
    },
    NoFreeKey {
        name: String,
        key: u32,
    },
    NoDependencies(String),
    /// The donor's dependency lists are not one allocation.
    NotOneAllocation(String),
    /// A dependency key is not in the donor's lists exactly once.
    Dependency {
        donor: String,
        key: u32,
    },
    /// The donor's model has another handling id.
    HandlingId(String),
    InvalidName(String),
    /// The add-on's hash is already in the table.
    HashTaken(String),
    /// The donor's rows don't read.
    Donor {
        donor: String,
        error: Box<Self>,
    },
    AppearanceHandling(String),
    PresetHandling(String),
    /// A key another add-on has.
    KeyShared(String),
    AddedTwice(String),
    TooManyRows,
    NoFit,
    PoolTooLarge,
    /// Not exactly one field of that name in the row type (or one too short).
    NamedField {
        what: &'static str,
        field: String,
        count: usize,
    },
    /// A field of another type than the value set in it.
    FieldKind {
        what: &'static str,
        field: String,
    },
    /// Not exactly one enum of that hash.
    NoEnum(u32),
    /// Not exactly one entry of that name in the enum.
    NoEntry {
        tag: u32,
        entry: String,
    },
    Readback(Readback),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e) => write!(f, "{e}"),
            Self::Archives(e) => write!(f, "{e}"),
            Self::NotZmt => write!(f, "{NAME} in {ARCHIVE} is not a .zmt"),
            Self::InTable(e) => write!(f, "{NAME}: {e}"),
            Self::PastEnd { at } => write!(f, "read past the table at 0x{at:x}"),
            Self::TooLarge(v) => write!(f, "0x{v:x} does not fit"),
            Self::NotVirtual(ptr) => write!(f, "pointer 0x{ptr:x} is not in the virtual section"),
            Self::OffsetTooLarge => f.write_str("offset too large"),
            Self::PastPointer(at) => write!(f, "0x{at:x} is past what a pointer holds"),
            Self::PoolNumber(pool) => write!(f, "pool number {pool}"),
            Self::NotPso => f.write_str("not a PSO resource (no 0DRP at +0x10)"),
            Self::PoolPastEnd(pool) => write!(f, "pool {pool} runs past the table"),
            Self::RootVector => f.write_str("the root vector is not its whole pool"),
            Self::TypeTwice(tag) => write!(f, "type {tag:08x} is in the schema twice"),
            Self::NoType(tag) => write!(f, "type {tag:08x} is not in the schema"),
            Self::RowSize { what, size, want } => write!(
                f,
                "{what} rows are {size} bytes, not {want} (another game version)"
            ),
            Self::Field { what, offset } => write!(
                f,
                "{what} field at +{offset} is not what the writer expects (another game version)"
            ),
            Self::NotAPool(r) => write!(f, "reference 0x{r:x} is not a pool's"),
            Self::PastPool(r) => write!(f, "reference 0x{r:x} runs past its pool"),
            Self::NotString => f.write_str("a name that is not in a string pool"),
            Self::NoNul => f.write_str("a name without its NUL"),
            Self::NotWholeRows { what, pool } => write!(f, "{what} pool {pool} is not whole rows"),
            Self::NotContiguous(pool) => {
                write!(f, "pool {pool} does not follow the one before it")
            }
            Self::PoolsEnd => f.write_str("the pools do not end at the directory"),
            Self::NoGrowPool(what) => write!(f, "no single {what} pool where pools can grow"),
            Self::NoneOf(what) => write!(f, "no {what}"),
            Self::Many { count, what } => write!(f, "{count} {what}s"),
            Self::NotKeyList => f.write_str("a dependency array that is not a key list"),
            Self::NotFamily(name) => write!(f, "{name}: its rows are not one family"),
            Self::PoolLimit(pool) => write!(f, "pool {pool} would pass 1 MiB"),
            Self::NotAdded(r) => write!(f, "reference {r:#x}: to none of the new rows"),
            Self::DonorKeyTwice { name, key } => write!(f, "{name}: donor key {key:08x} twice"),
            Self::NoFreeKey { name, key } => write!(f, "{name}: no free key for {key:08x}"),
            Self::NoDependencies(donor) => write!(f, "donor {donor}: no dependencies"),
            Self::NotOneAllocation(donor) => write!(
                f,
                "donor {donor}: its dependency lists are not one allocation"
            ),
            Self::Dependency { donor, key } => write!(
                f,
                "donor {donor}: dependency {key:08x} is not there exactly once"
            ),
            Self::HandlingId(donor) => write!(f, "donor {donor}: another handling id"),
            Self::InvalidName(name) => write!(f, "{name}: not a valid vehicle name"),
            Self::HashTaken(name) => write!(f, "{name}: its hash is already in the table"),
            Self::Donor { donor, error } => write!(f, "donor {donor}: {error}"),
            Self::AppearanceHandling(donor) => {
                write!(f, "donor {donor}: an appearance with another handling id")
            }
            Self::PresetHandling(donor) => {
                write!(f, "donor {donor}: a preset with another handling id")
            }
            Self::KeyShared(name) => write!(f, "{name}: a key another add-on has"),
            Self::AddedTwice(name) => write!(f, "{name}: added twice"),
            Self::TooManyRows => f.write_str("too many rows"),
            Self::NoFit => f.write_str("the new rows do not fit in the table"),
            Self::PoolTooLarge => f.write_str("pool too large"),
            Self::NamedField { what, field, count } => {
                write!(f, "{count} {what} fields named {field}")
            }
            Self::FieldKind { what, field } => {
                write!(f, "{what} field {field} is not of the value's type")
            }
            Self::NoEnum(tag) => write!(f, "enum {tag:08x} is not in the table once"),
            Self::NoEntry { tag, entry } => {
                write!(f, "enum {tag:08x} has no single entry {entry}")
            }
            Self::Readback(r) => write!(f, "readback: {r}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<le::Short> for Error {
    fn from(e: le::Short) -> Self {
        Self::PastEnd { at: e.at }
    }
}

impl From<OpenError> for Error {
    fn from(e: OpenError) -> Self {
        Self::Open(e)
    }
}

impl From<game::Error> for Error {
    fn from(e: game::Error) -> Self {
        Self::Archives(e)
    }
}

impl From<Readback> for Error {
    fn from(r: Readback) -> Self {
        Self::Readback(r)
    }
}
