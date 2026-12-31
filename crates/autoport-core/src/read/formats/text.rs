pub const HEX: u32 = 16;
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
