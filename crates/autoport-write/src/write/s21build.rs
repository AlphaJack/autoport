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

use autoport_ir::hash::fnv;
use autoport_ir::ir::s21::Diff;
use autoport_ir::le::put;
use bytes::us;
pub use bytes::{Error, R};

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

#[cfg(test)]
mod tests {
    use autoport_testkit::s21build::diff;

    use super::*;
    use autoport_read::read::formats::s21::diff as decode;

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
