//! A game for tests, in place of the real one: plaintext archives (an executable with no keys)
//! written by vicerpf, holding vicerpf's own test tables. Its stock car is `fast` (vicerpf-cars'
//! test donor): `packs.rpf` has the vehicle metadata archive (content list, `fast/vehicleinfo`),
//! `levels.rpf` a vehicle archive (`fast`'s three models and its class file), `data.rpf` the
//! handling table and the text archive.

use std::path::{Path, PathBuf};

use vicerpf_cars::newcar::tests::{content, with_body};
use vicerpf_core::exe::Exe;
use vicerpf_core::rpf::{COL_CHUNKS, COL_HASH32, COL_LOC, COL_NAME};
use vicerpf_core::write::{Change, empty_archive_bytes, rebuild};

use crate::files::{Files, Memory};
use crate::hash::name_hash;
use crate::read::game::open_archive;

/// Entry type of a table (`.zmt`), as in the game.
pub(crate) const TABLE: u8 = 11;
/// Entry type given to models (`.zft`) here.
pub(crate) const MODEL: u8 = 6;
/// Entry type of a nested archive.
const NESTED: u8 = 0;
/// Free bytes at the end of the vehicle catalogue (`crate::write::catalogue::tests::synthetic`).
pub(crate) const CATALOGUE_ROOM: usize = 8192;
pub(crate) const CAR: &str = "fast";

/// Columns of the archives: location, name, short name, chunks (as vicerpf's own tests write them).
const COLUMNS: &[(u64, u16)] = &[
    (COL_LOC, 24),
    (COL_NAME, 8),
    (COL_HASH32, 4),
    (COL_CHUNKS, 8),
];

/// The executable of the test game: no keys, the two entry types' extensions.
pub(crate) fn exe() -> Exe {
    Exe::empty_with_exts(&[(TABLE, "zmt"), (MODEL, "zft")])
}

/// An entry named `path` (its name key) of type `ty`.
fn entry(path: &str, ty: u8, bytes: Vec<u8>) -> Change {
    Change {
        name: name_hash(path),
        hash32: None,
        ty: Some(ty),
        bytes,
        raw: ty == NESTED,
    }
}

fn archive(entries: Vec<Change>) -> Vec<u8> {
    let empty = Memory::new();
    let path = Path::new("empty.rpf");
    empty.put(path, empty_archive_bytes(COLUMNS));
    let exe = exe();
    let a = open_archive(&empty.shared(), &exe, path).unwrap();
    let mut out = Vec::new();
    rebuild(&exe, &a, entries, &mut out).unwrap();
    out
}

/// The test game's vehicle pool (`Vehicles`), as the game has it.
const VEHICLES: u32 = 700;
/// The test game's vehicle model pool, as the game has it.
pub(crate) const VEHICLE_MODELS: u32 = 350;

/// A `data/gameconfig` with two pool sizes, vehicle models 350, and its checksum.
fn gameconfig() -> Vec<u8> {
    use crate::write::gameconfig::{VEHICLE_POOL, checksum, tests::table};
    use vicerpf_core::hash::joaat;
    let mut t = table(&[
        (joaat("Vehicles"), VEHICLES),
        (joaat(VEHICLE_POOL), VEHICLE_MODELS),
    ]);
    checksum(&mut t);
    t
}

/// A test game in `host`'s folder `fixtures/<name>`.
pub(crate) fn game(host: &Memory, name: &str) -> PathBuf {
    write_game(host, name, Kind::CarCopy)
}

/// What a test game's shared tables are made for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// vicerpf's content list and the catalogue's made-up table.
    CarCopy,
    /// s21build's made-up car list and register (their layouts are the game's, vicerpf's test
    /// content list is laid out otherwise), and a stock `data/dials`.
    S21,
}

/// The audio metadata file of [`s21_game`]'s `audio.rpf`, by the path it is opened by.
pub(crate) const REL: &str = "config/game_common.dat581.rel";

