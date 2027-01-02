//! s21carloader's builder (`s21build`), ported: how it combines the s21 cars with the game's own
//! tables. Pure functions over decoded bytes; `s21cars.rs` reads the game and stages the results.
//!
//! Origin: s21carloader 1.3 (s21build 6), `src/builder/src/{main,reg,vc}.rs`, MIT, Copyright (c)
//! 2026 S21 (THIRD-PARTY.txt). Each function names the one it ports. What changed: errors are
//! variants, not `anyhow` messages; numbers are named; maps are ordered (`BTreeMap`); reads past
//! the end are errors, not panics. Placing grafts into the game's archives (`main.rs` `patch`) is
//! not ported: Autoport stages loose files instead (FORMATS.md -> "s21carloader car").

mod bytes;
pub mod glow;
pub mod lists;
pub mod psin_diff;
pub mod register;

use crate::hash::fnv;
use crate::ir::s21::Diff;
pub use bytes::{Error, R};
use bytes::{put, us};

/// The stock entry `stock` with `diff`'s changes (s21build `main.rs` `diff_apply`).
///
/// # Errors
/// A diff for other stock bytes (another game version), or a change outside the entry.
pub fn apply_diff(diff: &Diff, stock: &[u8]) -> R<Vec<u8>> {
    if us(diff.size)? != stock.len() || diff.fnv != fnv(stock) {
        return Err(Error::Diff(
            "not the expected game entry (another game version?)",
        ));
    }
    let mut out = stock.to_vec();
    for c in &diff.changes {
        put(&mut out, us(c.at)?, &c.bytes).map_err(|_| Error::Diff("a change outside"))?;
    }
    Ok(out)
}

// The `S21DIFF1` writer, for the s21 cars' tests; other crates' tests take it too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    #![cfg_attr(
        not(test),
        allow(
            dead_code,
            unused_imports,
            reason = "built without its tests for other crates' tests (`test-support`)"
        )
    )]
    #![allow(
        missing_debug_implementations,
        clippy::expect_used,
        clippy::missing_errors_doc,
        clippy::missing_panics_doc,
        clippy::must_use_candidate,
        clippy::panic,
        clippy::too_long_first_doc_paragraph,
        clippy::unwrap_used,
        clippy::wildcard_imports,
        reason = "test helpers: built for other crates' tests too (`test-support`), where clippy does not take them for tests"
    )]

    use super::*;
    use crate::ir::s21::DIFF_MAGIC;
    #[cfg(test)]
    use crate::read::formats::s21::diff as decode;

    /// An `S21DIFF1` of `stock` putting `new` at `at`.
    pub fn diff(stock: &[u8], at: u32, new: &[u8]) -> Vec<u8> {
        let mut d = DIFF_MAGIC.to_vec();
        d.extend((stock.len() as u64).to_le_bytes());
        d.extend(fnv(stock).to_le_bytes());
        d.extend(1u32.to_le_bytes());
        d.extend(0u32.to_le_bytes());
        d.extend(at.to_le_bytes());
        d.extend(u32::try_from(new.len()).unwrap().to_le_bytes());
        d.extend(new);
        d
    }

    #[test]
    fn diff_applies_to_its_stock_entry_only() {
        let stock = b"0123456789".to_vec();
        let d = diff(&stock, 2, b"ab");
        let decoded = decode(&d).unwrap();
        assert_eq!(decoded.encode(), d);
        assert_eq!(apply_diff(&decoded, &stock).unwrap(), b"01ab456789");
        assert!(matches!(
            apply_diff(&decoded, b"0123456788"),
            Err(Error::Diff(_))
        ));
        let mut long = d;
        long.push(0);
        assert!(decode(&long).is_err());
        let outside = decode(&diff(&stock, 9, b"ab")).unwrap();
        assert!(apply_diff(&outside, &stock).is_err());
    }
}
