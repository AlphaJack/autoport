use autoport_testkit::catalogue::{CLASS_AT, COLOUR_AT, LAYOUT_AT, NAME_AT, YEAR_AT, synthetic};
use vicerpf_core::hash::joaat;

use super::words::{pointer, section};
use super::*;
use autoport_ir::files;
use autoport_ir::game;
use autoport_ir::ir::catalogue::Value;
use autoport_ir::ir::s21::Place;
use autoport_ir::le::{put32, put64};
use autoport_testkit::fixture;

impl Stock {
    /// A made-up table (a donor `donor1`) as the game's, for other modules' tests.
    #[must_use]
    pub fn synthetic(donors: &[(&str, &str)]) -> Self {
        let decoded = synthetic(16384);
        let size = u32::try_from(decoded.len()).unwrap_or(0);
        Self {
            entry: Entry {
                name: name_hash(NAME),
                hash32: None,
                ty: Some(11),
                offset: 0,
                stored: 0,
                size: u64::from(size),
                cipher: None,
                chunks: Vec::new(),
                chunk_fmt: 0,
                digest: None,
                virt: u64::from(size),
                rsc: Some([size, 0]),
            },
            decoded,
            donors: donors
                .iter()
                .map(|(a, d)| ((*a).to_owned(), (*d).to_owned()))
                .collect(),
            handling: BTreeSet::new(),
            sets: BTreeMap::new(),
            covered: BTreeSet::new(),
            staged: BTreeMap::new(),
        }
    }
}

fn add(name: &str, handling: bool) -> AddOn {
    AddOn {
        name: name.into(),
        donor: "donor1".into(),
        handling,
        sets: Vec::new(),
    }
}

/// A key set in a key field.
#[test]
fn sets_a_key() {
    let car = AddOn {
        sets: vec![Set {
            rows: Rows::Model,
            field: "gameName".into(),
            value: Value::Hash(0x00C0_FFEE),
        }],
        ..add("mycar", false)
    };
    let out = extend(&synthetic(8192), &[car]).unwrap();
    let model = vehicle(&out, "mycar").unwrap().model;
    assert_eq!(u32_at(&model, NAME_AT).unwrap(), 0x00C0_FFEE);
}

