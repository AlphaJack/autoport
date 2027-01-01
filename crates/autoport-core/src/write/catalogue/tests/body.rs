//! A Vehicle Forge own body ([`crate::ir::catalogue::Body`]) over a made-up table with the pools
//! it reads: body visuals, parts, weighted parts and slot choices.

use vicerpf_core::hash::joaat;

use super::super::body::{CHOICE, PART, VISUAL, WEIGHT};
use super::super::words::{Pooled, pointer, put32, put64, reference};
use super::super::*;
use crate::ir::catalogue::Body;

const ROOT_TAG: u32 = 0xD25F_FB01;
const DEPS_TAG: u32 = 0xAFED_70FD;
/// Keys of the made-up rows: appearances, presets, the family, parts, visuals, a plate.
const A1: u32 = 0xA1A1_0001;
const A2: u32 = 0xA1A1_0002;
const B1: u32 = 0xB2B2_0001;
const B2: u32 = 0xB2B2_0002;
const F1: u32 = 0xF1F1_0001;
const P_BODY: u32 = 0xC3C3_0001;
const P_ROOF: u32 = 0xC3C3_0002;
const V_BODY: u32 = 0xD4D4_0001;
const V_AERIAL: u32 = 0xD4D4_0002;
const V_ROOF: u32 = 0xD4D4_0003;
const PLATE: u32 = 0xE5E5_0001;
const BODY_SLOT: u32 = 0xD418_625E;
const ROOF_SLOT: u32 = 0x1111_0001;
const PLATE_SLOT: u32 = 0xA239_AC32;

/// A schema type: (tag, size, fields as (offset, type, extra)).
type Ty = (u32, u32, Vec<(u32, u32, u32)>);

fn types() -> Vec<Ty> {
    let h = |o| (o, T_HASH, 0);
    let el = (0, T_HASH, 0);
    let hashes = |o| (o, T_ARRAY | 1 << 16, 0);
    vec![
        (
            APPEARANCE.tag,
            144,
            vec![h(8), el, h(16), h(20), hashes(32)],
        ),
        (
            PRESET.tag,
            240,
            vec![
                h(8),
                (0, T_STRUCT, CHOICE.tag),
                h(12),
                h(16),
                (24, T_HASH64, 0),
                (48, T_ARRAY | 1 << 16, 0),
                h(124),
            ],
        ),
        (
            GROUP.tag,
            208,
            vec![h(8), el, (24, T_HASH64, 0), hashes(40)],
        ),
        (
            MODEL.tag,
            1152,
            vec![
                (8, T_STRING, 0),
                el,
                hashes(64),
                hashes(80),
                hashes(96),
                (120, T_STRUCT, DEPS_TAG),
                h(172),
            ],
        ),
        (DEPS_TAG, 40, vec![el, (8, T_ARRAY, 0), (24, T_ARRAY, 0)]),
        (ROOT_TAG, 184, vec![(0, T_REF, 0), (40, T_ARRAY, 0)]),
        (VISUAL.tag, 48, vec![h(8), (32, T_HASH64, 0)]),
        (PART.tag, 72, vec![h(8), el, h(12), hashes(32)]),
        (
            CHOICE.tag,
            64,
            vec![h(4), (0, T_STRUCT, WEIGHT.tag), (8, T_ARRAY | 1 << 16, 0)],
        ),
        (WEIGHT.tag, 8, vec![h(0)]),
    ]
}

fn row(n: usize) -> Vec<u8> {
    vec![0; n]
}

/// An array's words at `at` in `r`: `n` elements at `offset` of pool `pool`.
fn array(r: &mut [u8], at: usize, (pool, offset, n): (usize, usize, u32)) {
    put32(r, at, n).unwrap();
    put32(r, at + 4, n).unwrap();
    put64(r, at + 8, reference(Pooled { pool, offset }).unwrap()).unwrap();
}

