//! Synthetic resources laid out as the game's presets file and a car's lights: no game bytes.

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

#[cfg(test)]
use super::layout::{ACROSS, ALONG, NAME, half, whole};
use super::layout::{EXTENSIONS, FLAGS, GROUP_TAG, HAZE, LIGHT_TAG, LUMENS, NAME64, REACH};
use super::pso::{T_ARRAY, T_GUID, T_LIST, T_REF, T_STRUCT, T_U64};
use super::*;
use crate::ir::lamps::{Size, Smoke};

/// A schema type: its tag, size and fields (name, offset, type word, extra).
struct Type {
    tag: u32,
    size: usize,
    fields: Vec<(u32, u32, u32, u32)>,
}

/// An element field of an array (its type word names it by number).
const ELEMENT: u32 = 0x100;

fn le(b: &mut Vec<u8>, at: usize, v: &[u8]) {
    if b.len() < at + v.len() {
        b.resize(at + v.len(), 0);
    }
    b[at..at + v.len()].copy_from_slice(v);
}

fn ptr(at: usize) -> [u8; 8] {
    (0x5000_0000 + u64::try_from(at).unwrap()).to_le_bytes()
}

/// A resource as the game's: header, pools, directory, schema.
fn resource(types: &[Type], pools: &[(u32, Vec<u8>)], root: u64) -> Vec<u8> {
    let mut b = vec![0u8; 0x60];
    le(&mut b, 0x10, b"0DRP\x7a");
    le(&mut b, 0x20, &root.to_le_bytes());
    let mut dir = Vec::new();
    for (tag, bytes) in pools {
        b.resize(b.len().next_multiple_of(16), 0);
        dir.push((*tag, bytes.len(), b.len()));
        b.extend_from_slice(bytes);
    }
    b.resize(b.len().next_multiple_of(16), 0);
    let d = b.len();
    for (tag, size, at) in &dir {
        b.extend(tag.to_le_bytes());
        b.extend(u32::try_from(*size).unwrap().to_le_bytes());
        b.extend(ptr(*at));
    }
    let schema = b.len();
    let mut fields = schema + 32 * types.len();
    for t in types {
        let row = b.len();
        le(&mut b, row, &t.tag.to_le_bytes());
        le(&mut b, row + 16, &ptr(fields));
        le(
            &mut b,
            row + 24,
            &u32::try_from(t.size).unwrap().to_le_bytes(),
        );
        le(
            &mut b,
            row + 30,
            &u16::try_from(t.fields.len()).unwrap().to_le_bytes(),
        );
        fields += 16 * t.fields.len();
    }
    for t in types {
        for &(name, off, ty, extra) in &t.fields {
            b.extend(name.to_le_bytes());
            b.extend(off.to_le_bytes());
            b.extend(ty.to_le_bytes());
            b.extend(extra.to_le_bytes());
        }
    }
    le(&mut b, 0x28, &ptr(schema));
    le(&mut b, 0x30, &ptr(schema));
    le(&mut b, 0x38, &ptr(d));
    le(
        &mut b,
        0x48,
        &u16::try_from(types.len()).unwrap().to_le_bytes(),
    );
    le(
        &mut b,
        0x4C,
        &u16::try_from(pools.len()).unwrap().to_le_bytes(),
    );
    le(&mut b, 0x4E, &1u16.to_le_bytes());
    b
}

fn r(pool: u64, offset: u64) -> u64 {
    (offset << 20) | pool
}

