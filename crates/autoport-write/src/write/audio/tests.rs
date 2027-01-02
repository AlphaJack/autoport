//! A made-up `game_common.dat581.rel` (two engines, a key list of each width, a name table, a
//! group place each) read, written, diffed and merged.

use std::path::PathBuf;

use super::*;
use crate::write::package::OVERRIDES;
use autoport_ir::audio::{GAME_OBJECTS, ITEMS, LIST_HEAD, read};
use autoport_ir::files::Memory;
use autoport_ir::ir;
use autoport_ir::ir::Format;
use autoport_ir::ir::Kind;
use autoport_ir::ir::{Asset, Car};
use autoport_read::model::Component;
use autoport_read::read::audio::{Pair, Unread, diff, fill};
use autoport_read::read::cars::OriginOf;

const FILL: u8 = 0x11;
const SOUND: Name = Name {
    hash: 0x1234_5678,
    flags: 2,
};
const NEW_NAME: Name = Name {
    hash: 0xCAFE_F00D,
    flags: 1,
};
/// An engine: its type, a group's number at +4, a name's index at +8, its own bytes from +12.
const ENGINE_LEN: usize = 16;
const GROUP_AT: u32 = 4;
const NAME_AT: u32 = 8;
const BYTE_AT: u32 = 12;
const SHORT_LIST: &str = "engines";
const LONG_LIST: &str = "engines_by_name";

fn engine(index: u32) -> Vec<u8> {
    let mut b = vec![FILL; ENGINE_LEN];
    b[0] = ENGINE;
    b[4..8].copy_from_slice(&0u32.to_le_bytes());
    b[8..12].copy_from_slice(&index.to_le_bytes());
    b
}

fn words(w: &[u32]) -> Vec<u8> {
    w.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// The made-up game's file: `jugular` and `futo`, a list of both by 32-bit name (with the two
/// words some lists end with) and one by 64-bit name (the last object, without them).
fn game() -> Settings {
    let cars = ["jugular", "futo"];
    let mut data = ITEMS.to_le_bytes().to_vec();
    let mut at = Vec::new();
    for _ in cars {
        at.push(u32::try_from(data.len()).unwrap());
        data.extend(engine(0));
    }
    let mut short: Vec<(u32, u32)> = cars.iter().zip(&at).map(|(c, a)| (joaat(c), *a)).collect();
    short.sort_unstable();
    let mut long: Vec<(u64, u32)> = cars
        .iter()
        .zip(&at)
        .map(|(c, a)| (name_hash(c), *a))
        .collect();
    long.sort_unstable();
    let short_list = u32::try_from(data.len()).unwrap();
    data.extend(words(&[LIST_HEAD, 2]));
    for (k, a) in &short {
        data.extend(words(&[*k, *a]));
    }
    data.extend(words(&[0, 1]));
    let long_list = u32::try_from(data.len()).unwrap();
    data.extend(words(&[LIST_HEAD, 2]));
    for (k, a) in &long {
        data.extend(k.to_le_bytes());
        data.extend(a.to_le_bytes());
    }
    let objects = [
        ("jugular", at[0]),
        ("futo", at[1]),
        (SHORT_LIST, short_list),
        (LONG_LIST, long_list),
    ];
    let mut index: Vec<Key<u32>> = (objects.iter())
        .map(|(n, a)| Key {
            key: joaat(n),
            at: *a,
        })
        .collect();
    index.sort_by_key(|k| audio::order(k.key));
    let mut index64: Vec<Key<u64>> = (objects.iter())
        .map(|(n, a)| Key {
            key: name_hash(n),
            at: *a,
        })
        .collect();
    index64.sort_by_key(|k| audio::order(k.key));
    Settings {
        kind: GAME_OBJECTS,
        data,
        groups: words(&[1, 0, 1, 0xAABB_CCDD]),
        unread: vec![0; 4],
        short: index,
        long: index64,
        places: [
            Vec::new(),
            Vec::new(),
            at.iter().map(|a| a + GROUP_AT + PLACE).collect(),
        ],
        names: vec![SOUND],
        named: at.iter().map(|a| a + NAME_AT + PLACE).collect(),
    }
}

/// A pack's own engine `name`, in both lists, naming a name the game's table has not.
fn own(name: &str) -> Object {
    Object {
        short: joaat(name),
        long: name_hash(name),
        bytes: engine(1),
        places: [Vec::new(), Vec::new(), vec![GROUP_AT]],
        named: vec![NameUse {
            at: NAME_AT,
            name: NEW_NAME,
        }],
        lists: lists(),
    }
}

/// Both lists, by key.
fn lists() -> Vec<u32> {
    let mut l = vec![joaat(SHORT_LIST), joaat(LONG_LIST)];
    l.sort_unstable();
    l
}

fn change_of(object: &str, byte: u8) -> Edit {
    Edit {
        object: joaat(object),
        at: BYTE_AT,
        bytes: vec![byte],
    }
}

fn merged(packs: &[(&str, &Sounds)], donors: &[Donor<'_>]) -> Merged {
    let sources: Vec<Source<'_>> = packs
        .iter()
        .map(|(label, sounds)| Source { label, sounds })
        .collect();
    merge(&game(), &sources, donors).unwrap()
}

/// The object named `name`'s bytes.
fn object_of<'a>(s: &'a Settings, name: &str) -> &'a [u8] {
    let at = s.short.iter().find(|k| k.key == joaat(name)).unwrap().at;
    let end = s.extents()[&at];
    &s.data[ix(at)..ix(end)]
}

