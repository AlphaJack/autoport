use autoport_testkit::dfx2::{B, old, sample, stored, var, zlib};

use super::*;
use autoport_read::read::formats::dfx2::parse;

#[test]
fn blocks_change_as_carfix_changes_them() {
    let (stored_edits, _) = sample().unwrap();
    let edits = parse(&stored_edits).unwrap();
    let mut want = old();
    want[4..6].fill(0xff);
    want[10..12].fill(0);
    want[20..23].copy_from_slice(b"abc");
    let zlib_block = edits.at(16).unwrap();
    assert_eq!(
        changed(&edits, zlib_block, &zlib(&old()).unwrap()).unwrap(),
        want
    );
    let plain = edits.at(2048).unwrap();
    assert_eq!(changed(&edits, plain, &old()).unwrap(), want);
    // moved: longer, its patch past the old end
    let moved = edits.at(4096).unwrap();
    let mut longer = old();
    longer.resize(80, 0);
    longer[70..72].copy_from_slice(b"zz");
    assert_eq!(
        changed(&edits, moved, &zlib(&old()).unwrap()).unwrap(),
        longer
    );
    let whole = edits.at(1024).unwrap();
    assert_eq!(whole_bytes(&edits, whole).unwrap(), b"12345");
    assert!(matches!(
        changed(&edits, whole, b"12345"),
        Err(ChangeError::Whole { at: 1024 })
    ));
    assert!(matches!(
        whole_bytes(&edits, zlib_block),
        Err(ChangeError::Whole { at: 16 })
    ));
    // other data than the edits are for
    assert!(matches!(
        changed(&edits, zlib_block, &zlib(&old()[1..]).unwrap()),
        Err(ChangeError::BlockSize { have: 63, .. })
    ));
}

#[test]
fn a_patch_past_the_end_of_its_block_is_refused() {
    let block = B {
        at: 0,
        sizes: [64, 8],
        mode: 1,
        counts: [0, 1],
        data: [var(6), var(3), b"abc".to_vec()].concat(),
    };
    let e = parse(&stored(&[block]).unwrap()).unwrap();
    let b = e.at(0).unwrap();
    assert!(matches!(
        changed(&e, b, &[0; 8]),
        Err(ChangeError::Outside { at: 0 })
    ));
}