/// A table with one donor `donor1`: appearance A1 (the body part, its roof, a plate) and A2 (the
/// roof alone), preset B1 choosing the body, roof and plate, preset B2 only the roof; its body
/// part holds its body visual and an aerial.
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "one small made-up table, laid out step by step"
)]
fn table(tail: usize) -> Vec<u8> {
    const KEYS: usize = 3;
    const WEIGHTS: usize = 10;
    const CHOICES: usize = 11;
    let id = name_hash("donor1");
    // key lists: the model's four keys, group parts, A1, A2, the body part's, the roof part's
    let lists: [&[u32]; 6] = [
        &[
            joaat("donor1/vehicleinfostr"),
            joaat("donor1/hullinfo"),
            joaat("donor1/handlinginfo"),
            joaat("x"),
        ],
        &[P_BODY, P_ROOF],
        &[P_BODY, P_ROOF, PLATE],
        &[P_ROOF],
        &[V_BODY, V_AERIAL],
        &[V_ROOF],
    ];
    let mut keys = Vec::new();
    let mut at = Vec::new();
    for l in lists {
        at.push((keys.len(), l.len() as u32));
        for k in l {
            keys.extend(k.to_le_bytes());
        }
    }
    let list = |i: usize| (KEYS, at[i].0, at[i].1);
    let mut app = Vec::new();
    for (k, parts) in [(A1, 2), (A2, 3)] {
        let mut r = row(144);
        put32(&mut r, 8, k).unwrap();
        put32(&mut r, 16, F1).unwrap();
        put32(&mut r, 20, joaat("donor1")).unwrap();
        array(&mut r, 32, list(parts));
        app.extend(r);
    }
    // weighted parts, then choices: body, roof (or nothing), plate
    let mut weights = Vec::new();
    for k in [P_BODY, P_ROOF, joaat("null"), PLATE] {
        weights.extend(k.to_le_bytes());
        weights.extend(100f32.to_le_bytes());
    }
    let mut choices = Vec::new();
    for (slot, offset, n) in [(BODY_SLOT, 0, 1), (ROOF_SLOT, 8, 2), (PLATE_SLOT, 24, 1)] {
        let mut r = row(64);
        put32(&mut r, 0, slot).unwrap();
        array(&mut r, 8, (WEIGHTS, offset, n));
        choices.extend(r);
    }
    let mut pre = Vec::new();
    for (k, parent, (offset, n)) in [(B1, 0, (0, 3)), (B2, B1, (64, 1))] {
        let mut r = row(240);
        put32(&mut r, 8, k).unwrap();
        put32(&mut r, 12, F1).unwrap();
        put32(&mut r, 16, joaat("donor1")).unwrap();
        put64(&mut r, 24, id).unwrap();
        array(&mut r, 48, (CHOICES, offset, n));
        put32(&mut r, 124, parent).unwrap();
        pre.extend(r);
    }
    let mut grp = row(208);
    put32(&mut grp, 8, F1).unwrap();
    put64(&mut grp, 24, id).unwrap();
    array(&mut grp, 40, list(1));
    let mut model = row(1152);
    put64(
        &mut model,
        8,
        reference(Pooled { pool: 2, offset: 0 }).unwrap(),
    )
    .unwrap();
    array(&mut model, 64, (KEYS, 0, 3));
    array(&mut model, 128, (KEYS, 12, 1));
    put32(&mut model, 172, joaat("donor1")).unwrap();
    let mut visuals = Vec::new();
    for (k, name) in [
        (V_BODY, "donor1"),
        (V_AERIAL, "donor1_aerial_lr_mnt_02"),
        (V_ROOF, "donor1_roof"),
    ] {
        let mut r = row(48);
        put32(&mut r, 8, k).unwrap();
        put64(&mut r, 32, name_hash(name)).unwrap();
        visuals.extend(r);
    }
    let mut parts = Vec::new();
    for (k, slot, l) in [(P_BODY, BODY_SLOT, 4), (P_ROOF, ROOF_SLOT, 5)] {
        let mut r = row(72);
        put32(&mut r, 8, k).unwrap();
        put32(&mut r, 12, slot).unwrap();
        array(&mut r, 32, list(l));
        parts.extend(r);
    }
    let mut refs = Vec::new();
    for (pool, n, stride) in [
        (4, 2, 144),
        (5, 2, 240),
        (6, 1, 208),
        (7, 1, 1152),
        (8, 3, 48),
        (9, 2, 72),
    ] {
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
    let nrefs = (refs.len() / 8) as u32;
    // pools 1 refs, 2 strings, 3 keys, 4 app, 5 pre, 6 grp, 7 model, 8 visuals, 9 parts,
    // 10 weights, 11 choices
    let pools: Vec<(u32, Vec<u8>)> = vec![
        (POOL_REFS, refs),
        (POOL_STRINGS, b"donor1\0".to_vec()),
        (POOL_HASHES, keys),
        (APPEARANCE.tag, app),
        (PRESET.tag, pre),
        (GROUP.tag, vec![grp].concat()),
        (MODEL.tag, model),
        (VISUAL.tag, visuals),
        (PART.tag, parts),
        (WEIGHT.tag, weights),
        (CHOICE.tag, choices),
    ];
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
        for (o, ty, x) in fields {
            for v in [0x100, *o, *ty, *x] {
                b.extend(u32::to_le_bytes(v));
            }
        }
        let r = schema + 32 * j;
        put32(&mut b, r, *tag).unwrap();
        put64(&mut b, r + 16, pointer(at).unwrap()).unwrap();
        put32(&mut b, r + 24, *size).unwrap();
        b[r + 30..r + 32].copy_from_slice(&(fields.len() as u16).to_le_bytes());
    }
    b.resize(align16(b.len()), 0);
    let enums = b.len();
    b.resize(enums + 24, 0);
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
    b[76..78].copy_from_slice(&((pools.len() + 1) as u16).to_le_bytes());
    b.push(1);
    b.resize(align16(b.len()) + tail, 0);
    b
}

