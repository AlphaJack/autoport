use std::path::Path;

use autoport_testkit::logos::{POOL, pak};

use super::*;

fn read_pak() -> (Vec<u8>, LogoPak) {
    let bytes = pak().unwrap();
    let n = head_len(&bytes).unwrap();
    let start = usize::try_from(HEAD_AT).unwrap();
    let head = &bytes[start..start + usize::try_from(n).unwrap()];
    let p = read(head, Path::new("logos.pak")).unwrap();
    (bytes, p)
}

#[test]
fn entries_by_their_path_and_pictures_by_their_places() {
    let (bytes, p) = read_pak();
    let paths: Vec<&str> = p.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "levels.rpf/levels/vehicles/fast.rpf/fast_hi.zft",
            "packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/fast/vehicleinfo.zmt",
            "data.rpf/data/lang/american_final.rpf/global",
        ]
    );
    let e = &p.entries[0];
    assert_eq!(e.patch, "marques_fast.carpatch");
    assert!(e.diff.zlib && !e.diff.xor);
    // the diff is in the file, after the head
    let end = usize::try_from(e.diff.offset + e.diff.len).unwrap();
    assert!(end <= bytes.len());
    assert_eq!(bytes[usize::try_from(e.diff.offset).unwrap()], 0x78);
    let [pics] = p.pictures.as_slice() else {
        panic!("one patch of pictures")
    };
    assert_eq!(pics.file, POOL);
    let places: Vec<(u64, u64)> = pics.places.iter().map(|x| (x.at, x.len)).collect();
    assert_eq!(places, [(16, 8), (64, 4)]);
    assert!(pics.data.zlib && pics.data.xor);
}

#[test]
fn what_is_no_pak() {
    assert!(matches!(
        head_len(b"LOGOPAK2\0\0\0\0\0\0\0\0"),
        Err(Error::Magic)
    ));
    assert!(matches!(head_len(b"LOGOPAK1"), Err(Error::Magic)));
    let mut big = MAGIC.to_vec();
    big.extend((MAX_HEAD + 1).to_le_bytes());
    assert!(matches!(head_len(&big), Err(Error::Head(_))));
    let twice = br#"{"patches": [{"archive": "a.rpf", "nested": ["b.rpf", "c.rpf"], "out": "x", "entries": []}]}"#;
    assert!(matches!(read(twice, Path::new("p")), Err(Error::Nested(_))));
    let no_sha = br#"{"patches": [{"archive": "a.rpf", "out": "x", "entries": [{"name": "n.zft", "at": 0, "len": 1}]}]}"#;
    assert!(matches!(
        read(no_sha, Path::new("p")),
        Err(Error::Key { .. })
    ));
}
