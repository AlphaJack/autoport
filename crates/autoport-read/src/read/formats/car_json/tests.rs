use std::fmt::Write as _;
use std::io::Write as _;

use base64::engine::general_purpose::STANDARD_NO_PAD;

use super::*;
use autoport_ir::ir::car_recipe::Pair;
use autoport_write::write::from_game::{RecipeError, build_part, build_table};

fn sha_hex(b: &[u8]) -> String {
    digest(b).iter().fold(String::new(), |mut s, x| {
        write!(s, "{x:02x}").unwrap();
        s
    })
}

fn b64(b: &[u8]) -> String {
    STANDARD_NO_PAD.encode(b)
}

fn deflate(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}

/// A stock table of 64 bytes, changed at 8 (4 bytes) and, with the other car, at 40.
fn table_json(stock: &[u8]) -> (String, Vec<u8>, Vec<u8>) {
    let mut alone = stock.to_vec();
    alone[8..12].copy_from_slice(b"NEW!");
    let mut both = alone.clone();
    both[40..42].copy_from_slice(b"M5");
    let old = &sha_hex(&stock[8..12])[..16];
    let old_extra = &sha_hex(&stock[40..42])[..16];
    let json = format!(
        r#"{{"id":"m2","name":"BMW M2","donor":"Cypher","other":{{"id":"m5"}},
        "tables":[{{"file":"cars/M2/car/a.bin","archive":"packs.rpf","size":64,"needed":true,"without":"",
          "parts":[[100,64,0]],"changes":[[8,"{old}","{}"]],"extra":[[40,"{old_extra}","{}"]],
          "sha":"{}","shaBoth":"{}"}}],
        "files":[{{"file":"cars/M2/patches.txt","sha":"00"}}]}}"#,
        b64(b"NEW!"),
        b64(b"M5"),
        sha_hex(&alone),
        sha_hex(&both)
    );
    (json, alone, both)
}

#[test]
fn base64_reads_padded_and_bare() {
    assert_eq!(base64("TkVXIQ=="), Some(b"NEW!".to_vec()));
    assert_eq!(base64("TkVXIQ"), Some(b"NEW!".to_vec()));
    assert_eq!(base64(&b64(b"abc")), Some(b"abc".to_vec()));
    assert_eq!(base64("T*"), None);
}

#[test]
fn reads_the_recipe() {
    let (json, ..) = table_json(&[7u8; 64]);
    let r = read(&json).unwrap();
    assert_eq!((r.id.as_str(), r.donor.as_str()), ("m2", "Cypher"));
    assert_eq!(r.other.as_deref(), Some("m5"));
    assert_eq!(r.files, ["cars/M2/patches.txt"]);
    let t = &r.tables[0];
    assert_eq!(
        t.pieces,
        [Piece {
            at: 100,
            len: 64,
            stored: Stored::Plain
        }]
    );
    assert_eq!(t.changes[0].new, b"NEW!");
    assert_eq!(t.changes[0].old.len(), 8);
    assert!(t.needed && t.sha_both.is_some());
}

#[test]
fn a_missing_key_names_its_place() {
    let e = read(r#"{"id":"x","name":"x","donor":"x","tables":[{"file":"a"}]}"#).unwrap_err();
    assert!(e.to_string().contains("tables[0].archive"), "{e}");
}

#[test]
fn builds_a_table_alone_and_with_the_other_car() {
    let stock: Vec<u8> = (0..64).collect();
    let (json, alone, both) = table_json(&stock);
    let t = &read(&json).unwrap().tables[0];
    assert_eq!(build_table(t, stock.clone(), Pair::Alone).unwrap(), alone);
    assert_eq!(build_table(t, stock, Pair::WithOther).unwrap(), both);
}

#[test]
fn another_game_version_is_refused() {
    let stock: Vec<u8> = (0..64).collect();
    let (json, ..) = table_json(&stock);
    let t = &read(&json).unwrap().tables[0];
    let mut other = stock.clone();
    other[9] = 0xff;
    assert!(matches!(
        build_table(t, other, Pair::Alone),
        Err(RecipeError::NotStock(_))
    ));
    assert!(matches!(
        build_table(t, stock[..60].to_vec(), Pair::Alone),
        Err(RecipeError::NotStock(_))
    ));
}

#[test]
fn joins_plain_and_zlib_pieces() {
    let mut zlib = vec![0x78, 0x9c];
    zlib.extend(deflate(b"world"));
    let mut out = Vec::new();
    join(
        Piece {
            at: 0,
            len: 5,
            stored: Stored::Plain,
        },
        b"hello",
        &mut out,
    )
    .unwrap();
    join(
        Piece {
            at: 9,
            len: 0,
            stored: Stored::Zlib,
        },
        &zlib,
        &mut out,
    )
    .unwrap();
    assert_eq!(out, b"helloworld");
    let broken = join(
        Piece {
            at: 9,
            len: 0,
            stored: Stored::Zlib,
        },
        &[0x78, 0x9c, 0xff, 0xff],
        &mut out,
    );
    assert!(matches!(broken, Err(Error::Inflate(_))));
}

/// A `CPD1` patch: `n`, the copies, then the bytes to add.
fn patch(n: usize, copies: &[(i32, i32, i32)], adds: &[u8]) -> Vec<u8> {
    let mut r = Vec::new();
    r.extend(i32::try_from(n).unwrap().to_le_bytes());
    r.extend(i32::try_from(copies.len()).unwrap().to_le_bytes());
    for (to, from, len) in copies {
        for w in [to, from, len] {
            r.extend(w.to_le_bytes());
        }
    }
    r.extend(adds);
    let mut out = b"CPD1".to_vec();
    out.extend([0x78, 0x9c]);
    out.extend(deflate(&r));
    out
}

fn part(stock: &[u8], result: &[u8]) -> Part {
    Part {
        file: "mods/stream/m2/part.zft".into(),
        archive: "levels.rpf".into(),
        pieces: Vec::new(),
        old: digest(stock)[..8].to_vec(),
        patch: "part.bin".into(),
        sha: digest(result),
    }
}

#[test]
fn builds_a_part_from_copies_and_added_bytes() {
    let stock = b"ABCDEFGH";
    // "EFGH" at 0, "AB" at 4, then +1 on the last byte
    let want = b"EFGHAC";
    let p = patch(6, &[(0, 4, 4), (4, 0, 2)], &[0, 0, 0, 0, 0, 1]);
    let decoded = part_patch(&part(stock, want), stock, PatchBytes(&p)).unwrap();
    assert_eq!(
        build_part(&part(stock, want), stock, &decoded).unwrap(),
        want
    );
}

#[test]
fn a_damaged_patch_or_another_stock_is_refused() {
    let stock = b"ABCDEFGH";
    let want = b"EFGH";
    let p = patch(4, &[(0, 4, 4)], &[0; 4]);
    let wrong_stock = part(b"other", want);
    assert!(matches!(
        part_patch(&wrong_stock, stock, PatchBytes(&p)),
        Err(Error::NotStock(_))
    ));
    let past_the_end = patch(4, &[(0, 6, 4)], &[0; 4]);
    let decoded = part_patch(&part(stock, want), stock, PatchBytes(&past_the_end)).unwrap();
    assert!(matches!(
        build_part(&part(stock, want), stock, &decoded),
        Err(RecipeError::Patch(_))
    ));
    assert!(matches!(
        part_patch(&part(stock, want), stock, PatchBytes(b"XXXX..")),
        Err(Error::Patch(_))
    ));
}
