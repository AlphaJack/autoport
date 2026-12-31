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

pub use bytes::{Error, R};
use bytes::{U32, put, rd32, rd64, rdn, span, us};

/// FNV-1a 64 offset basis and prime (s21build `main.rs` `fnv`).
const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x100_0000_01b3;

/// FNV-1a 64 of `b`, which `S21DIFF1` and `S21PTCH1` check stock bytes with.
#[must_use]
pub fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(FNV_BASIS, |h, x| {
        (h ^ u64::from(*x)).wrapping_mul(FNV_PRIME)
    })
}

/// `S21DIFF1`: magic, then the stock entry's size (`u64` at 8) and FNV-1a (`u64` at 16), the change
/// count (`u32` at 24), and from 32 each change `{offset: u32, length: u32, bytes}`.
pub use crate::read::formats::s21::DIFF_MAGIC;
const DIFF_SIZE: usize = 8;
const DIFF_FNV: usize = 16;
const DIFF_COUNT: usize = 24;
const DIFF_CHANGES: usize = 32;
const DIFF_CHANGE: usize = 2 * U32;

/// An `S21DIFF1` file: changes to a stock entry.
#[derive(Debug, Clone, Copy)]
pub struct S21Diff<'a>(pub &'a [u8]);

impl S21Diff<'_> {
    /// The stock entry `stock` with the file's changes (s21build `main.rs` `diff_apply`).
    ///
    /// # Errors
    /// Not an `S21DIFF1` file, or one for other stock bytes (another game version), or a change
    /// outside the entry.
    pub fn apply(self, stock: &[u8]) -> R<Vec<u8>> {
        let d = self.0;
        if !d.starts_with(DIFF_MAGIC) {
            return Err(Error::Diff("not an S21DIFF1 file"));
        }
        let size = rd64(d, DIFF_SIZE)?;
        if us(size)? != stock.len() || rd64(d, DIFF_FNV)? != fnv(stock) {
            return Err(Error::Diff(
                "not the expected game entry (another game version?)",
            ));
        }
        let mut out = stock.to_vec();
        let mut at = DIFF_CHANGES;
        for _ in 0..rd32(d, DIFF_COUNT)? {
            let o = rdn(d, at)?;
            let l = rdn(d, at + U32)?;
            at += DIFF_CHANGE;
            let change = span(d, at..at + l).map_err(|_| Error::Diff("a change outside"))?;
            put(&mut out, o, change).map_err(|_| Error::Diff("a change outside"))?;
            at += l;
        }
        if at == d.len() {
            Ok(out)
        } else {
            Err(Error::Diff("S21DIFF1 of the wrong length"))
        }
    }
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the `S21DIFF1` writer, for the s21 cars' tests"
)]
pub(crate) mod tests {
    use super::*;

    /// An `S21DIFF1` of `stock` putting `new` at `at`.
    pub(crate) fn diff(stock: &[u8], at: u32, new: &[u8]) -> Vec<u8> {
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
        assert_eq!(S21Diff(&d).apply(&stock).unwrap(), b"01ab456789");
        assert!(matches!(
            S21Diff(&d).apply(b"0123456788"),
            Err(Error::Diff(_))
        ));
        let mut long = d;
        long.push(0);
        assert!(S21Diff(&long).apply(&stock).is_err());
        let outside = diff(&stock, 9, b"ab");
        assert!(S21Diff(&outside).apply(&stock).is_err());
        assert_eq!(fnv(b""), FNV_BASIS);
    }
}
