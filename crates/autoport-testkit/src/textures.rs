//! Made-up Czft textures (`.ctex`) and texture pools.

use crate::words::len32;

/// A `.ctex` of the texture `key`: its pieces `(offset, size, place)`, then `data`.
#[must_use]
pub fn ctex(key: u64, pieces: &[(u64, u32, u32)], data: &[u8]) -> Vec<u8> {
    let mut f = b"CZTX".to_vec();
    f.extend_from_slice(&1u32.to_le_bytes());
    f.extend_from_slice(&1u32.to_le_bytes());
    f.extend_from_slice(&key.to_le_bytes());
    f.extend_from_slice(&len32(pieces.len()).to_le_bytes());
    f.extend_from_slice(&len32(data.len()).to_le_bytes());
    for &(off, size, place) in pieces {
        f.extend_from_slice(&off.to_le_bytes());
        f.extend_from_slice(&0x100u32.to_le_bytes());
        f.extend_from_slice(&size.to_le_bytes());
        f.extend_from_slice(&place.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
    }
    f.extend_from_slice(data);
    f
}

/// A pool with 3 chunks: two of key 0x20's texture (at page 0x10), one other.
#[must_use]
pub fn pool() -> Vec<u8> {
    let row = |off: u64, page: u64| (off / 256) | (8 << 26) | (page << 30);
    let rows = [
        row(0x1000, 0x10),
        row(0x1800, 0x11),
        row(0x2000, 0x13),
        row(0x2400, 0x14),
    ];
    let mut f = b"RDS5".to_vec();
    f.extend_from_slice(&4u32.to_le_bytes());
    f.extend_from_slice(&0u64.to_le_bytes());
    for r in rows {
        f.extend_from_slice(&r.to_le_bytes());
    }
    f.resize(256, 0);
    f.extend_from_slice(b"ETPF");
    for v in [634u32, 2, 16] {
        f.extend_from_slice(&v.to_le_bytes());
    }
    let rec = |page: u32| {
        let mut r = [0u8; 16];
        r[4..8].copy_from_slice(&(72u32 << 3).to_le_bytes());
        r[8..12].copy_from_slice(&(page | 0xabc0_0000).to_le_bytes());
        r
    };
    f.extend_from_slice(&rec(0x10));
    f.extend_from_slice(&rec(0x14));
    f.extend_from_slice(&0x20u64.to_le_bytes());
    f.extend_from_slice(&0x30u64.to_le_bytes());
    f
}
