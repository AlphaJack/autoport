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

/// A struct type of the made-up register: 16 bytes, no fields.
const CAR: u32 = 0xC0C0_0001;

fn w32(d: &mut [u8], at: usize, v: u32) {
    d[at..at + 4].copy_from_slice(&v.to_le_bytes());
}

fn w64(d: &mut [u8], at: usize, v: u64) {
    d[at..at + 8].copy_from_slice(&v.to_le_bytes());
}

/// A one-page register: the root (0x60, its record list an array field), the record list (0xa0,
/// two records), the car records (0xc0), the block table right after them (0xe0), the schemas
/// from 0x200.
pub fn synthetic() -> Vec<u8> {
    let mut d = vec![0u8; PAGE];
    let b = |o: u64| BASE + o;
    w64(&mut d, ROOT_HEAD_AT, b(0x60));
    w64(&mut d, SCHEMAS_AT, b(0x200));
    w64(&mut d, BLOCKS_AT, b(0xe0));
    d[SCHEMA_COUNT_AT..SCHEMA_COUNT_AT + 2].copy_from_slice(&2u16.to_le_bytes());
    d[BLOCK_COUNT_AT..BLOCK_COUNT_AT + 2].copy_from_slice(&3u16.to_le_bytes());
    // root: two records, their list is block 2
    w32(&mut d, 0x60 + ROOT_COUNT, 2);
    w32(&mut d, 0x60 + ROOT_CAPACITY, 2);
    w64(&mut d, 0x60 + ROOT_LIST, 2);
    // the list: records 0 and 16 of block 3
    w64(&mut d, 0xa0, 3);
    w64(&mut d, 0xa8, 3 | 16 << REF_SHIFT);
    d[0xc0..0xd0].fill(0x11);
    d[0xd0..0xe0].fill(0x22);
    for (k, (t, n, at)) in [(ROOT, 0x40, 0x60), (REFS, 16, 0xa0), (CAR, 32, 0xc0)]
        .into_iter()
        .enumerate()
    {
        w32(&mut d, 0xe0 + 16 * k, t);
        w32(&mut d, 0xe0 + 16 * k + 4, n);
        w64(&mut d, 0xe0 + 16 * k + 8, b(at));
    }
    // schemas: the root (an array field at 0x28), the car (no fields); fields at 0x240
    for (k, (t, size, fields)) in [(ROOT, 0x40, 1u32), (CAR, 16, 0)].into_iter().enumerate() {
        let row = 0x200 + 32 * k;
        w32(&mut d, row, t);
        w64(&mut d, row + SCHEMA_FIELDS, b(0x240));
        w32(&mut d, row + SCHEMA_SIZE, size);
        w32(&mut d, row + SCHEMA_FLAGS, fields << 16);
    }
    for (i, v) in [0x1234, 0x28, ARRAYS, 0].into_iter().enumerate() {
        w32(&mut d, 0x240 + 4 * i, v);
    }
    d
}

/// A fragment: one car block of 16 bytes of `fill`, one record at its start.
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

/// The bytes a record reference points at (16 of them).
fn record(d: &[u8], v: u64) -> Vec<u8> {
    let r = rows(d).unwrap();
    let (block, at) = split_ref(v).unwrap();
    let o = offset(r[block].2).unwrap() + at;
    d[o..o + 16].to_vec()
}

#[test]
fn fragments_add_records_into_the_stock_blocks() {
    let stock = synthetic();
    assert_eq!(count(&stock).unwrap(), 2);
    let merged = merge(&stock, &[fragment(0x33), fragment(0x44)]).unwrap();
    assert_eq!(merged.len() % PAGE, 0);
    let reg = register(&merged).unwrap();
    assert_eq!(reg.list.len(), 4);
    // still one block per type: the added cars went into the stock car block
    assert_eq!(
        reg.rows.iter().map(|r| r.0).collect::<Vec<_>>(),
        [ROOT, REFS, CAR]
    );
    let fills: Vec<u8> = reg.list.iter().map(|v| record(&merged, *v)[0]).collect();
    assert_eq!(fills, [0x11, 0x22, 0x33, 0x44]);
    // the schemas moved with their field pointers
    assert_eq!(schemas(&merged).unwrap(), schemas(&stock).unwrap());
    // a fix-up outside the fragment
    let mut lost = fragment(0x55);
    lost.fixes.push(Place { block: 5, at: 0 });
    assert!(matches!(merge(&stock, &[lost]), Err(Error::Register(_))));
}

