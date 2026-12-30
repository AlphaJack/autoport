//! Reads and writes the little-endian words, pointers and pool references of the table's bytes.

use super::{
    ALIGN, Error, MAX_POOL, R, REF_OFFSET_SHIFT, SECTION_OFFSET, SECTION_SHIFT, U32, U64, VIRTUAL,
};

fn get<const N: usize>(b: &[u8], at: usize) -> R<[u8; N]> {
    b.get(at..at + N)
        .and_then(|s| s.try_into().ok())
        .ok_or(Error::PastEnd { at })
}

pub(super) fn u16_at(b: &[u8], at: usize) -> R<u16> {
    get(b, at).map(u16::from_le_bytes)
}

pub(super) fn u32_at(b: &[u8], at: usize) -> R<u32> {
    get(b, at).map(u32::from_le_bytes)
}

pub(super) fn u64_at(b: &[u8], at: usize) -> R<u64> {
    get(b, at).map(u64::from_le_bytes)
}

pub(super) fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + U32].copy_from_slice(&v.to_le_bytes());
}

pub(super) fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + U64].copy_from_slice(&v.to_le_bytes());
}

pub(super) fn align16(x: usize) -> usize {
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
