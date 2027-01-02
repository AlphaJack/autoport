//! A game for tests, in place of the real one.
//!
//! Plaintext archives (an executable with no keys) written by vicerpf, holding vicerpf's own test tables. Its stock
//! car is `fast` (vicerpf-cars' test donor): `packs.rpf` has the vehicle metadata archive (content list,
//! `fast/vehicleinfo`), `levels.rpf` a vehicle archive (`fast`'s three models and its class file), `data.rpf` the
//! handling table and the text archive.

use std::path::{Path, PathBuf};

use autoport_ir::audio::{self, ENGINE, GAME_OBJECTS, ITEMS, Key, LIST_HEAD, Settings};
use autoport_ir::files::{Files, Memory};
use autoport_ir::game::{Archives, EXE, open_archive};
use autoport_ir::hash::name_hash;
use autoport_ir::ir::hzsound::RECORDS;
use autoport_ir::ir::parts::SCREENS;
use autoport_ir::ir::{Aspects, DataRef, Range};
use autoport_write::write::carcopy::Game;
use autoport_write::write::catalogue::NAME as CATALOGUE;
use autoport_write::write::gameconfig::{NAME as GAMECONFIG, VEHICLE_POOL, checksum};
use autoport_write::write::rebuild::Rebuild as _;
use vicerpf_cars::newcar::tests::{content, with_body};
use vicerpf_cars::texttable::tests::table as text_table;
use vicerpf_core::exe::{Exe, MAGIC_DEC};
use vicerpf_core::hash::joaat;
use vicerpf_core::rpf::{COL_CHUNKS, COL_HASH32, COL_LOC, COL_NAME, Entry};
use vicerpf_core::write::{Change, empty_archive_bytes, rebuild};

use crate::catalogue;
use crate::error::Fallible;
use crate::gameconfig::table;
use crate::lists::car_list;
use crate::register;
use crate::words::{len16, len32, len64};

/// Entry type of a table (`.zmt`), as in the game.
pub const TABLE: u8 = 11;
/// Entry type given to models (`.zft`) here.
pub const MODEL: u8 = 6;
/// Entry type of a model's ray-tracing tree (`.zbft`), as in the game.
pub const TREE: u8 = 17;
/// The archive of ray-tracing trees, and `fast_hi`'s tree in it (`add_trees`).
pub const TREES: &str = "pack/core_bvh4/core_bvh4.rpf";
pub const FAST_TREE: &[u8] = b"fast_hi's ray-tracing tree";
/// Entry type of a nested archive.
const NESTED: u8 = 0;
/// Free bytes at the end of the vehicle catalogue (`catalogue::synthetic`).
pub const CATALOGUE_ROOM: usize = 8192;
pub const CAR: &str = "fast";

/// Columns of the archives: location, name, short name, chunks (as vicerpf's own tests write them).
const COLUMNS: &[(u64, u16)] = &[
    (COL_LOC, 24),
    (COL_NAME, 8),
    (COL_HASH32, 4),
    (COL_CHUNKS, 8),
];

/// The executable of the test game: no keys, the entry types' extensions.
#[must_use]
pub fn exe() -> Exe {
    Exe::empty_with_exts(&[(TABLE, "zmt"), (MODEL, "zft"), (TREE, "zbft")])
}

/// The test game opened as the writers open the game.
pub trait TestGame {
    /// The test game in `dir`, as `Game::open` would open it with the test executable (`exe`).
    #[must_use]
    fn fixture(fs: &dyn Files, dir: &Path) -> Self;
}

impl TestGame for Game {
    fn fixture(fs: &dyn Files, dir: &Path) -> Self {
        Self::with_archives(Archives::with_exe(fs, dir, exe()), dir)
    }
}

/// Puts `TREES` in the test game in `dir`, with `fast_hi`'s tree under `levels/vehicles/fast_bvh`.
///
/// # Errors
/// vicerpf does not write the archives.
pub fn add_trees(host: &Memory, dir: &Path) -> Fallible<()> {
    let trees = archive(vec![entry("fast_hi", TREE, FAST_TREE.to_vec())])?;
    let file = TREES.split('/').fold(dir.to_path_buf(), |p, c| p.join(c));
    host.put(
        &file,
        archive(vec![entry("levels/vehicles/fast_bvh", NESTED, trees)])?,
    );
    Ok(())
}

/// The class sheet the s21carloader Linux port's `furia_models` go in.
pub const SUPER_SHEET: &str = "vehicles_cars_super";

