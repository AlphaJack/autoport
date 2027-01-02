//! The s21 test game's `audio.rpf` ([`fixture::REL`], one engine, `fast`'s): a sound pack's range
//! in that engine laid into the file, a range elsewhere left alone, and the add-on that takes
//! `fast`'s engine getting the change too.

use std::path::PathBuf;

use vicerpf_core::hash::joaat;

use super::*;
use autoport_ir::audio::ix;
use autoport_ir::files::Memory;
use autoport_ir::game::EXE;
use autoport_ir::ir::{Aspects, DataRef, Format, Kind, Origin};
use autoport_read::model::Component;
use autoport_read::read;
use autoport_read::read::cars::OriginOf;
use autoport_testkit::fixture;
use autoport_write::write::rebuild::Rebuild as _;

/// The file's header (type, data size) before the data, and the engine's offset in the data.
const HEAD: usize = 8;
const ENGINE_AT: usize = 4;
/// The engine's byte the pack changes (its last: a change there keeps the compressed entry's
/// size, which a range has to), and how.
const BYTE_AT: u32 = 15;
const FLIP: u8 = 0xFF;
/// Another pack's value of that byte.
const OTHER: u8 = 0x0F;
/// The other entry of `audio.rpf` (`fixture::audio`).
const MANIFEST: &str = "manifest";
const ADDON: &str = "newcar";

fn game(host: &Memory) -> PathBuf {
    let dir = fixture::s21_game(host, "fold").unwrap();
    host.put(&dir.join(EXE), fixture::exe_file());
    dir
}

/// The ranges of `audio.rpf` that flip the byte `at` of its entry `name` by [`FLIP`], their data
/// in `host`.
fn ranges(host: &Memory, dir: &Path, (name, at): (&str, usize)) -> Vec<Range> {
    let mut g = Archives::with_exe(host, dir, fixture::exe());
    let (a, e) = g.find(ARCHIVE, name_hash(name)).unwrap();
    let mut decoded = g.read_entry(a, &e).unwrap();
    decoded[at] ^= FLIP;
    let (_, runs) = g.rewrite_entry(a, &e, &decoded).unwrap();
    runs.into_iter()
        .enumerate()
        .map(|(i, (offset, bytes))| {
            let path = PathBuf::from("pack").join(format!("{i}.bin"));
            let len = u64::try_from(bytes.len()).unwrap();
            host.put(&path, bytes);
            Range {
                file: ARCHIVE.to_owned(),
                offset,
                len,
                raw: true,
                old_sha256: None,
                new_sha256: None,
                file_stock: None,
                data: DataRef {
                    path,
                    offset: 0,
                    len,
                    zlib: false,
                    xor: false,
                },
                table: false,
                aspects: Aspects::ALL,
            }
        })
        .collect()
}

fn car(id: &str, raw: Vec<Range>) -> Car {
    let from = Component::new(Format::RangeDat, PathBuf::from("pack"), id);
    let mut c = Car::new(id, Kind::Replace { stock: id.into() }, Origin::of(&from));
    c.raw = raw;
    c
}

fn folded(host: &Memory, dir: &Path, cars: &[Car]) -> Folded {
    let stock = read::audio::stock(host, dir).unwrap();
    let cache = PathBuf::from("cache");
    let game = Game {
        dir,
        cache: Cache(&cache),
    };
    fold(host, cars, &stock, game)
}

