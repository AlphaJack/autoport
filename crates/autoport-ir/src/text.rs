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

/// The last part of `rel`, a path with `/` or `\\` between its parts.
#[must_use]
pub fn last_part(rel: &str) -> &str {
    rel.rsplit(['/', '\\']).next().unwrap_or(rel)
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
#[doc(hidden)]
#[must_use]
pub fn hex32(s: &str) -> Option<[u8; SHA_LEN]> {
    let mut out = [0u8; SHA_LEN];
    hex::decode_to_slice(s.trim(), &mut out).ok()?;
    Some(out)
}

/// `b` in lowercase hex, two digits a byte.
#[must_use]
pub fn hex_text(b: &[u8]) -> String {
    hex::encode(b)
}

/// A hex number as C's `strtoull` and `strtoul` read it: after white space, a sign, then an
/// optional `0x` where a digit follows it, then the digits.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CHex<'a> {
    /// A `-` stood before it: C negates the number.
    pub negative: bool,
    /// The digits' value; `None` when it passes 64 bits.
    pub magnitude: Option<u64>,
    /// What follows the digits.
    pub rest: &'a str,
}

/// The two ways a C hex number may start.
const HEX_PREFIX: [&str; 2] = ["0x", "0X"];

/// The leading hex number of `s`, as C reads it ([`CHex`]); `None` when no digit is there.
#[doc(hidden)]
#[must_use]
pub fn c_hex(s: &str) -> Option<CHex<'_>> {
    let s = s.trim_start();
    let negative = s.starts_with('-');
    let mut s = s.strip_prefix(['-', '+']).unwrap_or(s);
    if let Some(rest) = HEX_PREFIX.iter().find_map(|p| s.strip_prefix(p))
        && rest.starts_with(|c: char| c.is_ascii_hexdigit())
    {
        s = rest;
    }
    let end = s.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(s.len());
    let (digits, rest) = s.split_at(end);
    (!digits.is_empty()).then(|| CHex {
        negative,
        magnitude: u64::from_str_radix(digits, HEX).ok(),
        rest,
    })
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
#[doc(hidden)]
#[must_use]
pub fn hex64(s: &str) -> Option<u64> {
    u64::from_str_radix(s, HEX).ok()
}

/// The 32-bit hash written in hex in `s`.
#[doc(hidden)]
#[must_use]
pub fn hex_u32(s: &str) -> Option<u32> {
    u32::from_str_radix(s, HEX).ok()
}

/// The bytes written in hex in `s`, two digits each.
#[doc(hidden)]
#[must_use]
pub fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    hex::decode(s).ok()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hex_numbers_as_c_does() {
        let h = c_hex("  -0x1fz").unwrap();
        assert_eq!((h.negative, h.magnitude, h.rest), (true, Some(0x1f), "z"));
        assert_eq!(c_hex("0xg").unwrap().magnitude, Some(0));
        assert_eq!(c_hex("+A").unwrap().magnitude, Some(0xa));
        assert_eq!(c_hex("1ffffffffffffffff").unwrap().magnitude, None);
        assert_eq!(c_hex(" x"), None);
    }

    #[test]
    fn reads_and_writes_hex_bytes() {
        assert_eq!(hex_bytes("00ff7A"), Some(vec![0, 0xff, 0x7a]));
        assert_eq!(hex_bytes("abc"), None);
        assert_eq!(hex_text(&[0, 0xab]), "00ab");
        assert_eq!(
            hex32(&format!(" {} ", "0f".repeat(SHA_LEN))),
            Some([0x0f; SHA_LEN])
        );
        assert_eq!(hex32("0f"), None);
    }
}