/// Puts the lists of the s21carloader Linux port's part kinds in the test game in `dir`.
///
/// Each is a made-up car list (`car_list`) for the made-up rows to append to: the live displays' list (`screens`, its
/// key in `data.rpf`) and the class sheet `SUPER_SHEET` (`furia_models`, in `levels.rpf`).
///
/// # Errors
/// vicerpf does not read or write the archives.
pub fn add_port_lists(host: &Memory, dir: &Path) -> Fallible<()> {
    let screens = Change {
        name: SCREENS,
        ..entry("", TABLE, car_list())
    };
    add_entries(host, &dir.join("data.rpf"), vec![screens])?;
    add_entries(
        host,
        &dir.join("levels.rpf"),
        vec![entry(SUPER_SHEET, TABLE, car_list())],
    )
}

/// The archive at `path` in `host` written again with `entries` added.
fn add_entries(host: &Memory, path: &Path, entries: Vec<Change>) -> Fallible<()> {
    let exe = exe();
    let a = open_archive(&host.shared(), &exe, path)?;
    let mut out = Vec::new();
    rebuild(&exe, &a, entries, &mut out)?;
    host.put(path, out);
    Ok(())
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

fn archive(entries: Vec<Change>) -> Fallible<Vec<u8>> {
    let empty = Memory::new();
    let path = Path::new("empty.rpf");
    empty.put(path, empty_archive_bytes(COLUMNS));
    let exe = exe();
    let a = open_archive(&empty.shared(), &exe, path)?;
    let mut out = Vec::new();
    rebuild(&exe, &a, entries, &mut out)?;
    Ok(out)
}

/// The test game's vehicle pool (`Vehicles`), as the game has it.
const VEHICLES: u32 = 700;
/// The test game's vehicle model pool, as the game has it.
pub const VEHICLE_MODELS: u32 = 350;

/// A `data/gameconfig` with two pool sizes, vehicle models 350, and its checksum.
fn gameconfig() -> Vec<u8> {
    let mut t = table(&[
        (joaat("Vehicles"), VEHICLES),
        (joaat(VEHICLE_POOL), VEHICLE_MODELS),
    ]);
    checksum(&mut t);
    t
}

/// A test game in `host`'s folder `fixtures/<name>`.
///
/// # Errors
/// vicerpf does not write the archives.
pub fn game(host: &Memory, name: &str) -> Fallible<PathBuf> {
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

/// The audio metadata file of `s21_game`'s `audio.rpf`, by the path it is opened by.
pub const REL: &str = "config/game_common.dat581.rel";

/// The key list of `rel`.
const ENGINES: &str = "engines";

/// `REL`, made up: the sound objects of a game whose one engine is `CAR`'s, and the key list
/// of the engines by 32-bit name (`ENGINES`).
fn rel() -> Fallible<Vec<u8>> {
    const ENGINE_LEN: usize = 16;
    let mut data = ITEMS.to_le_bytes().to_vec();
    let car = len32(data.len());
    let mut engine = vec![0; ENGINE_LEN];
    engine[0] = ENGINE;
    data.extend(engine);
    let list = len32(data.len());
    for w in [LIST_HEAD, 1, joaat(CAR), car] {
        data.extend(w.to_le_bytes());
    }
    let objects = [(CAR, car), (ENGINES, list)];
    let mut short: Vec<Key<u32>> = (objects.iter())
        .map(|&(n, at)| Key { key: joaat(n), at })
        .collect();
    short.sort_by_key(|k| audio::order(k.key));
    let mut long: Vec<Key<u64>> = (objects.iter())
        .map(|&(n, at)| Key {
            key: name_hash(n),
            at,
        })
        .collect();
    long.sort_by_key(|k| audio::order(k.key));
    let s = Settings {
        kind: GAME_OBJECTS,
        data,
        groups: Vec::new(),
        unread: Vec::new(),
        short,
        long,
        places: [Vec::new(), Vec::new(), Vec::new()],
        names: Vec::new(),
        named: Vec::new(),
    };
    Ok(s.write()?)
}

/// `audio.rpf`'s untyped entries: a manifest naming `game_common`, and `REL` (`rel`).
fn audio() -> Fallible<Vec<Change>> {
    Ok([
        ("manifest", b"BaseCommon:game_common:GameObjects\n".to_vec()),
        (REL, rel()?),
    ]
    .into_iter()
    .map(|(path, bytes)| Change {
        ty: None,
        ..entry(path, TABLE, bytes)
    })
    .collect())
}

/// The type of the game's sound list (`RECORDS`) in `native_sound_game`'s `audio.rpf`: it has no
/// index by 64-bit name.
const RECORDS_KIND: u32 = 166;
/// The archive nested in `native_sound_game`'s `audio.rpf` with `fast`'s sound bank, and the bank.
pub const BANK_ARCHIVE: &str = "sfx/fast_engine";
pub const BANK: &str = "fast_engine";
pub const BANK_BYTES: &[u8] = b"ADAT fast's engine recordings";

/// `RECORDS`, made up: one record of `fast`'s sounds, by 32-bit name only.
fn records() -> Vec<u8> {
    let mut data = ITEMS.to_le_bytes().to_vec();
    data.extend([69, 0, 0, 0]);
    let mut b = RECORDS_KIND.to_le_bytes().to_vec();
    b.extend(len32(data.len()).to_le_bytes());
    b.extend(&data);
    // groups and the part not read, empty; one index record; three place lists, names and their
    // places, empty
    let words = [0, 0, 1, joaat("fast_sounds"), 4, 0, 0, 0, 0, 0];
    b.extend(words.iter().flat_map(|w: &u32| w.to_le_bytes()));
    b
}

/// The stock entries a `.hzsound` of `native_sound_game` is made over: the sound objects
/// (`REL`), the sound list (`RECORDS`) and the bank (`BANK_BYTES`).
///
/// # Errors
/// The objects do not write.
pub fn native_stock() -> Fallible<[Vec<u8>; 3]> {
    Ok([rel()?, records(), BANK_BYTES.to_vec()])
}

/// The s21 test game (`s21_game`) whose `audio.rpf` has the sound list `RECORDS` too, and the
/// archive `BANK_ARCHIVE` with the bank `BANK`.
///
/// # Errors
/// vicerpf does not write the archives.
pub fn native_sound_game(host: &Memory, name: &str) -> Fallible<PathBuf> {
    let dir = s21_game(host, name)?;
    let untyped = |path: &str, bytes: Vec<u8>| Change {
        ty: None,
        ..entry(path, TABLE, bytes)
    };
    let bank = archive(vec![untyped(BANK, BANK_BYTES.to_vec())])?;
    let mut entries = audio()?;
    entries.push(untyped(RECORDS, records()));
    entries.push(entry(BANK_ARCHIVE, NESTED, bank));
    host.put(&dir.join("audio.rpf"), archive(entries)?);
    Ok(dir)
}

/// The stock `data/dials` of `s21_game`.
pub const DIALS: &[u8] = b"stock dials table";
/// `fast/vehicleinfo` in `s21_game`.
pub const S21_INFO: &[u8] = b"fast's vehicleinfo, as stock";

/// A test game for s21 cars in `host`'s folder `fixtures/<name>`.
///
/// As `game`, with s21build's made-up register and car list, a small `fast/vehicleinfo`, a stock `data/dials` and
/// `audio.rpf` (`REL`).
///
/// # Errors
/// vicerpf does not write the archives.
pub fn s21_game(host: &Memory, name: &str) -> Fallible<PathBuf> {
    let dir = write_game(host, name, Kind::S21)?;
    let entries = audio()?;
    host.put(&dir.join("audio.rpf"), archive(entries)?);
    Ok(dir)
}

fn write_game(host: &Memory, name: &str, kind: Kind) -> Fallible<PathBuf> {
    let dir = Path::new("fixtures").join(name);
    let d = with_body(&[], false);
    let (list, register, info) = match kind {
        Kind::CarCopy => (
            content(),
            catalogue::synthetic(CATALOGUE_ROOM),
            d.info.clone(),
        ),
        Kind::S21 => (car_list(), register::synthetic(), S21_INFO.to_vec()),
    };
    let metadata = archive(vec![
        entry("vehiclecontent", TABLE, list),
        entry(&format!("{CAR}/vehicleinfo"), TABLE, info),
        entry(CATALOGUE, TABLE, register),
    ])?;
    let mut vehicles: Vec<Change> = d
        .models
        .iter()
        .map(|(part, b)| {
            let stem = part.strip_suffix(".zft").unwrap_or(part);
            entry(&format!("{CAR}{stem}"), MODEL, b.clone())
        })
        .collect();
    vehicles.push(entry("vehicles/class", TABLE, d.class.clone()));
    let vehicles = archive(vehicles)?;
    let texts = archive(vec![entry("global", TABLE, text_table())])?;
    let mut data = vec![
        entry("data/vehiclehandling", TABLE, d.handling),
        entry(GAMECONFIG, TABLE, gameconfig()),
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
        host.put(&dir.join(file), archive(entries)?);
    }
    Ok(dir)
}

/// The test game's executable as a file, for code that opens the game itself (`Archives::open`).
///
/// A PE with only an `.rdata` section holding what vicerpf finds there by its shape: an archive key record and its
/// blob, the extension table (`exe`'s types, the others with made-up names) and two sets of cipher tables. The test
/// game's archives are in the clear, so neither its key nor its tables are used.
#[must_use]
pub fn exe_file() -> Vec<u8> {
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
    let va = |at: usize| BASE + len64(RVA + at);
    let mut rdata = vec![0u8; BLOB + BLOB_LEN];
    for set in 0..2 {
        for (i, b) in rdata[set * SET..set * SET + 16 * 256]
            .iter_mut()
            .enumerate()
        {
            *b = u8::try_from(i % 256).unwrap_or(0);
        }
    }
    let record = [
        (ARCHIVE_KEY << 32) | (AES_KEY << 24),
        va(BLOB),
        len64(BLOB_LEN),
    ];
    for (i, w) in record.iter().enumerate() {
        rdata[RECORD + i * 8..RECORD + i * 8 + 8].copy_from_slice(&w.to_le_bytes());
    }
    for ty in 0..TYPES {
        let name = match u8::try_from(ty).unwrap_or(u8::MAX) {
            NESTED => "rpf".to_owned(),
            MODEL => "zft".to_owned(),
            TABLE => "zmt".to_owned(),
            TREE => "zbft".to_owned(),
            n => format!("x{n}"),
        };
        let at = NAMES + ty * 8;
        rdata[at..at + name.len()].copy_from_slice(name.as_bytes());
        rdata[EXTS + ty * 8..EXTS + ty * 8 + 8].copy_from_slice(&va(at).to_le_bytes());
    }
    rdata[BLOB..BLOB + 4].copy_from_slice(&MAGIC_DEC.to_le_bytes());
    let mut file = vec![0u8; HEAD];
    file[..2].copy_from_slice(b"MZ");
    file[0x3C..0x40].copy_from_slice(&len32(PE).to_le_bytes());
    file[PE..PE + 4].copy_from_slice(b"PE\0\0");
    file[PE + 6..PE + 8].copy_from_slice(&1u16.to_le_bytes());
    file[PE + 20..PE + 22].copy_from_slice(&len16(OPTIONAL).to_le_bytes());
    file[PE + 48..PE + 56].copy_from_slice(&BASE.to_le_bytes());
    let section = PE + 24 + OPTIONAL;
    file[section..section + 6].copy_from_slice(b".rdata");
    let len = len32(rdata.len());
    let rva = len32(RVA);
    for (at, w) in [(8, len), (12, rva), (16, len), (20, rva)] {
        file[section + at..section + at + 4].copy_from_slice(&w.to_le_bytes());
    }
    file.extend(rdata);
    file
}

/// A test game (`game`) in `host`'s folder `fixtures/<name>` with its executable (`exe_file`).
///
/// Code that opens the game itself reads the executable.
///
/// # Errors
/// vicerpf does not write the archives.
pub fn game_with_exe(host: &Memory, name: &str) -> Fallible<PathBuf> {
    let dir = game(host, name)?;
    host.put(&dir.join(EXE), exe_file());
    Ok(dir)
}

/// The test game's handling table (`data/vehiclehandling` in `data.rpf`): its archive and entry.
///
/// As `dir`'s archives have them.
///
/// # Errors
/// The archive does not open.
pub fn handling(host: &Memory, dir: &Path) -> Fallible<(Archives, usize, Entry)> {
    let mut game = Archives::with_exe(host, dir, exe());
    let key = name_hash("data/vehiclehandling");
    let (a, e) = game.find("data.rpf", key)?;
    Ok((game, a, e))
}

/// A car's raw byte ranges of `data.rpf` (in the test game in `dir`) that change its handling table.
///
/// Each byte `at` of the decoded table is XOR `flip`, the ranges' data in `packs/<name>/`.
///
/// # Errors
/// The table is not read or rewritten.
pub fn table_ranges(
    host: &Memory,
    dir: &Path,
    name: &str,
    changes: &[(usize, u8)],
) -> Fallible<Vec<Range>> {
    let (game, a, e) = handling(host, dir)?;
    let mut table = game.read_entry(a, &e)?;
    for (at, flip) in changes {
        table[*at] ^= flip;
    }
    let (file, patches) = game.rewrite_entry(a, &e, &table)?;
    let folder = dir.join("packs").join(name);
    let range = |(k, (offset, bytes)): (usize, (u64, Vec<u8>))| {
        let path = folder.join(format!("{k}.bin"));
        let len = len64(bytes.len());
        host.put(&path, bytes);
        Range {
            file: file.clone(),
            offset,
            len,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: true,
            aspects: Aspects::ALL,
            data: DataRef {
                path,
                offset: 0,
                len,
                zlib: false,
                xor: false,
            },
        }
    };
    Ok(patches.into_iter().enumerate().map(range).collect())
}
