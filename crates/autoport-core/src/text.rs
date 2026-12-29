//! Small text helpers that reading, the report and writing share.

/// The shift that turns a byte count into whole mebibytes.
pub const MIB_SHIFT: u32 = 20;

pub fn filled_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter(|l| !l.trim().is_empty())
}
