//! Sizes and little-endian words, as the made-up files hold them.
//!
//! A made-up file is small: a size that does not fit its word is written as the word's largest value, which the
//! reader under test then refuses.

/// `n` as a `u32` word.
#[must_use]
pub fn len32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// `n` as a `u16` word.
#[must_use]
pub fn len16(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// `n` as an `i32` word.
#[must_use]
pub fn len_i32(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// `n` as a `u64` word.
#[must_use]
pub fn len64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// `v` written over `b` from `at`.
pub fn put(b: &mut [u8], at: usize, v: &[u8]) {
    b[at..at + v.len()].copy_from_slice(v);
}

/// `v` written over `b` from `at`, little-endian.
pub fn put32(b: &mut [u8], at: usize, v: u32) {
    put(b, at, &v.to_le_bytes());
}

/// `v` written over `b` from `at`, little-endian.
pub fn put64(b: &mut [u8], at: usize, v: u64) {
    put(b, at, &v.to_le_bytes());
}