/// The records of the list `name`, by offset.
fn records(s: &Settings, name: &str) -> KeyList {
    let (short, long) = (s.short_at(), s.long_at());
    KeyList::read(
        object_of(s, name),
        Index {
            short: &short,
            long: &long,
        },
    )
    .unwrap()
}

#[test]
fn the_game_s_file_reads_and_writes_back_byte_for_byte() {
    let g = game();
    let bytes = g.write().unwrap();
    let again = read(&bytes).unwrap();
    assert_eq!(again, g);
    assert_eq!(again.write().unwrap(), bytes);
    for n in 0..bytes.len() {
        assert!(read(&bytes[..n]).is_err(), "cut at {n}");
    }
    let mut longer = bytes;
    longer.push(0);
    assert_eq!(read(&longer), Err(audio::Error::After(1)));
    // both lists read, the 32-bit one with its two words after the records
    let list = records(&g, SHORT_LIST);
    assert_eq!((list.offsets().len(), list.tail.len()), (2, 8));
    assert!(matches!(records(&g, LONG_LIST).keys, Keys::Long(_)));
    // nothing to merge: the game's file
    let m = merged(&[], &[]);
    assert_eq!((m.settings, m.log, m.copies), (g, Vec::new(), 0));
}

#[test]
fn a_donor_s_engine_is_copied_under_the_model_s_names() {
    let donors = [
        Donor {
            model: "G468",
            donor: "Jugular",
        },
        Donor {
            model: "futo",
            donor: "jugular",
        },
        Donor {
            model: "s65",
            donor: "schafter3",
        },
    ];
    let m = merged(&[], &donors);
    assert_eq!(m.copies, 1);
    // the hook leaves both alone: one has the donor's copy, the other its own
    assert_eq!(m.covered, ["g468", "futo"]);
    assert_eq!(
        m.log,
        [
            format!("futo: plays its own engine sound, from {SHOWN}"),
            format!(
                "s65: no engine sound of schafter3 added; {SHOWN} has no engine object of that name"
            ),
        ]
    );
    let s = &m.settings;
    let g = game();
    assert_eq!(object_of(s, "g468"), object_of(&g, "jugular"));
    let at = s.short.iter().find(|k| k.key == joaat("g468")).unwrap().at;
    assert!(s.long.contains(&Key {
        key: name_hash("g468"),
        at
    }));
    // its group's and name's places, as the donor's
    assert!(s.places[2].contains(&(at + GROUP_AT + PLACE)));
    assert!(s.named.contains(&(at + NAME_AT + PLACE)));
    assert_eq!(s.names, g.names);
    // in both lists, which moved past the data's end with their tails
    for list in [SHORT_LIST, LONG_LIST] {
        assert!(records(s, list).offsets().contains(&at), "{list}");
        assert_eq!(records(s, list).tail, records(&g, list).tail);
    }
    let again = read(&s.write().unwrap()).unwrap();
    assert_eq!(&again, s);
    // read back as a pack's file: one object of its own
    let back = diff(Pair {
        stock: &g,
        pack: &again,
    })
    .unwrap();
    assert_eq!(back.objects.len(), 1);
    assert_eq!(back.objects[0].lists, lists());
}