fn types(light_size: usize) -> Vec<Type> {
    let light = LIGHT
        .fields
        .iter()
        .map(|w| (w.name, u32::try_from(w.offset).unwrap(), w.code, 0))
        .collect();
    vec![
        Type {
            tag: ROOT.tag,
            size: 0x50,
            fields: vec![(ELEMENT, 0, T_REF, 0), (0x018A_3B1B, 0x18, T_LIST, 0)],
        },
        Type {
            tag: ARCHETYPE.tag,
            size: 0xB8,
            fields: vec![
                (ELEMENT, 0, T_REF, 0),
                (0x8BFB_6095, 0x08, T_HASH64, 0),
                (0xE6E1_7F14, 0x78, T_HASH, 0),
                (0xF17E_7F28, 0x90, T_LIST, 0),
                (0x9A7B_6E6D, 0xA0, T_GUID, 0),
                (0x1B60_404D, 0xA8, T_U64, 0),
            ],
        },
        Type {
            tag: LIGHTS.tag,
            size: 0x40,
            fields: vec![
                (ELEMENT, 0, T_STRUCT, GROUP_TAG),
                (0x1057_9DF2, 0x20, T_ARRAY, 0),
            ],
        },
        Type {
            tag: GROUP_TAG,
            size: 0x18,
            fields: vec![
                (0xE6E1_7F14, 0, T_HASH, 0),
                (ELEMENT, 0, T_STRUCT, LIGHT_TAG),
                (0x1057_9DF2, 8, T_ARRAY | (1 << 16), 0),
            ],
        },
        Type {
            tag: LIGHT_TAG,
            size: light_size,
            fields: light,
        },
        Type {
            tag: OTHER,
            size: 0x50,
            fields: vec![(0xE6E1_7F14, 8, T_HASH, 0)],
        },
    ]
}

/// Another extension of an archetype (the game's `CExtensionDefLightEffect`).
const OTHER: u32 = 0x2792_2C43;
const G1: u32 = 0x20f1_cded;
const G2: u32 = 0x1111_1111;
const G3: u32 = 0x3333_3333;
pub const LIGHT_SIZE: usize = 0x2A0;

pub fn a() -> u64 {
    name_hash("veh_proxy_a")
}

fn b() -> u64 {
    name_hash("veh_proxy_b")
}

fn light_row(lumens: f32) -> Vec<u8> {
    let mut row = vec![0u8; LIGHT_SIZE];
    put(&mut row, LUMENS, lumens.to_le_bytes()).unwrap();
    put(&mut row, REACH, 0.01f32.to_le_bytes()).unwrap();
    put(&mut row, FLAGS, 0x4_0001u32.to_le_bytes()).unwrap();
    for at in HAZE {
        put(&mut row, at, 0x3c00u16.to_le_bytes()).unwrap();
    }
    row
}

fn group_record(key: u32, n: u32, rows: u64) -> Vec<u8> {
    let mut g = vec![0u8; 0x18];
    put(&mut g, 0, key.to_le_bytes()).unwrap();
    put(&mut g, 8, n.to_le_bytes()).unwrap();
    put(&mut g, 12, n.to_le_bytes()).unwrap();
    put(&mut g, 16, rows.to_le_bytes()).unwrap();
    g
}

fn archetype_record(name: u64, exts: u64, n: u16) -> Vec<u8> {
    let mut a = vec![0u8; 0xB8];
    put(&mut a, NAME64, name.to_le_bytes()).unwrap();
    put(&mut a, 0x20, name.to_le_bytes()).unwrap();
    put(&mut a, EXTENSIONS, exts.to_le_bytes()).unwrap();
    put(&mut a, EXTENSIONS + 8, n.to_le_bytes()).unwrap();
    put(&mut a, EXTENSIONS + 10, n.to_le_bytes()).unwrap();
    a
}

