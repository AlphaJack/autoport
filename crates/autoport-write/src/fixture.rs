//! A game for tests, in place of the real one: plaintext archives (an executable with no keys)
//! written by vicerpf, holding vicerpf's own test tables. Its stock car is `fast` (vicerpf-cars'
//! test donor): `packs.rpf` has the vehicle metadata archive (content list, `fast/vehicleinfo`),
//! `levels.rpf` a vehicle archive (`fast`'s three models and its class file), `data.rpf` the
//! handling table and the text archive.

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

use std::path::{Path, PathBuf};

use vicerpf_cars::newcar::tests::{content, with_body};
use vicerpf_core::exe::Exe;
use vicerpf_core::rpf::{COL_CHUNKS, COL_HASH32, COL_LOC, COL_NAME};
use vicerpf_core::write::{Change, empty_archive_bytes, rebuild};

use crate::files::{Files, Memory};
use crate::game::{Archives, open_archive};
use crate::hash::name_hash;
use crate::write::carcopy::Game;

/// Entry type of a table (`.zmt`), as in the game.
pub const TABLE: u8 = 11;
/// Entry type given to models (`.zft`) here.
pub const MODEL: u8 = 6;
/// Entry type of a model's ray-tracing tree (`.zbft`), as in the game.
pub const TREE: u8 = 17;
/// The archive of ray-tracing trees, and `fast_hi`'s tree in it ([`add_trees`]).
pub const TREES: &str = "pack/core_bvh4/core_bvh4.rpf";
pub const FAST_TREE: &[u8] = b"fast_hi's ray-tracing tree";
/// Entry type of a nested archive.
const NESTED: u8 = 0;
/// Free bytes at the end of the vehicle catalogue (`crate::write::catalogue::tests::synthetic`).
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
pub fn exe() -> Exe {
    Exe::empty_with_exts(&[(TABLE, "zmt"), (MODEL, "zft"), (TREE, "zbft")])
}

impl Game {
    /// The test game in `dir`, as [`Game::open`] would open it with the test executable ([`exe`]).
    pub fn fixture(fs: &dyn Files, dir: &Path) -> Self {
        Self::with_archives(Archives::with_exe(fs, dir, exe()), dir)
    }
}

/// Puts [`TREES`] in the test game in `dir`, with `fast_hi`'s tree under
/// `levels/vehicles/fast_bvh`.
pub fn add_trees(host: &Memory, dir: &Path) {
    let trees = archive(vec![entry("fast_hi", TREE, FAST_TREE.to_vec())]);
    let file = TREES.split('/').fold(dir.to_path_buf(), |p, c| p.join(c));
    host.put(
        &file,
        archive(vec![entry("levels/vehicles/fast_bvh", NESTED, trees)]),
    );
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
pub const VEHICLE_MODELS: u32 = 350;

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
pub fn game(host: &Memory, name: &str) -> PathBuf {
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
pub const REL: &str = "config/game_common.dat581.rel";

/// The key list of [`rel`].
const ENGINES: &str = "engines";

/// [`REL`], made up: the sound objects of a game whose one engine is [`CAR`]'s, and the key list
/// of the engines by 32-bit name ([`ENGINES`]).
fn rel() -> Vec<u8> {
    use crate::audio::{self, ENGINE, GAME_OBJECTS, ITEMS, Key, LIST_HEAD, Settings};
    use vicerpf_core::hash::joaat;
    const ENGINE_LEN: usize = 16;
    let mut data = ITEMS.to_le_bytes().to_vec();
    let car = u32::try_from(data.len()).unwrap();
    let mut engine = vec![0; ENGINE_LEN];
    engine[0] = ENGINE;
    data.extend(engine);
    let list = u32::try_from(data.len()).unwrap();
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
    s.write().unwrap()
}

/// `audio.rpf`'s untyped entries: a manifest naming `game_common`, and [`REL`] ([`rel`]).
fn audio() -> Vec<Change> {
    [
        ("manifest", b"BaseCommon:game_common:GameObjects\n".to_vec()),
        (REL, rel()),
    ]
    .into_iter()
    .map(|(path, bytes)| Change {
        ty: None,
        ..entry(path, TABLE, bytes)
    })
    .collect()
}

/// The stock `data/dials` of [`s21_game`].
pub const DIALS: &[u8] = b"stock dials table";
/// `fast/vehicleinfo` in [`s21_game`].
pub const S21_INFO: &[u8] = b"fast's vehicleinfo, as stock";

/// A test game for s21 cars in `host`'s folder `fixtures/<name>`: as [`game`], with s21build's
/// made-up register and car list, a small `fast/vehicleinfo`, a stock `data/dials` and `audio.rpf`
/// ([`REL`]).
pub fn s21_game(host: &Memory, name: &str) -> PathBuf {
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

/// The test game's executable, for code that opens the game itself.
pub mod tests;