#[test]
fn two_packs_that_extend_the_same_lists_are_both_kept() {
    let a = Sounds {
        objects: vec![own("alpha")],
        edits: vec![change_of("jugular", 7)],
    };
    let b = Sounds {
        objects: vec![own("beta")],
        edits: vec![change_of("futo", 9)],
    };
    // each pack's file, read back as what it changes
    for pack in [&a, &b] {
        let file = merged(&[("p", pack)], &[]).settings;
        let back = diff(Pair {
            stock: &game(),
            pack: &file,
        })
        .unwrap();
        assert_eq!(&back, pack);
    }
    let m = merged(&[("a", &a), ("b", &b), ("a again", &a)], &[]);
    assert_eq!(
        m.log,
        [format!(
            "a again: 1 of its objects in {SHOWN} added once, as another pack adds them too"
        )]
    );
    let s = &m.settings;
    for list in [SHORT_LIST, LONG_LIST] {
        let at = |n: &str| s.short.iter().find(|k| k.key == joaat(n)).unwrap().at;
        let has = records(s, list).offsets();
        assert!(
            ["jugular", "futo", "alpha", "beta"]
                .iter()
                .all(|n| has.contains(&at(n))),
            "{list}"
        );
        assert_eq!(has.len(), 4);
    }
    // both changes in place, and the new name once in the table
    assert_eq!(object_of(s, "jugular")[ix(BYTE_AT)], 7);
    assert_eq!(object_of(s, "futo")[ix(BYTE_AT)], 9);
    assert_eq!(s.names, [SOUND, NEW_NAME]);
    let back = diff(Pair {
        stock: &game(),
        pack: s,
    })
    .unwrap();
    assert_eq!(back.objects, [own("alpha"), own("beta")]);
}

#[test]
fn of_two_packs_that_disagree_the_first_is_kept() {
    let mut other = own("alpha");
    other.bytes[ix(BYTE_AT)] = 0x22;
    let first = Sounds {
        objects: vec![own("alpha")],
        edits: vec![change_of("jugular", 7)],
    };
    let second = Sounds {
        objects: vec![other],
        edits: vec![change_of("jugular", 8), change_of("nosuchcar", 1)],
    };
    let m = merged(&[("first", &first), ("second", &second)], &[]);
    assert_eq!(
        m.log,
        [
            format!(
                "{SHOWN}: first and second both change object {:08x} at +0xc; first's kept",
                joaat("jugular")
            ),
            format!(
                "second: its change of object {:08x} in {SHOWN} left out; the game's file has no such object or place",
                joaat("nosuchcar")
            ),
            format!(
                "{SHOWN}: first and second both add object {:08x}; first's kept",
                joaat("alpha")
            ),
        ]
    );
    assert_eq!(object_of(&m.settings, "jugular")[ix(BYTE_AT)], 7);
    assert_eq!(
        object_of(&m.settings, "alpha"),
        own("alpha").bytes.as_slice()
    );
}

