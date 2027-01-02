//! Reads and writes the little-endian words, pointers and pool references of the table's bytes.

use super::{ALIGN, Error, MAX_POOL, R, REF_OFFSET_SHIFT, SECTION_OFFSET, SECTION_SHIFT, VIRTUAL};

pub(super) use autoport_ir::le::{put32, put64, u16_at, u32_at, u64_at};

pub(super) const fn align16(x: usize) -> usize {
    x.div_ceil(ALIGN) * ALIGN
}

pub(super) fn usize_of(v: u64) -> R<usize> {
    usize::try_from(v).map_err(|_| Error::TooLarge(v))
}

/// The `u32` at `at` as a size or a count.
pub(super) fn usize_at(b: &[u8], at: usize) -> R<usize> {
    let v = u32_at(b, at)?;
    usize_of(u64::from(v))
}

/// The virtual-section pointer at `at` as an offset (see [`section`]).
pub(super) fn section_at(b: &[u8], at: usize) -> R<usize> {
    let ptr = u64_at(b, at)?;
    section(ptr)
}

/// A pointer of the resource's virtual section: `0x5` in bits 28-31, the offset below.
pub(super) fn section(ptr: u64) -> R<usize> {
    if ptr >> SECTION_SHIFT != VIRTUAL {
        return Err(Error::NotVirtual(ptr));
    }
    usize_of(ptr & SECTION_OFFSET)
}

pub(super) fn pointer(at: usize) -> R<u64> {
    let at = u64::try_from(at).map_err(|_| Error::OffsetTooLarge)?;
    if at > SECTION_OFFSET {
        return Err(Error::PastPointer(at));
    }
    Ok((VIRTUAL << SECTION_SHIFT) | at)
}

/// Bytes in a pool: its number (1-based) and their offset in it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pooled {
    pub(super) pool: usize,
    pub(super) offset: usize,
}

/// A reference into a pool: `offset << 20 | pool number`, bits 12-19 clear.
pub(super) fn reference(at: Pooled) -> R<u64> {
    let Pooled { pool, offset } = at;
    if pool == 0 || pool > MAX_POOL {
        return Err(Error::PoolNumber(pool));
    }
    let offset = u64::try_from(offset).map_err(|_| Error::OffsetTooLarge)?;
    Ok((offset << REF_OFFSET_SHIFT) | pool as u64)
}
