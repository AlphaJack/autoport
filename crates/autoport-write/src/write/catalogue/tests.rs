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

use vicerpf_core::hash::joaat;

#[cfg(test)]
use super::words::section;
use super::words::{Pooled, pointer, put32, put64, reference};
use super::*;
#[cfg(test)]
use crate::ir::s21::Place;

impl Stock {
    /// A made-up table (a donor `donor1`) as the game's, for other modules' tests.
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
            staged: None,
        }
    }
}

const ROOT_TAG: u32 = 0xD25F_FB01;
const DEPS_TAG: u32 = 0xAFED_70FD;
/// The enum of the model's named field `vehicleClass`: (value, entry name).
const CLASS_ENUM: u32 = 0x00C1_A550;
const CLASSES: [(u32, &str); 2] = [(0, "VC_COMPACT"), (6, "VC_SPORT")];
/// Made-up offsets of the named fields, to show they are found by name.
const CLASS_AT: usize = 300;
const YEAR_AT: usize = 304;
const LAYOUT_AT: usize = 308;
const NAME_AT: usize = 312;
const COLOUR_AT: usize = 100;

/// A schema type: (tag, size, fields as (offset, type, extra)).
type Ty = (u32, u32, Vec<(u32, u32, u32)>);

/// Fields with a name: (row type, name, offset, type, extra); the others are named 0x100.
fn named() -> Vec<(u32, &'static str, u32, u32, u32)> {
    let at = |o: usize| u32::try_from(o).unwrap();
    vec![
        (MODEL.tag, "vehicleClass", at(CLASS_AT), T_ENUM, CLASS_ENUM),
        (MODEL.tag, "year", at(YEAR_AT), T_I32, 0),
        (MODEL.tag, "layout", at(LAYOUT_AT), T_HASH, 0),
        (MODEL.tag, "gameName", at(NAME_AT), T_HASH, 0),
        (APPEARANCE.tag, "colour", at(COLOUR_AT), T_COLOUR, 0),
    ]
}

fn types() -> Vec<Ty> {
    let h = |o| (o, T_HASH, 0);
    let el = (0, T_HASH, 0);
    vec![
        (APPEARANCE.tag, 144, vec![h(8), h(16), h(20)]),
        (
            PRESET.tag,
            240,
            vec![h(8), h(12), h(16), (24, T_HASH64, 0), h(124)],
        ),
        (GROUP.tag, 208, vec![h(8), (24, T_HASH64, 0)]),
        (
            MODEL.tag,
            1152,
            vec![
                (8, T_STRING, 0),
                el,
                (64, T_ARRAY | 1 << 16, 0),
                (80, T_ARRAY | 1 << 16, 0),
                (96, T_ARRAY | 1 << 16, 0),
                (120, T_STRUCT, DEPS_TAG),
                h(172),
            ],
        ),
        (DEPS_TAG, 40, vec![el, (8, T_ARRAY, 0), (24, T_ARRAY, 0)]),
        (ROOT_TAG, 184, vec![(0, T_REF, 0), (40, T_ARRAY, 0)]),
    ]
}

