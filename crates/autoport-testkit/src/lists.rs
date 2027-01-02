//! A made-up car list (`vehiclecontent`), laid out as the game's.

use autoport_write::write::gameconfig::checksum;
use vicerpf_core::hash::joaat;

use crate::words::{len32, put};

/// What fills a block row's last word, but the last row's.
const FILLER: u64 = 0xAAAA_AAAA_AAAA_AAAA;
/// What pads the head before the first block.
const HEAD_PAD: u8 = 0x70;
/// The block rows: from 8, 16 bytes each, the block's size at 4.
const ROWS_AT: usize = 8;
const ROW: usize = 16;
const ROW_SIZE: usize = 4;

/// `s` as an inline text item: 15 bytes, then 0x80 with its length.
fn short(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.resize(15, 0);
    v.push(0x80 | u8::try_from(s.len()).unwrap_or(0));
    v
}

/// A list `{count, capacity, reference to block `to` (1-based), offset 0}`.
fn list_at(count: u32, to: u64) -> Vec<u8> {
    [
        &count.to_le_bytes()[..],
        &count.to_le_bytes(),
        &to.to_le_bytes(),
    ]
    .concat()
}

/// The file of `head`, `blocks` and `rest`: the blocks' sizes in the head, the length and the checksum written.
fn build(mut out: Vec<u8>, blocks: &[Vec<u8>], rest: &[u8]) -> Vec<u8> {
    for (k, b) in blocks.iter().enumerate() {
        put(
            &mut out,
            ROWS_AT + ROW * k + ROW_SIZE,
            &len32(b.len()).to_le_bytes(),
        );
    }
    for (k, b) in blocks.iter().enumerate() {
        let n = out.len().next_multiple_of(16) - out.len();
        out.extend(std::iter::repeat_n(if k == 0 { HEAD_PAD } else { 0 }, n));
        out.extend(b);
    }
    out.resize(out.len().next_multiple_of(16), 0);
    let n = len32(out.len());
    put(&mut out, 4, &n.to_be_bytes());
    out.extend(rest);
    checksum(&mut out);
    out
}

/// A car list as the game's, in small, with `fast` on all three of its lists.
///
/// Block 1 has the hashes' list at 8, block 2 the lights' at 32, block 5 the cars' at 64; their items are in blocks
/// 3, 4 and 6.
#[must_use]
pub fn car_list() -> Vec<u8> {
    let at = |off: usize, size: usize, l: Vec<u8>| {
        let mut b = vec![0u8; size];
        b[off..off + l.len()].copy_from_slice(&l);
        b
    };
    let blocks = vec![
        at(8, 32, list_at(1, 3)),
        at(32, 48, list_at(1, 4)),
        joaat("fast").to_le_bytes().to_vec(),
        short("fast"),
        at(64, 80, list_at(1, 6)),
        short("fast"),
    ];
    let mut head = b"PSIN".to_vec();
    head.extend([0u8; 4]);
    for k in 0..blocks.len() {
        head.extend([0u8; 8]);
        let filler = if k + 1 < blocks.len() { FILLER } else { 0 };
        head.extend(filler.to_le_bytes());
    }
    let mut rest = b"CHKS".to_vec();
    rest.extend(20u32.to_be_bytes());
    rest.extend([0u8; 8]);
    rest.extend(b"zppp");
    build(head, &blocks, &rest)
}
