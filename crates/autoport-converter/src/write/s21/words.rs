pub(super) use autoport_core::ir::s21::le32;

/// The 32-bit name hash of `text` (case folded).
pub(super) fn h32(text: &str) -> u32 {
    or_io::gta6::hash::name_hash32(text.as_bytes())
}

/// The 64-bit name hash of `text` (case folded).
pub(super) fn h64(text: &str) -> u64 {
    or_io::gta6::hash::name_hash64(text.as_bytes())
}
