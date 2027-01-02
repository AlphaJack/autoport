//! Made-up `DFX2` edits.

use std::io::Write as _;

use crate::error::Fallible;
use crate::words::len32;

/// `d`, zlib'd.
///
/// # Errors
/// The encoder fails.
pub fn zlib(d: &[u8]) -> Fallible<Vec<u8>> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(d)?;
    Ok(e.finish()?)
}

/// `v` as a variable-length number: 7 bits a byte, the low ones first.
#[must_use]
pub fn var(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

/// One block: its head's numbers and its data.
#[derive(Debug)]
pub struct B {
    pub at: u64,
    pub sizes: [u32; 2],
    pub mode: u32,
    pub counts: [u32; 2],
    pub data: Vec<u8>,
}

/// The stored form of edits of `blocks`.
///
/// # Errors
/// The encoder fails.
pub fn stored(blocks: &[B]) -> Fallible<Vec<u8>> {
    let mut d = b"DFX2".to_vec();
    d.extend_from_slice(&len32(blocks.len()).to_le_bytes());
    for b in blocks {
        d.extend_from_slice(&b.at.to_le_bytes());
        for w in [b.sizes[0], b.sizes[1], b.mode, b.counts[0], b.counts[1]] {
            d.extend_from_slice(&w.to_le_bytes());
        }
    }
    for b in blocks {
        d.extend_from_slice(&b.data);
    }
    let mut out = len32(d.len()).to_le_bytes().to_vec();
    out.extend(zlib(&d)?);
    Ok(out)
}

/// The old block: 64 bytes 0, 1, 2, ...
#[must_use]
pub fn old() -> Vec<u8> {
    (0..64).collect()
}

/// Edits of four blocks (zlib, moved, whole, plain) and the zlib block's size.
///
/// # Errors
/// The encoder fails.
pub fn sample() -> Fallible<(Vec<u8>, u32)> {
    let packed = len32(zlib(&old())?.len());
    // damage edits at 2 * 2 = 4 (ff ff) and 4 + 2 * 3 = 10 (00 00), then "abc" at 20
    let ops = [
        var((2 << 1) | 1),
        var(3 << 1),
        var(20),
        var(3),
        b"abc".to_vec(),
    ]
    .concat();
    let zlib_block = B {
        at: 16,
        sizes: [packed, 64],
        mode: 0,
        counts: [2, 1],
        data: ops.clone(),
    };
    let moved = B {
        at: 512,
        sizes: [packed, 64],
        mode: 3,
        counts: [0, 1],
        data: [var(4096), var(99), var(80), var(70), var(2), b"zz".to_vec()].concat(),
    };
    let whole = B {
        at: 1024,
        sizes: [5, 0],
        mode: 2,
        counts: [0, 1],
        data: [var(0), var(5), b"12345".to_vec()].concat(),
    };
    let plain = B {
        at: 2048,
        sizes: [64, 64],
        mode: 1,
        counts: [2, 1],
        data: ops,
    };
    Ok((stored(&[zlib_block, moved, whole, plain])?, packed))
}
