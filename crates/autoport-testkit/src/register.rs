//! A made-up register, as s21build reads and merges it, and fragments of it.

use autoport_ir::ir::s21::{Block, Fragment, Place};

use crate::words::{put, put32, put64};

/// A struct type of the made-up register: 16 bytes, no fields.
const CAR: u32 = 0xC0C0_0001;
/// The register's root and record list types, and the array field type.
const ROOT: u32 = 0xd25f_fb01;
const REFS: u32 = 7;
const ARRAYS: u32 = 0x5c;
/// Where the page's pointers point from.
const BASE: u64 = 0x5000_0000;
const PAGE: usize = 0x1_0000;
/// The header: the root's head, the schemas, the block table and their counts.
const ROOT_HEAD_AT: usize = 0x08;
const SCHEMAS_AT: usize = 0x28;
const BLOCKS_AT: usize = 0x38;
const SCHEMA_COUNT_AT: usize = 0x48;
const BLOCK_COUNT_AT: usize = 0x4c;
/// A schema row: its fields, its size, its flags (the field count in the high half).
const SCHEMA_FIELDS: usize = 16;
const SCHEMA_SIZE: usize = 24;
const SCHEMA_FLAGS: usize = 28;
/// The root's record list: count, capacity, reference.
const ROOT_COUNT: usize = 0x28;
const ROOT_CAPACITY: usize = 0x2c;
const ROOT_LIST: usize = 0x30;
/// A reference's offset, above its block.
const REF_SHIFT: u32 = 20;

/// A one-page register.
///
/// The root (0x60, its record list an array field), the record list (0xa0, two records), the car records (0xc0),
/// the block table right after them (0xe0), the schemas from 0x200.
#[must_use]
pub fn synthetic() -> Vec<u8> {
    let mut d = vec![0u8; PAGE];
    let b = |o: u64| BASE + o;
    put64(&mut d, ROOT_HEAD_AT, b(0x60));
    put64(&mut d, SCHEMAS_AT, b(0x200));
    put64(&mut d, BLOCKS_AT, b(0xe0));
    put(&mut d, SCHEMA_COUNT_AT, &2u16.to_le_bytes());
    put(&mut d, BLOCK_COUNT_AT, &3u16.to_le_bytes());
    // root: two records, their list is block 2
    put32(&mut d, 0x60 + ROOT_COUNT, 2);
    put32(&mut d, 0x60 + ROOT_CAPACITY, 2);
    put64(&mut d, 0x60 + ROOT_LIST, 2);
    // the list: records 0 and 16 of block 3
    put64(&mut d, 0xa0, 3);
    put64(&mut d, 0xa8, 3 | 16 << REF_SHIFT);
    d[0xc0..0xd0].fill(0x11);
    d[0xd0..0xe0].fill(0x22);
    for (k, (t, n, at)) in [(ROOT, 0x40, 0x60), (REFS, 16, 0xa0), (CAR, 32, 0xc0)]
        .into_iter()
        .enumerate()
    {
        put32(&mut d, 0xe0 + 16 * k, t);
        put32(&mut d, 0xe0 + 16 * k + 4, n);
        put64(&mut d, 0xe0 + 16 * k + 8, b(at));
    }
    // schemas: the root (an array field at 0x28), the car (no fields); fields at 0x240
    for (k, (t, size, fields)) in [(ROOT, 0x40, 1u32), (CAR, 16, 0)].into_iter().enumerate() {
        let row = 0x200 + 32 * k;
        put32(&mut d, row, t);
        put64(&mut d, row + SCHEMA_FIELDS, b(0x240));
        put32(&mut d, row + SCHEMA_SIZE, size);
        put32(&mut d, row + SCHEMA_FLAGS, fields << 16);
    }
    for (i, v) in [0x1234, 0x28, ARRAYS, 0].into_iter().enumerate() {
        put32(&mut d, 0x240 + 4 * i, v);
    }
    d
}

/// A fragment: one car block of 16 bytes of `fill`, one record at its start.
#[must_use]
pub fn fragment(fill: u8) -> Fragment {
    Fragment {
        blocks: vec![Block {
            kind: CAR,
            bytes: vec![fill; 16],
        }],
        records: vec![Place { block: 0, at: 0 }],
        fixes: Vec::new(),
    }
}