/// Presets A (groups G1 of 2 rows, G2 of 1, and another extension) and B (G3 of 1 row).
pub fn presets(light_size: usize) -> Vec<u8> {
    let rows = [
        light_row(8.0),
        light_row(9.0),
        light_row(1.0),
        light_row(2.0),
    ]
    .concat();
    let groups = [
        group_record(G1, 2, r(1, 0)),
        group_record(G2, 1, r(1, 2 * 0x2A0)),
        group_record(G3, 1, r(1, 3 * 0x2A0)),
    ]
    .concat();
    let mut lights = vec![0u8; 0x80];
    put(&mut lights, 0x20, 2u32.to_le_bytes()).unwrap();
    put(&mut lights, 0x24, 2u32.to_le_bytes()).unwrap();
    put(&mut lights, 0x28, r(2, 0).to_le_bytes()).unwrap();
    put(&mut lights, 0x60, 1u32.to_le_bytes()).unwrap();
    put(&mut lights, 0x64, 1u32.to_le_bytes()).unwrap();
    put(&mut lights, 0x68, r(2, 0x30).to_le_bytes()).unwrap();
    let refs: Vec<u8> = [r(6, 0), r(6, 0xB8), r(4, 0), r(3, 0), r(3, 0x40)]
        .iter()
        .flat_map(|x| x.to_le_bytes())
        .collect();
    let archetypes = [
        archetype_record(a(), r(5, 0x10), 2),
        archetype_record(b(), r(5, 0x20), 1),
    ]
    .concat();
    let mut root = vec![0u8; 0x50];
    put(&mut root, 0x18, r(5, 0).to_le_bytes()).unwrap();
    put(&mut root, 0x20, 2u16.to_le_bytes()).unwrap();
    put(&mut root, 0x22, 2u16.to_le_bytes()).unwrap();
    resource(
        &types(light_size),
        &[
            (LIGHT_TAG, rows),
            (GROUP_TAG, groups),
            (LIGHTS.tag, lights),
            (OTHER, vec![0u8; 0x50]),
            (T_REF, refs),
            (ARCHETYPE.tag, archetypes),
            (ROOT.tag, root),
        ],
        7,
    )
}

/// The lamp codes of the car's rows.
const X: u32 = 0xb60a_41e1;
const Y: u32 = 0x1b68_61aa;
const Z: u32 = 0x0000_0005;
const W: u32 = 0x0000_0006;
const V: u32 = 0x0000_0007;
const HEADLIGHT: u64 = 0x2c9f_9d62_92f4_c1ac;

fn lamp_row(code: u32, preset: u64, group: u32, at: f32) -> Vec<u8> {
    let mut row = vec![0u8; 0x40];
    put(&mut row, CODE, code.to_le_bytes()).unwrap();
    put(&mut row, PRESET, preset.to_le_bytes()).unwrap();
    put(&mut row, PRESET_GROUP, group.to_le_bytes()).unwrap();
    put(&mut row, OFFSET, at.to_le_bytes()).unwrap();
    row
}

/// A car's lights: rows of lamps X (twice, at two places), Y, Z (on a headlight), W (on a group
/// its preset has not).
pub fn lights(row_size: usize) -> Vec<u8> {
    let rows = [
        lamp_row(X, a(), G1, 0.25),
        lamp_row(X, a(), G1, 0.5),
        lamp_row(Y, b(), G3, 0.0),
        lamp_row(Z, HEADLIGHT, G1, 0.0),
        lamp_row(W, a(), 0x99, 0.0),
    ]
    .concat();
    let t = Type {
        tag: LAMP_ROW.tag,
        size: row_size,
        fields: vec![
            (0xE6E1_7F14, 0, T_HASH, 0),
            (0xEA42_CB63, 8, T_HASH64, 0),
            (0x0665_32DD, 0x10, T_HASH, 0),
            (0x0116_6164, 0x30, T_VEC3, 0),
        ],
    };
    resource(&[t], &[(LAMP_ROW.tag, rows)], 0)
}

fn lamp(code: u32, lumens: f32, at: Option<[f32; 3]>) -> Lamp {
    Lamp {
        code,
        lumens,
        reach: 12.0,
        size: Size {
            along: 1.0,
            across: 0.5,
        },
        smoke: Smoke::Passes,
        at,
    }
}

