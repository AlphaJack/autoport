//! s21build's errors and its readers and writers of little-endian words, shared by the builder's
//! parts.

use std::ops::Range;

/// Why an s21 file does not apply, or a table does not combine.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The bytes end before `at`.
    #[error("cut short at {at:#x}")]
    Short { at: usize },
    /// An offset or size does not fit in memory or in its field.
    #[error("a size out of range")]
    Size,
    /// An `S21DIFF1` file is not one, or is for another stock entry (another game version).
    #[error("{0}")]
    Diff(&'static str),
    /// The vehicle register (`lights_and_vehicleinfo`) or a register fragment (`S21REG01`) is not
    /// as the builder expects.
    #[error("{0}")]
    Register(&'static str),
    /// A block of the register has a type its schema does not have.
    #[error("type {0:08x} unknown to this register")]
    UnknownType(u32),
    /// A list (`PSIN`, XML, `RBF0`) or a list fragment (`S21PSIN1`) is not as the builder expects.
    #[error("{0}")]
    List(&'static str),
    /// A car's name does not fit in the car list (1 to 15 bytes).
    #[error("car name {0:?}: 1 to 15 characters")]
    CarName(String),
}

impl From<le::Short> for Error {
    fn from(e: le::Short) -> Self {
        Self::Short { at: e.at }
    }
}

pub type R<T> = Result<T, Error>;

pub(super) const U32: usize = size_of::<u32>();
pub(super) const U64: usize = size_of::<u64>();
/// Blocks and items start at multiples of this.
pub(super) const ALIGN: usize = 16;

use autoport_ir::le;
pub(super) use autoport_ir::le::{bytes_at, put, put16, put32, put64, u16_at, u32_at, u64_at};

/// The `u32` at `at` as a size or offset.
pub(super) fn rdn(d: &[u8], at: usize) -> R<usize> {
    let v = u32_at(d, at)?;
    us(v)
}

pub(super) fn span(d: &[u8], range: Range<usize>) -> R<&[u8]> {
    let to = range.end;
    d.get(range).ok_or(Error::Short { at: to })
}

pub(super) fn us(v: impl TryInto<usize>) -> R<usize> {
    v.try_into().map_err(|_| Error::Size)
}

pub(super) fn u32_of(v: usize) -> R<u32> {
    u32::try_from(v).map_err(|_| Error::Size)
}

pub(super) fn pad(v: &mut Vec<u8>, align: usize) {
    v.resize(v.len().next_multiple_of(align), 0);
}

pub(super) const fn list_check(ok: bool, why: &'static str) -> R<()> {
    if ok { Ok(()) } else { Err(Error::List(why)) }
}