#[test]
fn a_range_in_the_file_is_laid_into_it_and_the_donor_s_copy_gets_it() {
    let host = Memory::new();
    let dir = game(&host);
    let at = HEAD + ENGINE_AT + ix(BYTE_AT);
    let raw = ranges(&host, &dir, (fixture::REL, at));
    let cars = [car("lectro", raw.clone()), car("other", Vec::new())];
    let out = folded(&host, &dir, &cars);
    assert_eq!(out.laid.len(), 1, "{out:?}");
    assert!(out.laid[0].contains("lectro: "), "{out:?}");
    assert!(out.hidden.is_empty(), "{out:?}");
    let edit = Edit {
        object: joaat(fixture::CAR),
        at: BYTE_AT,
        bytes: vec![FLIP],
    };
    assert_eq!(out.edits, BTreeMap::from([(0, vec![edit.clone()])]));
    assert_eq!(out.kept.len(), 1, "{out:?}");
    // the car's own changes are left as they were, and its ranges stay on it
    assert_eq!(
        (cars[0].audio.is_none(), cars[0].raw.len()),
        (true, raw.len())
    );
    let sounds = out.sounds(&cars, true);
    let laid = sounds[0].as_deref().unwrap();
    assert_eq!((laid.objects.len(), &laid.edits[..]), (0, &[edit][..]));
    assert!(sounds[1].is_none() && out.sounds(&cars, false)[0].is_none());

    let stock = read::audio::stock(&host, &dir).unwrap();
    let labels = ["lectro".to_owned(), "other".to_owned()];
    let packs = sources(&sounds, &labels);
    let donors = [Donor {
        model: ADDON,
        donor: fixture::CAR,
    }];
    // the add-on's copy makes a merged file of its own: the ranges go into it
    assert!(out.laid_in(
        &stock,
        &sources(&out.sounds(&cars, false), &labels),
        &donors
    ));
    let m = merge(&stock, &packs, &donors).unwrap();
    assert_eq!(m.copies, 1);
    for name in [fixture::CAR, ADDON] {
        let start = m.settings.by_short()[&joaat(name)];
        assert_eq!(m.settings.data[ix(start + BYTE_AT)], FLIP, "{name}");
    }
}

#[test]
fn of_a_pack_s_change_and_a_range_the_first_in_load_order_is_kept() {
    let host = Memory::new();
    let dir = game(&host);
    let at = HEAD + ENGINE_AT + ix(BYTE_AT);
    let cars = [car("lectro", ranges(&host, &dir, (fixture::REL, at)))];
    let out = folded(&host, &dir, &cars);
    let laid = out.sounds(&cars, true)[0].clone().unwrap().into_owned();
    let whole = Sounds {
        objects: Vec::new(),
        edits: vec![Edit {
            object: joaat(fixture::CAR),
            at: BYTE_AT,
            bytes: vec![OTHER],
        }],
    };
    let stock = read::audio::stock(&host, &dir).unwrap();
    let packs = [
        Source {
            label: "first",
            sounds: &whole,
        },
        Source {
            label: "lectro",
            sounds: &laid,
        },
    ];
    let m = merge(&stock, &packs, &[]).unwrap();
    let start = m.settings.by_short()[&joaat(fixture::CAR)];
    assert_eq!(m.settings.data[ix(start + BYTE_AT)], OTHER);
    assert!(
        m.log.iter().any(|l| l.contains("first and lectro")),
        "{:?}",
        m.log
    );
}

#[test]
fn a_range_elsewhere_in_the_archive_is_left_alone() {
    let host = Memory::new();
    let dir = game(&host);
    let cars = [car("banks", ranges(&host, &dir, (MANIFEST, 0)))];
    let out = folded(&host, &dir, &cars);
    assert_eq!(out, Folded::default());
    assert!(cars[0].audio.is_none() && !cars[0].raw.is_empty());
}

#[test]
fn with_no_merged_file_but_theirs_the_ranges_stay_the_pack_s_own() {
    let host = Memory::new();
    let dir = game(&host);
    let at = HEAD + ENGINE_AT + ix(BYTE_AT);
    let cars = [car("lectro", ranges(&host, &dir, (fixture::REL, at)))];
    let out = folded(&host, &dir, &cars);
    let stock = read::audio::stock(&host, &dir).unwrap();
    let labels = ["lectro".to_owned()];
    let bare = out.sounds(&cars, false);
    assert!(sources(&bare, &labels).is_empty());
    assert!(!out.laid_in(&stock, &sources(&bare, &labels), &[]));
    assert!(
        out.kept[0].contains("lectro: 1 byte range(s) of audio.rpf"),
        "{out:?}"
    );
}
