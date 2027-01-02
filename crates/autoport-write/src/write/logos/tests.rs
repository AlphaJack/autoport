use std::io::Write as _;
use std::path::Path;

use flate2::Compression;
use flate2::write::ZlibEncoder;

use super::*;
use autoport_ir::files::Memory;
use autoport_ir::ir::logos::Place;

/// A diff as the installer's `diff` writes it: `(own bytes, copy of old at, len)` in turn, then the
/// last own bytes.
fn diff(size: usize, steps: &[(&[u8], usize, usize)], last: &[u8]) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, v: usize) {
        let mut v = u64::try_from(v).unwrap();
        while v >= 128 {
            out.push(u8::try_from(v & 127).unwrap() | 128);
            v >>= 7;
        }
        out.push(u8::try_from(v).unwrap());
    }
    let (mut ops, mut own, mut follow) = (Vec::new(), Vec::new(), 0usize);
    for (lit, at, len) in steps {
        put(&mut ops, lit.len());
        own.extend_from_slice(lit);
        let d = i64::try_from(*at).unwrap() - i64::try_from(follow + lit.len()).unwrap();
        put(&mut ops, usize::try_from((d << 1) ^ (d >> 63)).unwrap());
        put(&mut ops, *len);
        follow = at + len;
    }
    put(&mut ops, last.len());
    own.extend_from_slice(last);
    let mut out = Vec::new();
    put(&mut out, size);
    put(&mut out, ops.len());
    out.extend(ops);
    out.extend(own);
    out
}

#[test]
fn a_diff_copies_the_old_bytes_and_its_own() {
    let old = b"0123456789abcdefghij";
    // "XY" + old[10..16] + old[2..4] + "Z"
    let d = diff(11, &[(b"XY", 10, 6), (b"", 2, 2)], b"Z");
    assert_eq!(patch(old, Diff(&d)).unwrap(), b"XYabcdef23Z");
    assert!(matches!(
        patch(old, Diff(&d[..d.len() - 1])),
        Err(Error::Diff(_))
    ));
    let outside = diff(4, &[(b"", 18, 4)], b"");
    assert!(matches!(patch(old, Diff(&outside)), Err(Error::Diff(_))));
    let wrong_size = diff(3, &[(b"XY", 0, 2)], b"");
    assert!(matches!(patch(old, Diff(&wrong_size)), Err(Error::Diff(_))));
}

#[test]
fn names_by_key_those_with_a_folder() {
    assert_eq!(
        stream_name("levels.rpf/levels/americas/vehicles/vehicles_cars_sport.rpf/banshee_hi.zft"),
        "banshee_hi.zft"
    );
    assert_eq!(
        stream_name(
            "packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/carbonizzare/vehicleinfostr.zmt"
        ),
        format!("0x{:016x}.zmt", name_hash("carbonizzare/vehicleinfostr"))
    );
    assert_eq!(
        text_table("data.rpf/data/lang/american_final.rpf/global"),
        Some(("american", "global"))
    );
    assert_eq!(
        text_table("data.rpf/data/lang/american_final.rpf/global.zmt"),
        None
    );
    assert_eq!(text_table("levels.rpf/x.rpf/global"), None);
}

fn zlib(b: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(b).unwrap();
    z.finish().unwrap()
}

#[test]
fn pictures_over_the_game_bytes_the_pak_names() {
    let host = Memory::new();
    let game = Path::new("game")
        .join("data")
        .join("ttdb")
        .join("vehicles")
        .join("ttdb_vehicles.ttpf");
    let stock: Vec<u8> = (0..64u8).collect();
    host.put(&game, stock.clone());
    let new = [b"AAAA".as_slice(), b"BBBBBBBB".as_slice(), b"CC".as_slice()];
    let places = [
        (4u64, &stock[4..8]),
        (16, &stock[16..24]),
        (40, &stock[40..42]),
    ];
    let mut mixed = Vec::new();
    let mut marked = Vec::new();
    for ((at, old), n) in places.iter().zip(new) {
        mixed.extend(old.iter().zip(n).map(|(a, b)| a ^ b));
        let mut mark = [0; MARK_LEN];
        mark.copy_from_slice(&sha256(old)[..MARK_LEN]);
        marked.push(Place {
            at: *at,
            len: old.len() as u64,
            mark,
        });
    }
    // the game holds other bytes at the last place
    marked[2].mark = [0; MARK_LEN];
    let z = zlib(&mixed);
    host.put(Path::new("logos.pak"), z.clone());
    let p = Pictures {
        file: "data/ttdb/vehicles/ttdb_vehicles.ttpf".into(),
        size: stock.len() as u64,
        places: marked,
        data: DataRef {
            path: "logos.pak".into(),
            offset: 0,
            len: z.len() as u64,
            zlib: true,
            xor: true,
        },
        patch: "logos_planches.carpatch".into(),
    };
    let (bytes, ranges, left) = pictures(&host, &game, &p, Path::new("out.bin")).unwrap();
    assert_eq!(bytes, b"AAAABBBBBBBB");
    assert_eq!(left, 1);
    let got: Vec<(u64, u64, u64)> = ranges
        .iter()
        .map(|r| (r.offset, r.len, r.data.offset))
        .collect();
    assert_eq!(got, [(4, 4, 0), (16, 8, 4)]);
    assert_eq!(ranges[1].old_sha256, Some(sha256(&stock[16..24])));
    assert_eq!(ranges[1].new_sha256, Some(sha256(b"BBBBBBBB")));
    let mut short = p.clone();
    short.places.pop();
    assert!(matches!(
        pictures(&host, &game, &short, Path::new("out.bin")),
        Err(Error::Pictures { .. })
    ));
}