/// `audio.rpf`'s untyped entries: a manifest naming `game_common`, and [`REL`] (type 581, its
/// length, a body).
fn audio() -> Vec<Change> {
    const REL_TYPE: u32 = 581;
    const BODY: &[u8] = b"stock";
    let mut rel = REL_TYPE.to_le_bytes().to_vec();
    rel.extend(u32::try_from(BODY.len()).unwrap().to_le_bytes());
    rel.extend(BODY);
    [
        ("manifest", b"BaseCommon:game_common:GameObjects\n".to_vec()),
        (REL, rel),
    ]
    .into_iter()
    .map(|(path, bytes)| Change {
        ty: None,
        ..entry(path, TABLE, bytes)
    })
    .collect()
}

/// The stock `data/dials` of [`s21_game`].
pub(crate) const DIALS: &[u8] = b"stock dials table";
/// `fast/vehicleinfo` in [`s21_game`].
pub(crate) const S21_INFO: &[u8] = b"fast's vehicleinfo, as stock";

/// A test game for s21 cars in `host`'s folder `fixtures/<name>`: as [`game`], with s21build's
/// made-up register and car list, a small `fast/vehicleinfo`, a stock `data/dials` and `audio.rpf`
/// ([`REL`]).
pub(crate) fn s21_game(host: &Memory, name: &str) -> PathBuf {
    let dir = write_game(host, name, Kind::S21);
    host.put(&dir.join("audio.rpf"), archive(audio()));
    dir
}

fn write_game(host: &Memory, name: &str, kind: Kind) -> PathBuf {
    let dir = Path::new("fixtures").join(name);
    let d = with_body(&[], false);
    let (list, register, info) = match kind {
        Kind::CarCopy => (
            content(),
            crate::write::catalogue::tests::synthetic(CATALOGUE_ROOM),
            d.info.clone(),
        ),
        Kind::S21 => (
            crate::write::s21build::lists::tests::car_list(),
            crate::write::s21build::register::tests::synthetic(),
            S21_INFO.to_vec(),
        ),
    };
    let metadata = archive(vec![
        entry("vehiclecontent", TABLE, list),
        entry(&format!("{CAR}/vehicleinfo"), TABLE, info),
        entry(crate::write::catalogue::NAME, TABLE, register),
    ]);
    let mut vehicles: Vec<Change> = d
        .models
        .iter()
        .map(|(part, b)| {
            let stem = part.strip_suffix(".zft").unwrap_or(part);
            entry(&format!("{CAR}{stem}"), MODEL, b.clone())
        })
        .collect();
    vehicles.push(entry("vehicles/class", TABLE, d.class.clone()));
    let vehicles = archive(vehicles);
    let texts = archive(vec![entry(
        "global",
        TABLE,
        vicerpf_cars::texttable::tests::table(),
    )]);
    let mut data = vec![
        entry("data/vehiclehandling", TABLE, d.handling),
        entry(crate::write::gameconfig::NAME, TABLE, gameconfig()),
        entry("data/lang/american_final", NESTED, texts.clone()),
        // a second language, with the same table
        entry("data/lang/french_final", NESTED, texts),
    ];
    if kind == Kind::S21 {
        data.push(entry("data/dials", TABLE, DIALS.to_vec()));
    }
    let files = [
        (
            "packs.rpf",
            vec![entry(
                "packs/base/data/vehicles/vehicle_metadata",
                NESTED,
                metadata,
            )],
        ),
        (
            "levels.rpf",
            vec![entry("levels/vehicles/fast", NESTED, vehicles)],
        ),
        ("data.rpf", data),
    ];
    for (file, entries) in files {
        host.put(&dir.join(file), archive(entries));
    }
    dir
}

