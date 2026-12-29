/// `v` as the little-endian u32 the s21 files count in (saturated).
pub(super) fn le32(v: usize) -> [u8; 4] {
    u32::try_from(v).unwrap_or(u32::MAX).to_le_bytes()
}

/// The 32-bit name hash of `text` (case folded).
pub(super) fn h32(text: &str) -> u32 {
    or_io::gta6::hash::name_hash32(text.as_bytes())
}

/// The 64-bit name hash of `text` (case folded).
pub(super) fn h64(text: &str) -> u64 {
    or_io::gta6::hash::name_hash64(text.as_bytes())
}