pub fn lamps() -> Lamps {
    Lamps {
        lamps: vec![
            lamp(X, 40.0, Some([0.25, 0.0, 0.0])),
            Lamp {
                smoke: Smoke::Shows,
                ..lamp(Y, 3.0, None)
            },
            lamp(Z, 1.0, None),
            lamp(W, 1.0, None),
            lamp(V, 1.0, None),
        ],
        haze: 2.0,
    }
}

fn f32_at(b: &[u8], at: usize) -> f32 {
    f32::from_bits(Words(b).u32(at).unwrap())
}

/// The synthetic car's lamps applied over the synthetic presets: the game's file, the car's
/// lights after, and what was made.
#[cfg(test)]
fn applied() -> (Vec<u8>, Vec<u8>, Made) {
    let stock = presets(LIGHT_SIZE);
    let presets_file = Presets::parse(stock.clone()).unwrap();
    let mut car = lights(0x40);
    let set = lamps();
    let request = Request {
        car: "Golf",
        lamps: &set,
    };
    let made = apply(&presets_file, request, &mut car).unwrap();
    (stock, car, made)
}

#[test]
fn a_car_gets_a_preset_of_its_own() {
    let (stock, _, made) = applied();
    let file = made.file.unwrap();
    assert_eq!(file.len() % 0x1_0000, 0);
    assert_eq!(Words(&file).u16(pso::KEPT_PAGES_AT).unwrap(), 0);
    // the file reads as a presets file again, with the car's archetype alone
    Presets::parse(file.clone()).unwrap();
    let p = Pso::parse(&file).unwrap();
    let name = name_hash("golf_valet_lamps");
    let listed = archetypes(&p).unwrap();
    assert_eq!(listed.len(), 1);
    let (_, at) = listed[0];
    assert_eq!(Words(&file).u64(at + NAME64).unwrap(), name);
    assert_eq!(
        Words(&file).u32(at + NAME).unwrap(),
        joaat("golf_valet_lamps")
    );
    assert_eq!(
        Words(&file).u64(at + 0x20).unwrap(),
        a(),
        "its drawable kept"
    );
    let (k1, k2) = (joaat("golf_valet_lamp_1"), joaat("golf_valet_lamp_2"));
    let source = |group| Source {
        lamp: 0,
        preset: name,
        group,
    };
    let (_, rows) = group(&p, source(k1)).unwrap();
    assert_eq!(rows.len(), 2);
    for &row in &rows {
        assert_eq!(f32_at(&file, row + LUMENS), 40.0);
        assert_eq!(f32_at(&file, row + REACH), 12.0);
        assert_eq!(Words(&file).u16(row + ALONG).unwrap(), 0x3c00);
        assert_eq!(Words(&file).u16(row + ACROSS).unwrap(), 0x3800);
        assert_eq!(Words(&file).u32(row + FLAGS).unwrap(), 0x80_0001);
        assert_eq!(Words(&file).u16(row + HAZE[0]).unwrap(), 0x4000);
    }
    let (_, rows) = group(&p, source(k2)).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(f32_at(&file, rows[0] + LUMENS), 3.0);
    assert_eq!(
        Words(&file).u32(rows[0] + FLAGS).unwrap(),
        1,
        "it shows on smoke"
    );
    // the game's presets are as they were
    let stock_rows = Pso::parse(&stock).unwrap();
    let (_, rows) = group(
        &stock_rows,
        Source {
            lamp: 0,
            preset: a(),
            group: G1,
        },
    )
    .unwrap();
    assert_eq!(f32_at(&stock, rows[0] + LUMENS), 8.0);
}