/// The test game's executable as a file, for code that opens the game itself
/// ([`crate::read::game::Archives::open`]): a PE with only an `.rdata` section holding what vicerpf
/// finds there by its shape. An archive key record and its blob, the extension table ([`exe`]'s
/// types, the others with made-up names) and two sets of cipher tables. The test game's archives
/// are in the clear, so neither its key nor its tables are used.
pub(crate) fn exe_file() -> Vec<u8> {
    use vicerpf_core::exe::MAGIC_DEC;
    const HEAD: usize = 0x1000;
    const PE: usize = 0x80;
    const OPTIONAL: usize = 0xF0;
    const BASE: u64 = 0x1_4000_0000;
    // `.rdata` at the same offset in the file and in memory
    const RVA: usize = 0x1000;
    // 16 input tables of 256 bytes, then 16 T-tables of 1 KiB
    const SET: usize = 0x5000;
    const RECORD: usize = 2 * SET;
    const EXTS: usize = RECORD + 24;
    const TYPES: usize = 19;
    const NAMES: usize = EXTS + TYPES * 8;
    const BLOB: usize = 0xA200;
    const BLOB_LEN: usize = 4340;
    const ARCHIVE_KEY: u64 = 0x1000_0001;
    const AES_KEY: u64 = 2;
    let va = |at: usize| BASE + u64::try_from(RVA + at).unwrap();
    let mut rdata = vec![0u8; BLOB + BLOB_LEN];
    for set in 0..2 {
        for (i, b) in rdata[set * SET..set * SET + 16 * 256]
            .iter_mut()
            .enumerate()
        {
            *b = u8::try_from(i % 256).unwrap();
        }
    }
    let record = [
        (ARCHIVE_KEY << 32) | (AES_KEY << 24),
        va(BLOB),
        u64::try_from(BLOB_LEN).unwrap(),
    ];
    for (i, w) in record.iter().enumerate() {
        rdata[RECORD + i * 8..RECORD + i * 8 + 8].copy_from_slice(&w.to_le_bytes());
    }
    for ty in 0..TYPES {
        let name = match u8::try_from(ty).unwrap() {
            NESTED => "rpf".to_owned(),
            MODEL => "zft".to_owned(),
            TABLE => "zmt".to_owned(),
            n => format!("x{n}"),
        };
        let at = NAMES + ty * 8;
        rdata[at..at + name.len()].copy_from_slice(name.as_bytes());
        rdata[EXTS + ty * 8..EXTS + ty * 8 + 8].copy_from_slice(&va(at).to_le_bytes());
    }
    rdata[BLOB..BLOB + 4].copy_from_slice(&MAGIC_DEC.to_le_bytes());
    let mut file = vec![0u8; HEAD];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C..0x40].copy_from_slice(&u32::try_from(PE).unwrap().to_le_bytes());
    file[PE..PE + 4].copy_from_slice(b"PE\0\0");
    file[PE + 6..PE + 8].copy_from_slice(&1u16.to_le_bytes());
    file[PE + 20..PE + 22].copy_from_slice(&u16::try_from(OPTIONAL).unwrap().to_le_bytes());
    file[PE + 48..PE + 56].copy_from_slice(&BASE.to_le_bytes());
    let section = PE + 24 + OPTIONAL;
    file[section..section + 6].copy_from_slice(b".rdata");
    let len = u32::try_from(rdata.len()).unwrap();
    let rva = u32::try_from(RVA).unwrap();
    for (at, w) in [(8, len), (12, rva), (16, len), (20, rva)] {
        file[section + at..section + at + 4].copy_from_slice(&w.to_le_bytes());
    }
    file.extend(rdata);
    file
}

/// A test game ([`game`]) in `host`'s folder `fixtures/<name>` with its executable
/// ([`exe_file`]), which code that opens the game itself reads.
pub(crate) fn game_with_exe(host: &Memory, name: &str) -> PathBuf {
    let dir = game(host, name);
    host.put(&dir.join(crate::read::game::EXE), exe_file());
    dir
}