fn own(omit: &[&str]) -> AddOn {
    AddOn {
        name: "mycar".into(),
        donor: "donor1".into(),
        handling: false,
        sets: vec![Set {
            rows: Rows::Body,
            field: String::new(),
            value: Value::Body(Body {
                omit: omit.iter().map(|s| (*s).to_owned()).collect(),
                ..Body::default()
            }),
        }],
    }
}

/// The keys of the key array at `at` in `row` of table `t`.
fn listed(t: &Table<'_>, row: &[u8], at: usize) -> Vec<u32> {
    let n = u32_at(row, at + 4).unwrap() as usize;
    let (_, start) = t.address(u64_at(row, at + 8).unwrap(), 4 * n).unwrap();
    (0..n)
        .map(|k| u32_at(t.b, start + 4 * k).unwrap())
        .collect()
}

/// The own body: the body visual and part cloned under the car's name, the aerial taken off,
/// one appearance without the roof and plate, the one preset choosing the body, its roof and
/// plate set to nothing.
#[test]
fn own_body_clones_the_body_and_keeps_one_look() {
    let stock = table(16384);
    let out = extend(&stock, &[own(&["aerial_lr_mnt_02"])]).unwrap();
    let car = vehicle(&out, "mycar").unwrap();
    assert_eq!((car.appearances.len(), car.presets.len()), (1, 1));
    assert_eq!(
        vehicle(&out, "donor1").unwrap(),
        vehicle(&stock, "donor1").unwrap()
    );
    let t = Table::parse(&out).unwrap();
    let new_visual = joaat(&format!("mycar_{V_BODY:08x}"));
    let new_part = joaat(&format!("mycar_{P_BODY:08x}"));
    let visual = t
        .rows(&VISUAL)
        .unwrap()
        .into_iter()
        .find(|r| u32_at(r.2, 8).unwrap() == new_visual)
        .unwrap();
    assert_eq!(u64_at(visual.2, 32).unwrap(), name_hash("mycar"));
    let part = t
        .rows(&PART)
        .unwrap()
        .into_iter()
        .find(|r| u32_at(r.2, 8).unwrap() == new_part)
        .unwrap();
    assert_eq!(listed(&t, part.2, 32), [new_visual]);
    assert_eq!(listed(&t, &car.appearances[0], 32), [new_part]);
    assert_eq!(listed(&t, &car.group, 40), [new_part, P_ROOF]);
    // the preset's choices: the body its own, the roof and plate nothing
    let preset = &car.presets[0];
    assert_eq!(
        u32_at(preset, 8).unwrap(),
        joaat(&format!("mycar_{B1:08x}"))
    );
    let (_, at) = t.address(u64_at(preset, 56).unwrap(), 3 * 64).unwrap();
    let chosen: Vec<Vec<u32>> = (0..3)
        .map(|j| {
            let c = &t.b[at + 64 * j..at + 64 * (j + 1)];
            let n = u32_at(c, 12).unwrap() as usize;
            let (_, w) = t.address(u64_at(c, 16).unwrap(), 8 * n).unwrap();
            (0..n).map(|k| u32_at(t.b, w + 8 * k).unwrap()).collect()
        })
        .collect();
    assert_eq!(
        chosen,
        [vec![new_part], vec![joaat("null")], vec![joaat("null")]]
    );
    // the same rows as a register fragment, each reference to new bytes fixed up
    let frag = fragment(&stock, &[own(&["aerial_lr_mnt_02"])]).unwrap();
    assert!(frag.blocks.iter().any(|b| b.kind == PART.tag));
    // part, group, appearance, preset, the preset's choice block: a reference each; the
    // model's two key lists and name
    assert_eq!(frag.fixes.len(), 5 + 3);
}

/// An attachment the donor does not have, or a donor without a body visual, refused.
#[test]
fn own_body_refusals() {
    let stock = table(16384);
    let e = extend(&stock, &[own(&["aerial_lr_mnt_04"])]).unwrap_err();
    assert!(matches!(e, Error::OwnBody(_)), "{e}");
    // the plain synthetic table has no pools of an own body
    let e = extend(&super::synthetic(8192), &[own(&[])]).unwrap_err();
    assert!(matches!(e, Error::NoType(_)), "{e}");
}
