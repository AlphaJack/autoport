use autoport_testkit::dfx2::{B, sample, stored, var, zlib};

use super::*;
use autoport_ir::files::Memory;

#[test]
fn blocks_decode_with_their_ops() {
    let (stored_edits, packed) = sample().unwrap();
    let edits = parse(&stored_edits).unwrap();
    assert_eq!(edits.blocks.len(), 4);
    let zlib_block = edits.at(16).unwrap();
    assert_eq!(
        (zlib_block.mode, zlib_block.result()),
        (Mode::Zlib, (16, packed, 64))
    );
    let damage = [(2, true), (3, false)].map(|(pairs, set)| Damage { pairs, set });
    assert_eq!(zlib_block.damage, damage);
    let [p] = zlib_block.patches.as_slice() else {
        panic!("one patch")
    };
    assert_eq!((p.skip, edits.bytes(p)), (20, Some(&b"abc"[..])));
    // moved: found where it goes
    assert!(edits.at(512).is_none());
    assert_eq!(edits.at(4096).unwrap().result(), (4096, 99, 80));
}

#[test]
fn malformed_edits_are_refused() {
    let block = |mode: u32, data: Vec<u8>| B {
        at: 0,
        sizes: [64, 8],
        mode,
        counts: [0, 1],
        data,
    };
    let read = |blocks: &[B]| parse(&stored(blocks).unwrap());
    assert!(matches!(read(&[block(5, Vec::new())]), Err(Error::Mode(5))));
    // a patch longer than the edits hold
    assert!(matches!(
        read(&[block(1, [var(0), var(9), b"ab".to_vec()].concat())]),
        Err(Error::Short)
    ));
    let mut s = stored(&[]).unwrap();
    s[0] += 1;
    assert!(matches!(parse(&s), Err(Error::Inflate)));
    let mut no_magic = 4u32.to_le_bytes().to_vec();
    no_magic.extend(zlib(b"DFX1").unwrap());
    assert!(matches!(parse(&no_magic), Err(Error::Magic)));
}

#[test]
fn files_go_with_the_data_their_names_say() {
    let host = Memory::new();
    let dir = Path::new("fix");
    let (s, _) = sample().unwrap();
    let (one, two) = s.split_at(s.len() - 8);
    for (name, bytes) in [
        ("edits-2.bin", two),
        ("edits-1.bin", one),
        ("Edits-Packs-1.bin", s.as_slice()),
        ("edits-a-b.bin", s.as_slice()),
        ("edits-other.bin", b"not edits".as_slice()),
        ("notes.bin", s.as_slice()),
    ] {
        host.put(&dir.join(name), bytes);
    }
    let found = files(&host, dir);
    assert_eq!(found.keys().collect::<Vec<_>>(), ["levels", "packs"]);
    assert_eq!(
        found["levels"],
        [dir.join("edits-1.bin"), dir.join("edits-2.bin")]
    );
    assert_eq!(read(&host, &found["levels"]).unwrap(), parse(&s).unwrap());
}
