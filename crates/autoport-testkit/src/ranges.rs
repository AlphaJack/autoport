//! Made-up range packs (`.dat`).

use sha2::{Digest as _, Sha256};

use crate::words::len_i32;

/// A range `.dat`: `magic`, then each record `(offset, data, old SHA-256)` with its new SHA-256.
#[must_use]
pub fn range_dat(magic: [u8; 8], records: &[(i64, &[u8], [u8; 32])]) -> Vec<u8> {
    let mut v = magic.to_vec();
    v.extend(len_i32(records.len()).to_le_bytes());
    for (off, data, old) in records {
        v.extend(off.to_le_bytes());
        v.extend(len_i32(data.len()).to_le_bytes());
        v.extend(old);
        v.extend(Sha256::digest(data));
        v.extend(*data);
    }
    v
}
