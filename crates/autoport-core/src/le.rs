//! The little-endian words of binary formats, read and written with bounds checks.
//!
//! Every reader and writer of a format's words goes through here: a word past the end is a
//! [`Short`], which each format's error takes `From`, and never a panic or a skipped write.

use std::fmt;

/// `need` bytes at `at` run past the end of the bytes read or written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Short {
    pub at: usize,
    pub need: usize,
}

impl fmt::Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes at {} run past the end", self.need, self.at)
    }
}

impl std::error::Error for Short {}

/// The `N` bytes of `b` at `at`.
///
/// # Errors
/// `b` ends before.
pub fn bytes_at<const N: usize>(b: &[u8], at: usize) -> Result<[u8; N], Short> {
    b.get(at..)
        .and_then(<[u8]>::first_chunk)
        .copied()
        .ok_or(Short { at, need: N })
}

/// The `u16` at `at` of `b`.
///
/// # Errors
/// `b` ends before.
pub fn u16_at(b: &[u8], at: usize) -> Result<u16, Short> {
    bytes_at(b, at).map(u16::from_le_bytes)
}

/// The `u32` at `at` of `b`.
///
/// # Errors
/// `b` ends before.
pub fn u32_at(b: &[u8], at: usize) -> Result<u32, Short> {
    bytes_at(b, at).map(u32::from_le_bytes)
}

/// The `u64` at `at` of `b`.
///
/// # Errors
/// `b` ends before.
pub fn u64_at(b: &[u8], at: usize) -> Result<u64, Short> {
    bytes_at(b, at).map(u64::from_le_bytes)
}

/// The `i32` at `at` of `b`.
///
/// # Errors
/// `b` ends before.
pub fn i32_at(b: &[u8], at: usize) -> Result<i32, Short> {
    bytes_at(b, at).map(i32::from_le_bytes)
}

/// The `f32` at `at` of `b`.
///
/// # Errors
/// `b` ends before.
pub fn f32_at(b: &[u8], at: usize) -> Result<f32, Short> {
    u32_at(b, at).map(f32::from_bits)
}

/// `n` as a little-endian `u32`, as the s21 files count (saturated).
#[must_use]
pub fn le32(n: usize) -> [u8; size_of::<u32>()] {
    u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes()
}

/// `v` written over the bytes of `b` at `at`.
///
/// # Errors
/// `b` ends before; nothing is written.
pub fn put(b: &mut [u8], at: usize, v: &[u8]) -> Result<(), Short> {
    let short = Short { at, need: v.len() };
    let end = at.checked_add(v.len()).ok_or(short)?;
    b.get_mut(at..end).ok_or(short)?.copy_from_slice(v);
    Ok(())
}

/// `v` written at `at` of `b`.
///
/// # Errors
/// `b` ends before; nothing is written.
pub fn put16(b: &mut [u8], at: usize, v: u16) -> Result<(), Short> {
    put(b, at, &v.to_le_bytes())
}

/// `v` written at `at` of `b`.
///
/// # Errors
/// `b` ends before; nothing is written.
pub fn put32(b: &mut [u8], at: usize, v: u32) -> Result<(), Short> {
    put(b, at, &v.to_le_bytes())
}

/// `v` written at `at` of `b`.
///
/// # Errors
/// `b` ends before; nothing is written.
pub fn put64(b: &mut [u8], at: usize, v: u64) -> Result<(), Short> {
    put(b, at, &v.to_le_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_words_in_bounds() {
        let b = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        assert_eq!(u16_at(&b, 1), Ok(0x0302));
        assert_eq!(u32_at(&b, 0), Ok(0x0403_0201));
        assert_eq!(u64_at(&b, 1), Ok(0x0908_0706_0504_0302));
        assert_eq!(u32_at(&b, 6), Err(Short { at: 6, need: 4 }));
        assert_eq!(
            u16_at(&b, usize::MAX),
            Err(Short {
                at: usize::MAX,
                need: 2
            })
        );
    }

    #[test]
    fn a_write_past_the_end_fails_and_writes_nothing() {
        let mut b = [0; 6];
        assert_eq!(put32(&mut b, 2, 0x0403_0201), Ok(()));
        assert_eq!(b, [0, 0, 1, 2, 3, 4]);
        assert_eq!(put32(&mut b, 3, u32::MAX), Err(Short { at: 3, need: 4 }));
        assert_eq!(
            put64(&mut b, usize::MAX, 0),
            Err(Short {
                at: usize::MAX,
                need: 8
            })
        );
        assert_eq!(b, [0, 0, 1, 2, 3, 4]);
    }
}
