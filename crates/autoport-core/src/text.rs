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
