//! Made-up `VRV1` recipes.

use std::io::Write as _;

use sha2::{Digest as _, Sha256};

use crate::error::Fallible;
use crate::words::len64;

/// A recipe, the stock blocks it is built over (where, stored as zlib) and the blocks it makes.
pub type Sample = (Vec<u8>, Vec<(u64, Vec<u8>)>, Vec<Vec<u8>>);

fn put_num(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn zlib(data: &[u8]) -> Fallible<Vec<u8>> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(data)?;
    Ok(e.finish()?)
}

/// A recipe over two stock blocks at 0x1000 and 0x2000, each stored as zlib.
///
/// Block 0 is "NEW", then `block` of the stock block, then "XXXXXXXX"; block 1 is the stock block whole (a
/// block's stock and rebuilt bytes have the same size).
///
/// # Errors
/// The encoders fail.
pub fn sample() -> Fallible<Sample> {
    let stock = [b"stock block one!".to_vec(), b"and the second".to_vec()];
    let first = zlib(&stock[0])?;
    let second = zlib(&stock[1])?;
    let stored: Vec<(u64, Vec<u8>)> = vec![(0x1000, first), (0x2000, second)];
    let made = [b"NEWblockXXXXXXXX".to_vec(), stock[1].clone()];
    let mut body = Vec::new();
    put_num(&mut body, 10);
    body.extend_from_slice(b"levels.rpf");
    put_num(&mut body, 2);
    for ((at, z), (s, m)) in stored.iter().zip(stock.iter().zip(&made)) {
        put_num(&mut body, *at);
        put_num(&mut body, len64(z.len()));
        put_num(&mut body, len64(m.len()));
        body.extend_from_slice(&Sha256::digest(s));
        body.extend_from_slice(&Sha256::digest(m));
    }
    put_num(&mut body, 3);
    body.extend_from_slice(b"NEW");
    put_num(&mut body, 5);
    put_num(&mut body, 6);
    put_num(&mut body, 8);
    body.extend_from_slice(b"XXXXXXXX");
    put_num(&mut body, 0);
    put_num(&mut body, 0);
    put_num(&mut body, len64(stock[1].len()));
    put_num(&mut body, len64(stock[0].len()));
    let mut e =
        flate2::write::DeflateEncoder::new(b"VRV1".to_vec(), flate2::Compression::default());
    e.write_all(&body)?;
    Ok((e.finish()?, stored, made.to_vec()))
}
