//! s21build's errors and its readers and writers of little-endian words, shared by the builder's
//! parts.

use std::fmt;
use std::ops::Range;

/// Why an s21 file does not apply, or a table does not combine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The bytes end before `at`.
    Short { at: usize },
    /// An offset or size does not fit in memory or in its field.
    Size,
    /// An `S21DIFF1` file is not one, or is for another stock entry (another title version).
    Diff(&'static str),
    /// The vehicle register (`lights_and_vehicleinfo`) or a register fragment (`S21REG01`) is not
    /// as the builder expects.
    Register(&'static str),
    /// A block of the register has a type its schema does not have.
    UnknownType(u32),
    /// A list (`PSIN`, XML, `RBF0`) or a list fragment (`S21PSIN1`) is not as the builder expects.
    List(&'static str),
    /// A car's name does not fit in the car list (1 to 15 bytes).
    CarName(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Short { at } => write!(f, "cut short at {at:#x}"),
            Self::Size => f.write_str("a size out of range"),
            Self::Diff(why) | Self::Register(why) | Self::List(why) => f.write_str(why),
            Self::UnknownType(t) => write!(f, "type {t:08x} unknown to this register"),
            Self::CarName(name) => write!(f, "car name {name:?}: 1 to 15 characters"),
        }
    }
}

impl std::error::Error for Error {}

pub type R<T> = Result<T, Error>;

pub(super) const U32: usize = size_of::<u32>();
pub(super) const U64: usize = size_of::<u64>();
/// Blocks and items start at multiples of this.
pub(super) const ALIGN: usize = 16;

pub(super) fn bytes_at<const N: usize>(d: &[u8], at: usize) -> R<[u8; N]> {
    let end = at.checked_add(N).ok_or(Error::Size)?;
    d.get(at..end)
        .and_then(|s| <[u8; N]>::try_from(s).ok())
        .ok_or(Error::Short { at })
}

pub(super) fn rd16(d: &[u8], at: usize) -> R<u16> {
    Ok(u16::from_le_bytes(bytes_at(d, at)?))
}

pub(super) fn rd32(d: &[u8], at: usize) -> R<u32> {
    Ok(u32::from_le_bytes(bytes_at(d, at)?))
}

pub(super) fn rd64(d: &[u8], at: usize) -> R<u64> {
    Ok(u64::from_le_bytes(bytes_at(d, at)?))
}

/// The `u32` at `at` as a size or offset.
pub(super) fn rdn(d: &[u8], at: usize) -> R<usize> {
    let v = rd32(d, at)?;
    us(v)
}

pub(super) fn put(d: &mut [u8], at: usize, v: &[u8]) -> R<()> {
    let end = at.checked_add(v.len()).ok_or(Error::Size)?;
    d.get_mut(at..end)
        .ok_or(Error::Short { at })?
        .copy_from_slice(v);
    Ok(())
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

pub(super) fn list_check(ok: bool, why: &'static str) -> R<()> {
    if ok { Ok(()) } else { Err(Error::List(why)) }
}