#[test]
fn the_indexes_stay_sorted_by_the_key_s_low_byte() {
    let names: Vec<String> = (0..40).map(|i| format!("car{i}")).collect();
    let donors: Vec<Donor<'_>> = names
        .iter()
        .map(|model| Donor {
            model,
            donor: "futo",
        })
        .collect();
    let s = merged(&[], &donors).settings;
    assert_eq!(s.short.len(), 44);
    let short: Vec<(u64, u64)> = s.short.iter().map(|k| audio::order(k.key)).collect();
    let long: Vec<(u64, u64)> = s.long.iter().map(|k| audio::order(k.key)).collect();
    assert!(short.is_sorted() && long.is_sorted());
    // the low byte first: not the keys' own order
    assert!(!s.short.iter().map(|k| k.key).is_sorted());
    // the lists by key
    let list = records(&s, SHORT_LIST);
    let Keys::Short(keys) = &list.keys else {
        panic!("a 32-bit list")
    };
    assert!(keys.iter().map(|k| k.key).is_sorted());
    assert_eq!(keys.len(), 42);
}

#[test]
fn a_pack_file_that_is_not_the_game_s_with_more_is_refused() {
    let g = game();
    let refused = |change: &dyn Fn(&mut Settings)| {
        let mut p = g.clone();
        change(&mut p);
        diff(Pair {
            stock: &g,
            pack: &p,
        })
        .unwrap_err()
    };
    let jugular = g
        .short
        .iter()
        .find(|k| k.key == joaat("jugular"))
        .unwrap()
        .at;
    assert_eq!(
        refused(&|p| p.data[ix(jugular + NAME_AT)] = 5),
        Unread::Place(joaat("jugular"))
    );
    assert_eq!(
        refused(&|p| p.short.retain(|k| k.key != joaat("futo"))),
        Unread::Gone(joaat("futo"))
    );
    assert_eq!(refused(&|p| p.names.clear()), Unread::Shared);
    assert_eq!(refused(&|p| p.data[1] = 0), Unread::Head);
    let moved = |p: &mut Settings| {
        let at = p.end();
        p.data.extend(engine(0));
        p.short
            .iter_mut()
            .filter(|k| k.at == jugular)
            .for_each(|k| k.at = at);
    };
    assert_eq!(refused(&moved), Unread::Moved(joaat("jugular")));
}

#[test]
fn a_car_s_whole_file_goes_on_it_as_changes() {
    let host = Memory::new();
    let g = game();
    let sounds = Sounds {
        objects: vec![own("alpha")],
        edits: Vec::new(),
    };
    // its change in place is the game's it was made over: left out
    let made = Sounds {
        edits: vec![change_of("jugular", 7)],
        ..sounds.clone()
    };
    let whole = PathBuf::from("pack").join("whole.rel");
    host.put(
        &whole,
        merged(&[("p", &made)], &[]).settings.write().unwrap(),
    );
    let garbled = PathBuf::from("pack").join("garbled.rel");
    host.put(&garbled, b"not audio settings".to_vec());
    let car = |id: &str, path: &PathBuf| {
        let from = Component::new(Format::RangeDat, PathBuf::from("pack"), id);
        let mut c = Car::new(id, Kind::AddOn { donor: None }, ir::Origin::of(&from));
        c.assets.push(ir::Named {
            name: format!("{OVERRIDES}/{FILE}"),
            asset: Asset::File {
                path: path.clone(),
                offset: 0,
                len: 0,
            },
        });
        c
    };
    let mut cars = [car("a", &whole), car("b", &whole), car("c", &garbled)];
    let log = fill(&host, &mut cars, &g, &format!("{OVERRIDES}/{FILE}"));
    assert_eq!(cars[0].audio.as_ref(), Some(&sounds));
    assert_eq!(cars[1].audio.as_ref(), Some(&sounds));
    assert!(cars[0].assets.is_empty() && cars[1].assets.is_empty());
    assert_eq!((cars[2].audio.as_ref(), cars[2].assets.len()), (None, 1));
    assert_eq!(log.len(), 2);
    assert!(log[0].contains("1 change(s) in place"), "{log:?}");
    assert!(log[1].contains("stays whole"), "{log:?}");
}