/// A small table like the stock one: a donor `donor1` (2 appearances, 2 presets, one a
/// child of the other) and `other`, the pools in the stock order, `tail` zero bytes at the end.
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "one small made-up table, laid out step by step"
)]
pub fn synthetic(tail: usize) -> Vec<u8> {
    let mut pools: Vec<(u32, Vec<u8>)> = Vec::new();
    let row = |n: usize| vec![0u8; n];
    let id = name_hash("donor1");
    let other = name_hash("other");
    let strings = b"donor1\0other\0".to_vec();
    // key lists: donor1 = [info, hull, handling] [x] ; other = [info]
    let mut keys = Vec::new();
    for s in [
        "donor1/vehicleinfostr",
        "donor1/hullinfo",
        "donor1/handlinginfo",
        "x",
    ] {
        keys.extend(joaat(s).to_le_bytes());
    }
    keys.extend(joaat("other/vehicleinfostr").to_le_bytes());
    let mut app = Vec::new();
    for (k, fam) in [(0xA1, 0xF1), (0xA2, 0xF1), (0xA3, 0xF2)] {
        let mut r = row(144);
        put32(&mut r, 8, k).unwrap();
        put32(&mut r, 16, fam).unwrap();
        // an opaque colour
        r[COLOUR_AT + 3] = 0xFF;
        put32(
            &mut r,
            20,
            joaat(if fam == 0xF1 { "donor1" } else { "other" }),
        )
        .unwrap();
        app.extend(r);
    }
    let mut pre = Vec::new();
    for (k, fam, m, parent) in [
        (0xB1, 0xF1, id, 0),
        (0xB2, 0xF1, id, 0xB1),
        (0xB3, 0xF2, other, 0),
    ] {
        let mut r = row(240);
        put32(&mut r, 8, k).unwrap();
        put32(&mut r, 12, fam).unwrap();
        put32(
            &mut r,
            16,
            joaat(if fam == 0xF1 { "donor1" } else { "other" }),
        )
        .unwrap();
        put64(&mut r, 24, m).unwrap();
        put32(&mut r, 124, parent).unwrap();
        pre.extend(r);
    }
    let mut grp = Vec::new();
    for (fam, m) in [(0xF1, id), (0xF2, other)] {
        let mut r = row(208);
        put32(&mut r, 8, fam).unwrap();
        put64(&mut r, 24, m).unwrap();
        grp.extend(r);
    }
    // pool numbers below: 1 refs, 2 strings, 3 keys, 4 app, 5 pre, 6 grp, 7 model, 8 trailer
    let mut model = Vec::new();
    for (name_off, deps) in [
        (0usize, vec![(64, 0usize, 3u32), (128, 12, 1)]),
        (7, vec![(64, 16, 1)]),
    ] {
        let mut r = row(1152);
        put64(
            &mut r,
            8,
            reference(Pooled {
                pool: 2,
                offset: name_off,
            })
            .unwrap(),
        )
        .unwrap();
        for (f, off, n) in deps {
            put32(&mut r, f, n).unwrap();
            put32(&mut r, f + 4, n).unwrap();
            put64(
                &mut r,
                f + 8,
                reference(Pooled {
                    pool: 3,
                    offset: off,
                })
                .unwrap(),
            )
            .unwrap();
        }
        put32(
            &mut r,
            172,
            joaat(if name_off == 0 { "donor1" } else { "other" }),
        )
        .unwrap();
        // `other`'s seat layout
        if name_off != 0 {
            put32(&mut r, LAYOUT_AT, 0x1A).unwrap();
        }
        model.extend(r);
    }
    let mut refs = Vec::new();
    for (pool, n, stride) in [(4, 3, 144), (5, 3, 240), (6, 2, 208), (7, 2, 1152)] {
        for k in 0..n {
            refs.extend(
                reference(Pooled {
                    pool,
                    offset: k * stride,
                })
                .unwrap()
                .to_le_bytes(),
            );
        }
    }
    pools.push((POOL_REFS, refs));
    pools.push((POOL_STRINGS, strings));
    pools.push((POOL_HASHES, keys));
    pools.push((APPEARANCE.tag, app));
    pools.push((PRESET.tag, pre));
    pools.push((GROUP.tag, grp));
    pools.push((MODEL.tag, model));
    pools.push((0x1234_5678, vec![7u8; 100]));
    // root block (after the directory)
    let nrefs = (3 + 3 + 2 + 2) as u32;
    let mut root = row(184);
    put32(&mut root, 40, nrefs).unwrap();
    put32(&mut root, 44, nrefs).unwrap();
    put64(
        &mut root,
        48,
        reference(Pooled { pool: 1, offset: 0 }).unwrap(),
    )
    .unwrap();

    let mut b = vec![0u8; 0x80];
    b[16..20].copy_from_slice(b"0DRP");
    let mut dir_entries = Vec::new();
    for (tag, data) in &pools {
        b.resize(align16(b.len()), 0);
        dir_entries.push((*tag, data.len(), b.len()));
        b.extend(data);
    }
    b.resize(align16(b.len()), 0);
    let dir = b.len();
    b.resize(dir + 16 * (pools.len() + 1), 0);
    let root_at = b.len();
    b.extend(&root);
    dir_entries.push((ROOT_TAG, root.len(), root_at));
    for (i, (tag, n, at)) in dir_entries.iter().enumerate() {
        put32(&mut b, dir + 16 * i, *tag).unwrap();
        put32(&mut b, dir + 16 * i + 4, *n as u32).unwrap();
        put64(&mut b, dir + 16 * i + 8, pointer(*at).unwrap()).unwrap();
    }
    b.resize(align16(b.len()), 0);
    let types = types();
    let schema = b.len();
    b.resize(schema + 32 * types.len(), 0);
    for (j, (tag, size, fields)) in types.iter().enumerate() {
        let at = b.len();
        let mut fields: Vec<_> = fields.iter().map(|&(o, ty, x)| (0x100, o, ty, x)).collect();
        for (t, name, o, ty, x) in named() {
            if t == *tag {
                fields.push((joaat_exact(name), o, ty, x));
            }
        }
        for (name, o, ty, x) in &fields {
            for v in [*name, *o, *ty, *x] {
                b.extend(v.to_le_bytes());
            }
        }
        let row = schema + 32 * j;
        put32(&mut b, row, *tag).unwrap();
        put64(&mut b, row + 16, pointer(at).unwrap()).unwrap();
        put32(&mut b, row + 24, *size).unwrap();
        b[row + 30..row + 32].copy_from_slice(&(fields.len() as u16).to_le_bytes());
    }
    // one enum: its row, then its entries
    b.resize(align16(b.len()), 0);
    let enums = b.len();
    b.resize(enums + 24, 0);
    let entries = b.len();
    for (v, name) in CLASSES {
        for w in [v, 0, joaat_exact(name), 0] {
            b.extend(w.to_le_bytes());
        }
    }
    put32(&mut b, enums, CLASS_ENUM).unwrap();
    put64(&mut b, enums + 8, pointer(entries).unwrap()).unwrap();
    b[enums + 16..enums + 18].copy_from_slice(&(CLASSES.len() as u16).to_le_bytes());
    put32(
        &mut b,
        32,
        reference(Pooled {
            pool: pools.len() + 1,
            offset: 0,
        })
        .unwrap() as u32,
    )
    .unwrap();
    put64(&mut b, 40, pointer(schema).unwrap()).unwrap();
    put64(&mut b, 48, pointer(enums).unwrap()).unwrap();
    put64(&mut b, 56, pointer(dir).unwrap()).unwrap();
    b[72..74].copy_from_slice(&(types.len() as u16).to_le_bytes());
    b[74..76].copy_from_slice(&1u16.to_le_bytes());
    b[76..78].copy_from_slice(&((pools.len() + 1) as u16).to_le_bytes());
    b.push(1); // a last non-zero byte
    b.resize(align16(b.len()) + tail, 0);
    b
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

/// The test game's table (`crate::fixture`), read from its archive by name: round trip, an
/// add-on of its donor, a vehicle without one refused. The fixture stores the table as a plain
/// file (vicerpf's writer adds no resources), so the loose file is the table itself.
#[test]
fn game_table() {
    let host = crate::files::Memory::new();
    let dir = crate::fixture::game(&host, "catalogue");
    let mut stock = Stock::read(crate::game::Archives::with_exe(
        &host,
        &dir,
        crate::fixture::exe(),
    ))
    .unwrap();
    let t = stock.decoded.clone();
    assert_eq!(t, synthetic(crate::fixture::CATALOGUE_ROOM));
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
    let t = synthetic(crate::fixture::CATALOGUE_ROOM);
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
    use crate::ir::vise::{CloneRow, CloneValue};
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
