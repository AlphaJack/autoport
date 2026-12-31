use std::io::Write as _;

use super::*;
use crate::files::Memory;

fn zlib(d: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(d).unwrap();
    e.finish().unwrap()
}

fn var(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = u8::try_from(v & 0x7f).unwrap();
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

/// One block: its head's numbers and its data.
struct B {
    at: u64,
    sizes: [u32; 2],
    mode: u32,
    counts: [u32; 2],
    data: Vec<u8>,
}

/// The stored form of edits of `blocks`.
fn stored(blocks: &[B]) -> Vec<u8> {
    let mut d = b"DFX2".to_vec();
    d.extend_from_slice(&u32::try_from(blocks.len()).unwrap().to_le_bytes());
    for b in blocks {
        d.extend_from_slice(&b.at.to_le_bytes());
        for w in [b.sizes[0], b.sizes[1], b.mode, b.counts[0], b.counts[1]] {
            d.extend_from_slice(&w.to_le_bytes());
        }
    }
    for b in blocks {
        d.extend_from_slice(&b.data);
    }
    let mut out = u32::try_from(d.len()).unwrap().to_le_bytes().to_vec();
    out.extend(zlib(&d));
    out
}

/// The old block: 64 bytes 0, 1, 2, ...
fn old() -> Vec<u8> {
    (0..64).collect()
}

/// Edits of four blocks: a zlib one, a moved one, a whole replacement and a plain one.
fn sample() -> (Vec<u8>, u32) {
    let packed = u32::try_from(zlib(&old()).len()).unwrap();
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
    (stored(&[zlib_block, moved, whole, plain]), packed)
}

#[test]
fn blocks_change_as_carfix_changes_them() {
    let (stored_edits, packed) = sample();
    let edits = Edits::read(&stored_edits).unwrap();
    assert_eq!(edits.len(), 4);
    let mut want = old();
    want[4..6].fill(0xff);
    want[10..12].fill(0);
    want[20..23].copy_from_slice(b"abc");
    let zlib_block = edits.at(16).unwrap();
    assert_eq!(
        (zlib_block.mode, zlib_block.result()),
        (Mode::Zlib, (16, packed, 64))
    );
    assert_eq!(edits.changed(zlib_block, &zlib(&old())).unwrap(), want);
    let plain = edits.at(2048).unwrap();
    assert_eq!(edits.changed(plain, &old()).unwrap(), want);
    // moved: found where it goes, longer, its patch past the old end
    assert!(edits.at(512).is_none());
    let moved = edits.at(4096).unwrap();
    assert_eq!(moved.result(), (4096, 99, 80));
    let mut longer = old();
    longer.resize(80, 0);
    longer[70..72].copy_from_slice(b"zz");
    assert_eq!(edits.changed(moved, &zlib(&old())).unwrap(), longer);
    let whole = edits.at(1024).unwrap();
    assert_eq!(edits.whole(whole).unwrap(), b"12345");
    assert!(matches!(
        edits.changed(whole, b"12345"),
        Err(Error::Whole { at: 1024 })
    ));
    assert!(matches!(
        edits.whole(zlib_block),
        Err(Error::Whole { at: 16 })
    ));
    // other data than the edits are for
    assert!(matches!(
        edits.changed(zlib_block, &zlib(&old()[1..])),
        Err(Error::BlockSize { have: 63, .. })
    ));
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
    let read = |blocks: &[B]| Edits::read(&stored(blocks));
    assert!(matches!(read(&[block(5, Vec::new())]), Err(Error::Mode(5))));
    // a patch longer than the edits hold
    assert!(matches!(
        read(&[block(1, [var(0), var(9), b"ab".to_vec()].concat())]),
        Err(Error::Short)
    ));
    // a patch past the end of its block
    let e = read(&[block(1, [var(6), var(3), b"abc".to_vec()].concat())]).unwrap();
    let b = e.at(0).unwrap();
    assert!(matches!(
        e.changed(b, &[0; 8]),
        Err(Error::Outside { at: 0 })
    ));
    let mut s = stored(&[]);
    s[0] += 1;
    assert!(matches!(Edits::read(&s), Err(Error::Inflate)));
    let mut no_magic = 4u32.to_le_bytes().to_vec();
    no_magic.extend(zlib(b"DFX1"));
    assert!(matches!(Edits::read(&no_magic), Err(Error::Magic)));
}

#[test]
fn files_go_with_the_data_their_names_say() {
    let host = Memory::new();
    let dir = Path::new("fix");
    let (s, _) = sample();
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
    assert_eq!(
        read(&host, &found["levels"]).unwrap(),
        Edits::read(&s).unwrap()
    );
}
