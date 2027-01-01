//! Small text helpers that reading, the report and writing share.

use std::fmt::Write;

/// The shift that turns a byte count into whole mebibytes.
pub const MIB_SHIFT: u32 = 20;
/// Names a short list shows before how many more there are.
pub const SHORT_LIST: usize = 6;

/// Whether `c` is a lowercase ASCII letter or a digit.
#[must_use]
pub const fn lower_alnum(c: char) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

/// Whether `part`, a component of a path, names no folder: empty, `.` or `..`.
#[must_use]
pub fn dot_or_empty(part: &str) -> bool {
    part.is_empty() || part == "." || part == ".."
}

pub fn filled_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.trim().is_empty())
}

/// At most [`SHORT_LIST`] names, then how many more: one line for many files of one kind.
#[must_use]
pub fn short_list(names: &[String]) -> String {
    let mut s = names
        .iter()
        .take(SHORT_LIST)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > SHORT_LIST {
        write!(s, " and {} more", names.len() - SHORT_LIST).ok();
    }
    s
}

/// Base of the hex numbers in the packs' and the game's texts.
pub const HEX: u32 = 16;
/// Bytes of a SHA-256.
pub const SHA_LEN: usize = 32;

/// The SHA-256 written in hex in `s`, white space around it ignored.
pub(crate) fn hex32(s: &str) -> Option<[u8; SHA_LEN]> {
    let s = s.trim();
    if s.len() != SHA_LEN * 2 {
        return None;
    }
    let mut out = [0u8; SHA_LEN];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, HEX).ok()?;
    }
    Some(out)
}

/// `v` as a count or an index: `usize::MAX` where it does not fit.
#[must_use]
pub fn usize_of(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

/// The length `n` as a count of bytes: `u64::MAX` where it does not fit.
#[must_use]
pub fn len_u64(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The 64-bit key written in hex in `s`.
pub(crate) fn hex64(s: &str) -> Option<u64> {
    u64::from_str_radix(s, HEX).ok()
}

/// The bytes written in hex in `s`, two digits each.
pub(crate) fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, HEX).ok())
        .collect()
}

/// Whether `c` may stand in a name the formats' text refers to: an ASCII letter, digit or `_`.
#[must_use]
pub const fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Whether `c` ends a name, as [`is_name_char`] says.
#[must_use]
pub const fn ends_name(c: char) -> bool {
    !is_name_char(c)
}

/// Whether `s` is a whole name, as [`is_name_char`] says.
#[must_use]
pub fn is_name(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_name_char)
}