#[test]
fn the_car_s_rows_name_its_own_preset() {
    let (_, car, made) = applied();
    let name = name_hash("golf_valet_lamps");
    let (k1, k2) = (joaat("golf_valet_lamp_1"), joaat("golf_valet_lamp_2"));
    // X at its place and Y moved; X elsewhere, Z and W as they were
    let w = Words(&car);
    let row = |i: usize| Pso::parse(&car).unwrap().rows(&LAMP_ROW).unwrap()[i];
    assert_eq!(
        (
            w.u64(row(0) + PRESET).unwrap(),
            w.u32(row(0) + PRESET_GROUP).unwrap()
        ),
        (name, k1)
    );
    assert_eq!(
        (
            w.u64(row(1) + PRESET).unwrap(),
            w.u32(row(1) + PRESET_GROUP).unwrap()
        ),
        (a(), G1)
    );
    assert_eq!(
        (
            w.u64(row(2) + PRESET).unwrap(),
            w.u32(row(2) + PRESET_GROUP).unwrap()
        ),
        (name, k2)
    );
    assert_eq!(w.u64(row(3) + PRESET).unwrap(), HEADLIGHT);
    assert_eq!(w.u64(row(4) + PRESET).unwrap(), a());
    let lines = made.lines.join("\n");
    assert!(
        lines.contains("lamp 00000005: a row left as it is; the game tells"),
        "{lines}"
    );
    assert!(
        lines.contains("lamp 00000006: a row left as it is; preset"),
        "{lines}"
    );
    assert!(lines.contains("lamp 00000007: no lamp row"), "{lines}");
    assert!(
        lines.contains(
            "2 lamp rows on a light preset of the car's own (golf_valet_lamps.ztyp, 2 groups"
        ),
        "{lines}"
    );
}

#[test]
fn a_car_whose_lamps_match_no_row_gets_no_file() {
    let presets_file = Presets::parse(presets(LIGHT_SIZE)).unwrap();
    let mut car = lights(0x40);
    let before = car.clone();
    let set = Lamps {
        lamps: vec![lamp(V, 1.0, None), lamp(X, 1.0, Some([9.0, 0.0, 0.0]))],
        haze: 1.0,
    };
    let made = apply(
        &presets_file,
        Request {
            car: "golf",
            lamps: &set,
        },
        &mut car,
    )
    .unwrap();
    assert!(made.file.is_none());
    assert_eq!(car, before);
    assert_eq!(made.lines.len(), 2, "{:?}", made.lines);
}

#[test]
fn presets_and_lights_laid_out_otherwise_are_refused() {
    assert!(matches!(
        Presets::parse(presets(0x2B0)),
        Err(Error::RowSize {
            what: "light",
            size: 0x2B0,
            want: 0x2A0
        })
    ));
    // the archetype's name field renamed in the schema
    let mut renamed = presets(LIGHT_SIZE);
    let field = [0xE6E1_7F14u32.to_le_bytes(), 0x78u32.to_le_bytes()].concat();
    let at = renamed.windows(8).position(|w| w == field).unwrap();
    renamed[at..at + 4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(
        Presets::parse(renamed).unwrap_err(),
        Error::Field {
            what: "archetype",
            offset: NAME
        }
    );
    assert_eq!(Presets::parse(vec![0; 0x60]).unwrap_err(), Error::NotPso);
    let presets_file = Presets::parse(presets(LIGHT_SIZE)).unwrap();
    let set = lamps();
    let request = Request {
        car: "golf",
        lamps: &set,
    };
    let err = apply(&presets_file, request, &mut lights(0x48)).unwrap_err();
    assert_eq!(
        err,
        Error::RowSize {
            what: "lamp row",
            size: 0x48,
            want: 0x40
        }
    );
    assert!(err.to_string().starts_with("a lamp row is 72 bytes"));
}

#[test]
fn halves_are_valet_s() {
    assert_eq!(half(1.0), 0x3c00);
    assert_eq!(half(0.5), 0x3800);
    assert_eq!(half(2.0), 0x4000);
    assert_eq!(half(0.000_01), 0);
    assert_eq!(half(f32::NAN), 0);
    assert_eq!(half(1.0e9), 0x7bff);
    assert_eq!(whole(0x3c00), 1.0);
    assert_eq!(whole(0xbc00), 1.0);
    assert_eq!(whole(0x0001), 0.0);
    assert_eq!(file_name("Golf"), "golf_valet_lamps");
}
