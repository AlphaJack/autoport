//! Made-up `S21DIFF1` diffs.

use autoport_ir::hash::fnv;
use autoport_ir::ir::s21::DIFF_MAGIC;

use crate::words::{len32, len64};

/// An `S21DIFF1` of `stock` putting `new` at `at`.
#[must_use]
pub fn diff(stock: &[u8], at: u32, new: &[u8]) -> Vec<u8> {
    let mut d = DIFF_MAGIC.to_vec();
    d.extend(len64(stock.len()).to_le_bytes());
    d.extend(fnv(stock).to_le_bytes());
    d.extend(1u32.to_le_bytes());
    d.extend(0u32.to_le_bytes());
    d.extend(at.to_le_bytes());
    d.extend(len32(new.len()).to_le_bytes());
    d.extend(new);
    d
}