/// A value set by its field's name, in the copy only; a name or entry the table lacks refused.
#[test]
fn sets_by_field_name() {
    let t = synthetic(8192);
    let class = |entry: &str| Set {
        rows: Rows::Model,
        field: "vehicleClass".into(),
        value: Value::Enum(entry.into()),
    };
    let year = |v| Set {
        rows: Rows::Model,
        field: "year".into(),
        value: Value::I32(v),
    };
    let layout = Set {
        rows: Rows::Model,
        field: "layout".into(),
        value: Value::SameAs("other".into()),
    };
    let paint = Set {
        rows: Rows::Appearances,
        field: "colour".into(),
        value: Value::Rgb([1, 2, 3]),
    };
    let car = AddOn {
        sets: vec![class("VC_SPORT"), year(-1), layout.clone(), paint],
        ..add("mycar", false)
    };
    let out = extend(&t, &[car]).unwrap();
    let model = vehicle(&out, "mycar").unwrap().model;
    assert_eq!(u32_at(&model, CLASS_AT).unwrap(), 6);
    assert_eq!(u32_at(&model, YEAR_AT).unwrap(), u32::MAX);
    assert_eq!(u32_at(&model, LAYOUT_AT).unwrap(), 0x1A);
    for r in vehicle(&out, "mycar").unwrap().appearances {
        assert_eq!(r[COLOUR_AT..COLOUR_AT + 4], [1, 2, 3, 0xFF]);
    }
    let donor = vehicle(&out, "donor1").unwrap().model;
    assert_eq!(u32_at(&donor, CLASS_AT).unwrap(), 0);
    for (set, why) in [
        (class("VC_NONE"), "no single entry"),
        (
            Set {
                value: Value::SameAs("nosuch".into()),
                ..layout
            },
            "no nosuch model",
        ),
        (
            Set {
                field: "year".into(),
                ..class("VC_SPORT")
            },
            "not of the value's type",
        ),
        (
            Set {
                field: "vehicleclass".into(),
                ..class("VC_SPORT")
            },
            "0 model fields",
        ),
        (
            Set {
                rows: Rows::Appearances,
                ..class("VC_SPORT")
            },
            "0 appearance fields",
        ),
    ] {
        let car = AddOn {
            sets: vec![set],
            ..add("mycar", false)
        };
        let e = extend(&t, &[car]).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn no_addons_is_the_same_table() {
    let t = synthetic(4096);
    assert_eq!(extend(&t, &[]).unwrap(), t);
}

#[test]
fn one_addon_cloned() {
    let t = synthetic(8192);
    let out = extend(&t, &[add("mycar", false)]).unwrap();
    assert_eq!(out.len(), t.len());
    let donor = vehicle(&t, "donor1").unwrap();
    assert_eq!(vehicle(&out, "donor1").unwrap(), donor);
    assert_eq!(
        vehicle(&out, "other").unwrap(),
        vehicle(&t, "other").unwrap()
    );
    let car = vehicle(&out, "mycar").unwrap();
    assert!(car.registered);
    assert_eq!(car.appearances.len(), 2);
    assert_eq!(car.presets.len(), 2);
    // new keys, the family linked, the parent preset remapped
    let fam = u32_at(&car.group, 8).unwrap();
    assert_ne!(fam, 0xF1);
    assert!(
        car.appearances
            .iter()
            .all(|r| u32_at(r, 16).unwrap() == fam)
    );
    assert!(car.presets.iter().all(|r| u32_at(r, 12).unwrap() == fam));
    let k1 = u32_at(&car.presets[0], 8).unwrap();
    assert_eq!(k1, joaat("mycar_000000b1"));
    assert_eq!(u32_at(&car.presets[1], 124).unwrap(), k1);
    // only the info key swapped; handling stays the donor's
    assert_eq!(
        car.dependencies,
        [
            joaat("mycar_vehicleinfostr"),
            joaat("donor1/hullinfo"),
            joaat("donor1/handlinginfo"),
            joaat("x")
        ]
    );
    assert_eq!(u32_at(&car.model, 172).unwrap(), joaat("donor1"));
    assert_eq!(u32_at(&car.presets[0], 16).unwrap(), joaat("donor1"));
    // the rows past the copied fields are the donor's
    assert_eq!(car.model[176..], donor.model[176..]);
}

#[test]
fn handling_linked_on_request() {
    let out = extend(&synthetic(8192), &[add("mycar", true)]).unwrap();
    let car = vehicle(&out, "mycar").unwrap();
    assert_eq!(car.dependencies[2], joaat("mycar_handlinginfo"));
    assert_eq!(u32_at(&car.model, 172).unwrap(), joaat("mycar"));
    assert!(
        car.appearances
            .iter()
            .all(|r| u32_at(r, 20).unwrap() == joaat("mycar"))
    );
}

#[test]
fn two_addons_and_refusals() {
    let t = synthetic(16384);
    let out = extend(&t, &[add("cara", false), add("carb", true)]).unwrap();
    assert!(vehicle(&out, "cara").unwrap().registered);
    assert!(vehicle(&out, "carb").unwrap().registered);
    for (a, why) in [
        (add("cara", false), "twice"),
        (add("Bad", false), "valid"),
        (add("other", false), "already"),
        (
            AddOn {
                donor: "nosuch".into(),
                ..add("carc", false)
            },
            "donor",
        ),
    ] {
        let list = if why == "twice" {
            vec![a.clone(), a]
        } else {
            vec![a]
        };
        let e = extend(&t, &list).unwrap_err().to_string();
        assert!(e.contains(why), "{e}");
    }
}

#[test]
fn pools_move_to_the_tail_or_refuse() {
    // no tail room: the area alone cannot take the rows
    let e = extend(&synthetic(0), &[add("mycar", false)])
        .unwrap_err()
        .to_string();
    assert!(e.contains("fit"), "{e}");
    let t = synthetic(4096);
    let out = extend(&t, &[add("mycar", false)]).unwrap();
    assert!(vehicle(&out, "mycar").unwrap().registered);
    // the last pools now sit past the old end of the data, the others where they were
    let (old, new) = (Table::parse(&t).unwrap(), Table::parse(&out).unwrap());
    let trailer = old
        .blocks
        .iter()
        .position(|b| b.tag == 0x1234_5678)
        .unwrap();
    assert!(new.blocks[trailer].at >= old.tail);
    assert_eq!(new.blocks[0].at, old.blocks[0].at);
    assert_eq!(new.blocks[trailer].size, 100);
}

#[test]
fn other_layouts_refused() {
    let t = synthetic(4096);
    let mut corrupt = t.clone();
    corrupt[16] = b'X';
    assert!(extend(&corrupt, &[]).is_err());
    // a row size the schema does not agree with
    let schema = section(u64_at(&t, 40).unwrap()).unwrap();
    let mut corrupt = t.clone();
    put32(&mut corrupt, schema + 24, 140).unwrap();
    assert!(
        extend(&corrupt, &[])
            .unwrap_err()
            .to_string()
            .contains("another game version")
    );
    // a field of another type
    let mut corrupt = t.clone();
    let fields = section(u64_at(&t, schema + 16).unwrap()).unwrap();
    put32(&mut corrupt, fields + 8, T_HASH64).unwrap();
    assert!(extend(&corrupt, &[]).is_err());
    // pools that do not follow each other
    let dir = section(u64_at(&t, 56).unwrap()).unwrap();
    let mut corrupt = t.clone();
    let at = section(u64_at(&t, dir + 16 + 8).unwrap()).unwrap();
    put64(&mut corrupt, dir + 16 + 8, pointer(at + 32).unwrap()).unwrap();
    assert!(
        extend(&corrupt, &[])
            .unwrap_err()
            .to_string()
            .contains("follow")
    );
}

/// The test game's table (`autoport_testkit::fixture`), read from its archive by name: round trip, an
/// add-on of its donor, a vehicle without one refused. The fixture stores the table as a plain
/// file (vicerpf's writer adds no resources), so the loose file is the table itself.
#[test]
fn game_table() {
    let host = files::Memory::new();
    let dir = fixture::game(&host, "catalogue").unwrap();
    let mut stock = Stock::read(game::Archives::with_exe(&host, &dir, fixture::exe())).unwrap();
    let t = stock.decoded.clone();
    assert_eq!(t, synthetic(fixture::CATALOGUE_ROOM));
    assert_eq!(extend(&t, &[]).unwrap(), t);
    stock.donors.insert("alphatest".into(), "donor1".into());
    let built = stock.build(&["alphatest".into(), "nodonor".into()]);
    assert_eq!(built.added, ["alphatest"]);
    assert_eq!(built.refused.len(), 1);
    let file = built.file.unwrap();
    assert_eq!(file.len(), t.len());
    assert!(vehicle(&file, "alphatest").unwrap().registered);
}

/// An add-on with a handling row of its own gets its `handlinginfo` and handling id linked.
#[test]
fn build_links_handling_of_add_ons_that_have_a_row() {
    let mut stock = Stock::synthetic(&[("withrow", "donor1"), ("norow", "donor1")]);
    stock.handling.insert("withrow".into());
    let built = stock.build(&["withrow".into(), "norow".into()]);
    let table = built.file.unwrap();
    // past the loose file's `RSC8` header
    let table = &table[16..];
    let deps = |v: &str| vehicle(table, v).unwrap().dependencies;
    assert!(deps("withrow").contains(&joaat("withrow_handlinginfo")));
    assert!(deps("norow").contains(&joaat("donor1/handlinginfo")));
}

/// Past the table's room (no room in place for their rows), add-ons still go in as a register
/// fragment: a block per pool with new rows, a record per row, a fix-up per reference to new
/// bytes, each inside its block.
#[test]
fn many_add_ons_past_the_room_make_a_fragment() {
    let t = synthetic(fixture::CATALOGUE_ROOM);
    let many: Vec<AddOn> = (0..40).map(|k| add(&format!("addon{k}"), false)).collect();
    assert!(matches!(extend(&t, &many), Err(Error::NoFit)));
    let frag = fragment(&t, &many).unwrap();
    let blocks = frag.blocks.len();
    // strings, key lists, appearances, presets, groups, models
    assert_eq!(blocks, 6);
    // each: two appearances, two presets, a group and a model
    assert_eq!(frag.records.len(), 40 * 6);
    // each model: two key lists and its name
    assert_eq!(frag.fixes.len(), 40 * 3);
    let data: Vec<(u32, Vec<u8>)> = (frag.blocks.iter())
        .map(|b| (b.kind, b.bytes.clone()))
        .collect();
    let tags: Vec<u32> = data.iter().map(|d| d.0).collect();
    assert_eq!(
        tags,
        [
            POOL_STRINGS,
            POOL_HASHES,
            APPEARANCE.tag,
            PRESET.tag,
            GROUP.tag,
            MODEL.tag
        ]
    );
    let pair = |p: &Place| {
        (
            usize_of(p.block.into()).unwrap(),
            usize_of(p.at.into()).unwrap(),
        )
    };
    for (k, p) in frag.records.iter().enumerate() {
        let (block, offset) = pair(p);
        assert!(offset < data[block].1.len(), "record {k}");
    }
    for (k, p) in frag.fixes.iter().enumerate() {
        let (block, offset) = pair(p);
        let value = u64_at(&data[block].1, offset).unwrap();
        let to = usize_of(value & REF_POOL).unwrap();
        assert!((1..=blocks).contains(&to), "fix-up {k}");
        assert!(usize_of(value >> REF_OFFSET_SHIFT).unwrap() < data[to - 1].1.len());
    }
    // the first model's name is the first add-on's, in the strings block
    let model = &data[5].1[..1152];
    let name = u64_at(model, MODEL_NAME).unwrap();
    assert_eq!(name & REF_POOL, 1);
    let at = usize_of(name >> REF_OFFSET_SHIFT).unwrap();
    assert_eq!(&data[0].1[at..at + 7], b"addon0\0");
    // a fragment of the table with no rows: none of the room needed, and the table unchanged
    assert_eq!(fragment(&t, &[]).unwrap(), Fragment::default());
}

/// The add-ons' rows as a fragment from [`Stock`]: the same add-ons and refusals as the table.
#[test]
fn stock_makes_a_fragment() {
    let stock = Stock::synthetic(&[("mycar", "donor1")]);
    let built = stock.fragment(&["mycar".into(), "nodonor".into()]);
    assert_eq!(built.added, ["mycar"]);
    assert_eq!(built.refused.len(), 1);
    assert_ne!(built.file.unwrap().records, []);
}

/// A donor with two groups (a police and a civilian look): the one whose family is whole, its own.
#[test]
fn a_donor_with_two_groups_takes_its_whole_family() {
    let mut b = synthetic(16384);
    let (other, id) = (
        name_hash("other").to_le_bytes(),
        name_hash("donor1").to_le_bytes(),
    );
    // `other`'s group now names donor1: its family's presets still name `other`
    let at = (0..b.len() - 32)
        .find(|&i| b[i + 8..i + 12] == 0xF2u32.to_le_bytes() && b[i + 24..i + 32] == other)
        .unwrap();
    b[at + 24..at + 32].copy_from_slice(&id);
    let t = Table::parse(&b).unwrap();
    let (v, _) = vehicles::find_vehicle(&t, "donor1").unwrap();
    assert_eq!(u32_at(&v.group, KEY).unwrap(), 0xF1);
}

/// A key field of every model definition of a resource set by its name; a field of another type,
/// or a file that is no PSO resource, refused.
#[test]
fn sets_a_key_in_every_model_definition() {
    let mut t = synthetic(0);
    assert_eq!(set_model_hash(&mut t, "gameName", 0x00C0_FFEE).unwrap(), 2);
    for car in ["donor1", "other"] {
        let model = vehicle(&t, car).unwrap().model;
        assert_eq!(u32_at(&model, NAME_AT).unwrap(), 0x00C0_FFEE);
    }
    assert!(set_model_hash(&mut t, "year", 1).is_err());
    assert!(set_model_hash(&mut t, "audioNameHash", 1).is_err());
    assert!(set_model_hash(&mut [0u8; 64], "gameName", 1).is_err());
}

/// A car's own model record takes its values by the table's names; a record cut short is refused.
#[test]
fn sets_values_in_a_model_record_of_another_file() {
    let t = synthetic(8192);
    let sets = [
        Set {
            rows: Rows::Model,
            field: "vehicleClass".into(),
            value: Value::Enum("VC_SPORT".into()),
        },
        Set {
            rows: Rows::Appearances,
            field: "colour".into(),
            value: Value::Rgb([1, 2, 3]),
        },
    ];
    let mut file = vec![0xAB; MODEL.size + 16];
    set_model(&t, &sets, &mut file[16..]).unwrap();
    assert_eq!(u32_at(&file, 16 + CLASS_AT).unwrap(), 6);
    assert_eq!(file[..16], [0xAB; 16]);
    assert_eq!(file[16 + COLOUR_AT], 0xAB);
    let mut short = vec![0; MODEL.size - 1];
    let e = set_model(&t, &sets, &mut short).unwrap_err();
    assert!(matches!(e, Error::RowSize { .. }), "{e}");
}

/// A key field named as vicerpf writes one whose name is not known (`_0x` and its hash) is found
/// by that hash; a car's own record takes model-row keys, read back by the same name.
#[test]
fn a_field_by_its_hash_in_a_car_s_own_record() {
    let t = synthetic(0);
    let field = format!("_0x{:08X}", joaat_exact("layout"));
    // `donor1`'s and `other`'s
    assert_eq!(own_hashes(&t, &field).unwrap(), [0, 0x1A]);
    let set = |value| Set {
        rows: Rows::Model,
        field: field.clone(),
        value,
    };
    let out = set_own(&t, &[set(Value::Hash(0x92FF_53C0))]).unwrap();
    assert_eq!(own_hashes(&out, &field).unwrap(), [0x92FF_53C0; 2]);
    assert_eq!(own_hashes(&out, "layout").unwrap(), [0x92FF_53C0; 2]);
    let model = vehicle(&out, "donor1").unwrap().model;
    assert_eq!(u32_at(&model, LAYOUT_AT).unwrap(), 0x92FF_53C0);
    assert!(matches!(
        set_own(&t, &[set(Value::I32(1))]),
        Err(Error::FieldKind { .. })
    ));
    let other = Set {
        field: "_0xZZZZZZZZ".into(),
        ..set(Value::Hash(1))
    };
    assert!(matches!(
        set_own(&t, &[other]),
        Err(Error::NamedField { .. })
    ));
}

/// Add-ons whose rows vise-vfs's clone gives as the fragment has them are clone rows; the others,
/// with why, keep their rows in the fragment.
#[test]
fn clone_rows_of_the_add_ons_a_clone_gives_their_rows() {
    use autoport_ir::ir::vise::{CloneRow, CloneValue};
    let names = [
        "mycar",
        "plain",
        "own_handling",
        "laid_out",
        "name_of_16_chars",
        "shared",
    ];
    let mut stock = Stock::synthetic(&names.map(|n| (n, "donor1")));
    let set = |rows, field: &str, value| Set {
        rows,
        field: field.into(),
        value,
    };
    stock.sets.insert(
        "mycar".into(),
        vec![
            set(Rows::Model, "vehicleClass", Value::Enum("VC_SPORT".into())),
            set(Rows::Model, "year", Value::I32(-1)),
            set(Rows::Model, "gameName", Value::Hash(0xABCD)),
            set(Rows::Appearances, "colour", Value::Rgb([1, 2, 3])),
        ],
    );
    stock.handling.insert("own_handling".into());
    // another model's value: read from the table, given as it is
    stock.sets.insert(
        "laid_out".into(),
        vec![set(Rows::Model, "layout", Value::SameAs("other".into()))],
    );
    stock.covered.insert("shared".into());
    let all: Vec<String> = names.map(str::to_owned).to_vec();
    let cloned = stock.clones(&all);
    let row = |to: &str, set: Vec<(String, CloneValue)>, sheets: Vec<&'static str>| CloneRow {
        from: "donor1".into(),
        to: to.into(),
        set,
        sheets,
    };
    assert_eq!(
        cloned.rows,
        [
            row(
                "mycar",
                vec![
                    ("vehicleClass".into(), CloneValue::Name("VC_SPORT".into())),
                    ("year".into(), CloneValue::Number(-1)),
                    ("gameName".into(), CloneValue::Name("0x0000abcd".into())),
                    ("colour".into(), CloneValue::Rgb([1, 2, 3])),
                ],
                vec!["vehicleinfostr"],
            ),
            row("plain", Vec::new(), vec!["vehicleinfostr"]),
            row(
                "own_handling",
                Vec::new(),
                vec!["vehicleinfostr", "handlinginfo"]
            ),
            row(
                "laid_out",
                vec![("layout".into(), CloneValue::Name("0x0000001a".into()))],
                vec!["vehicleinfostr"],
            ),
        ]
    );
    let kept: Vec<(&str, String)> = cloned
        .kept
        .iter()
        .map(|(car, why)| (car.as_str(), why.to_string()))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].0 == "name_of_16_chars" && kept[0].1.contains("15 lowercase"),
        "{kept:?}"
    );
}

/// A value of a model the table does not have keeps the add-on in the fragment.
#[test]
fn a_value_of_no_model_is_no_clone() {
    let mut stock = Stock::synthetic(&[("no_such_model", "donor1")]);
    stock.sets.insert(
        "no_such_model".into(),
        vec![Set {
            rows: Rows::Model,
            field: "layout".into(),
            value: Value::SameAs("nosuch".into()),
        }],
    );
    let cloned = stock.clones(&["no_such_model".to_owned()]);
    assert_eq!(cloned.rows, Vec::new());
    let [(car, why)] = &cloned.kept[..] else {
        panic!("{:?}", cloned.kept);
    };
    assert!(
        car == "no_such_model" && why.to_string().contains("nosuch"),
        "{why}"
    );
}

mod body;