#[test]
fn fragments_combined_merge_as_they_do_apart() {
    let (a, b) = (fragment(0x33), fragment(0x44));
    let one = combine(&[a.clone(), b.clone()]).unwrap();
    assert_eq!(
        merge(&synthetic(), &[one]).unwrap(),
        merge(&synthetic(), &[a.clone(), b]).unwrap()
    );
    // a later fragment's reference at a fix-up moves past the blocks before it
    let mut linked = fragment(0x55);
    linked.fixes.push(Place { block: 0, at: 0 });
    w64(&mut linked.blocks[0].bytes, 0, 1 | 8 << REF_SHIFT);
    let one = combine(&[a, linked.clone()]).unwrap();
    let at = |block: u32| Place { block, at: 0 };
    assert_eq!(one.records, [at(0), at(1)]);
    assert_eq!(one.fixes, [at(1)]);
    assert_eq!(u64_at(&one.blocks[1].bytes, 0).unwrap(), 2 | 8 << REF_SHIFT);
    // a reference outside its fragment
    w64(&mut linked.blocks[0].bytes, 0, 2);
    assert!(combine(&[linked]).is_err());
}

#[test]
fn a_fragment_s_records_are_named_by_the_schema_s_name_field() {
    let name_at = 4;
    let mut s = Schemas::new();
    s.insert(CAR, (16, vec![[NAME_FIELD, name_at, 0, 0]]));
    assert_eq!(record_names(&s, &fragment(0x33)).unwrap(), [0x3333_3333]);
    // a type with no name field names nothing
    assert_eq!(
        record_names(&schemas(&synthetic()).unwrap(), &fragment(0x33)).unwrap(),
        Vec::<u32>::new()
    );
}

#[test]
fn a_fragment_of_an_unknown_type_is_refused() {
    let mut f = fragment(1);
    f.blocks[0].kind = 0xDEAD_BEEF;
    assert_eq!(
        merge(&synthetic(), &[f]),
        Err(Error::UnknownType(0xDEAD_BEEF))
    );
}

/// A walk list of 256 bytes: entries (keys 10 and 30) at 0x60, the root at 0x80, the table at
/// 0xa0, an empty schema table at 0xc0.
fn walk_list() -> Vec<u8> {
    let mut d = vec![0u8; 0x100];
    w64(&mut d, ROOT_HEAD_AT, BASE + 0x80);
    w64(&mut d, SCHEMAS_AT, BASE + 0xc0);
    w64(&mut d, BLOCKS_AT, BASE + 0xa0);
    d[BLOCK_COUNT_AT] = 2;
    for (i, k) in [10u64, 30].into_iter().enumerate() {
        w64(&mut d, 0x60 + 16 * i, k);
        w64(&mut d, 0x68 + 16 * i, k + 1);
    }
    w64(&mut d, 0x80, 1);
    d[0x80 + WALK_COUNT] = 2;
    d[0x80 + WALK_CAPACITY] = 2;
    for (k, (t, n, at)) in [(WALK_TYPES[0], 32, 0x60), (WALK_TYPES[1], 32, 0x80)]
        .into_iter()
        .enumerate()
    {
        w32(&mut d, 0xa0 + 16 * k, t);
        w32(&mut d, 0xa4 + 16 * k, n);
        w64(&mut d, 0xa8 + 16 * k, BASE + at);
    }
    d[0xc8] = 1;
    d
}

#[test]
fn walk_entries_are_added_in_key_order() {
    let d = walk_list();
    let entry = |key: u64| WalkEntry {
        key,
        value: key + 1,
    };
    assert_eq!(walk_merge(&d, &[entry(30)]).unwrap(), d);
    let m = walk_merge(&d, &[entry(20)]).unwrap();
    // a key given twice goes in once, with the first entry's value
    let mut again = entry(20);
    again.value ^= 1;
    assert_eq!(walk_merge(&d, &[entry(20), again, entry(30)]).unwrap(), m);
    let r = rows(&m).unwrap();
    assert_eq!(r.iter().map(|x| x.0).collect::<Vec<_>>(), WALK_TYPES);
    let at = offset(r[0].2).unwrap();
    let keys: Vec<u64> = (0..r[0].1 / 16)
        .map(|i| u64_at(&m, at + 16 * i).unwrap())
        .collect();
    assert_eq!(keys, [10, 20, 30]);
    let root = offset(r[1].2).unwrap();
    assert_eq!(usize::from(u16_at(&m, root + WALK_COUNT).unwrap()), 3);
    assert_eq!(u64_at(&m, root + WALK_REF).unwrap(), 1);
}
