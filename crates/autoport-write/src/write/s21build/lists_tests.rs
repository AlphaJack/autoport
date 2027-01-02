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

fn short(s: &str) -> Vec<u8> {
    inline(s).unwrap()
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

/// A car list as the game's, in small: block 1 the hashes' list at 8, block 2 the lights' at 32,
/// block 5 the cars' at 64; their items in blocks 3, 4 and 6. `fast` is on all three.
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
    let mut head = MAGIC.to_vec();
    head.extend([0u8; 4]);
    for k in 0..blocks.len() {
        head.extend([0u8; 8]);
        let filler = if k + 1 < blocks.len() { FILLER } else { 0 };
        head.extend(filler.to_le_bytes());
    }
    let mut rest = CHKS.to_vec();
    rest.extend(CHKS_SIZE.to_be_bytes());
    rest.extend([0u8; 8]);
    rest.extend(b"zppp");
    build(&Psin { head, blocks, rest }).unwrap()
}

#[test]
fn cars_go_on_the_three_lists_once() {
    let d = car_list();
    assert_eq!(names(&d).unwrap(), ["fast"]);
    assert_eq!(merge(&d, &["fast".to_owned()]).unwrap(), d);
    let m = merge(&d, &["fast".to_owned(), "newcar".to_owned()]).unwrap();
    assert_eq!(names(&m).unwrap(), ["fast", "newcar"]);
    let p = parse(&m).unwrap();
    assert_eq!(texts(&p, LIGHTS).unwrap(), ["fast", "newcar"]);
    let hashes: Vec<u32> = items(&p, HASHES, 4)
        .unwrap()
        .iter()
        .map(|h| u32_at(h, 0).unwrap())
        .collect();
    assert_eq!(hashes, [joaat("fast"), joaat("newcar")]);
    // the checksum is the one gameconfig writes
    let mut again = m.clone();
    crate::write::gameconfig::checksum(&mut again);
    assert_eq!(again, m);
    assert_eq!(
        merge(&d, &["a_name_of_16_byte".to_owned()]),
        Err(Error::CarName("a_name_of_16_byte".to_owned()))
    );
}

#[test]
fn an_append_adds_parts_and_array_items() {
    let d = car_list();
    let place = |block, at| Place { block, at };
    // one part (8 bytes to block 0) with a reference at 0 to its own start, one item of the cars'
    // array (block 4, 0-based, at 64), no move
    let mut f = Append {
        parts: vec![s21::Part {
            block: 0,
            bytes: vec![0; 8],
        }],
        fixes: vec![s21::Reference {
            from: place(0, 0),
            to: place(0, 0),
        }],
        appended: vec![s21::Items {
            array: place(4, 64),
            size: 16,
            items: vec![s21::Item {
                bytes: short("bcps"),
                references: Vec::new(),
            }],
        }],
        moved: Vec::new(),
    };
    let m = psin_append(&d, std::slice::from_ref(&f)).unwrap();
    assert_eq!(names(&m).unwrap(), ["fast", "bcps"]);
    let p = parse(&m).unwrap();
    assert_eq!(u64_at(&p.blocks[0], 32).unwrap(), 1 | 32 << REF_SHIFT);
    f.parts[0].block = 99;
    assert!(psin_append(&d, &[f]).is_err());
}

#[test]
fn tints_and_rigs_take_the_cars_items() {
    let tints = b"<x>\r\n  <data>\r\n    <Item><a /></Item>\r\n  </data>\r\n</x>";
    let flat = tints_unindented(tints);
    assert!(flat.starts_with(b"<x>\r\n<data>"));
    let m = tints_merge(&flat, &["<Item>b</Item>\r\n".to_owned()]).unwrap();
    let text = String::from_utf8(m).unwrap();
    assert!(text.contains("<Item><a /></Item>\r\n<Item>b</Item>\r\n</data>"));
    assert!(tints_merge(b"<data></data>", &[]).is_err());
    let rig = [&b"RBF0abcd"[..], &RIG_END].concat();
    assert_eq!(
        rig_merge(&rig, &[b"xy".to_vec()]).unwrap(),
        [&b"RBF0abcdxy"[..], &RIG_END].concat()
    );
    assert!(rig_merge(b"RBF0", &[]).is_err());
}
