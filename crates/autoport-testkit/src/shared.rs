//! Made-up rows a car appends to the game's shared tables.

use autoport_ir::ir::s21::APPEND_MAGIC;

/// An `S21PSIN1` append of one more car, `bcps`, to the made-up car list's cars (block 4 at 64).
///
/// As `psin_diff`'s tests build it, before it is read.
#[must_use]
pub fn one_more_bytes() -> Vec<u8> {
    let mut f = APPEND_MAGIC.to_vec();
    for v in [1u32, 1, 1, 0, 0, 8] {
        f.extend(v.to_le_bytes());
    }
    f.extend([0u8; 8]);
    for v in [0u32, 0, 0, 0, 4, 64, 16, 1] {
        f.extend(v.to_le_bytes());
    }
    f.extend(b"bcps\0\0\0\0\0\0\0\0\0\0\0\x84");
    f.extend(0u32.to_le_bytes());
    f
}
