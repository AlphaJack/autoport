//! A made-up vehicle catalogue (`lights_and_vehicleinfo`), laid out as the game's.

use autoport_ir::hash::{joaat_exact, name_hash};
use vicerpf_core::hash::joaat;

use crate::words::{len16, len32, len64, put};

/// The row types' tags.
const APPEARANCE: u32 = 0x5101_9114;
const PRESET: u32 = 0xFC1C_7000;
const GROUP: u32 = 0x7881_4510;
const MODEL: u32 = 0xE59A_A857;
const ROOT_TAG: u32 = 0xD25F_FB01;
const DEPS_TAG: u32 = 0xAFED_70FD;
/// The enum of the model's named field `vehicleClass`: (value, entry name).
const CLASS_ENUM: u32 = 0x00C1_A550;
const CLASSES: [(u32, &str); 2] = [(0, "VC_COMPACT"), (6, "VC_SPORT")];
/// Made-up offsets of the named fields, to show they are found by name.
pub const CLASS_AT: usize = 300;
pub const YEAR_AT: usize = 304;
pub const LAYOUT_AT: usize = 308;
pub const NAME_AT: usize = 312;
pub const COLOUR_AT: usize = 100;

/// Field type codes of the schema.
const T_STRUCT: u32 = 0x05;
const T_REF: u32 = 0x07;
const T_STRING: u32 = 0x42;
const T_HASH: u32 = 0x4A;
const T_ARRAY: u32 = 0x5C;
const T_I32: u32 = 0x14;
const T_COLOUR: u32 = 0x15;
const T_ENUM: u32 = 0x62;
const T_HASH64: u32 = 0x54F;

/// Block tags that are type codes, not structures.
const POOL_STRINGS: u32 = 0x10;
const POOL_HASHES: u32 = T_HASH;
const POOL_REFS: u32 = T_REF;

/// A schema type: (tag, size, fields as (offset, type, extra)).
type Ty = (u32, u32, Vec<(u32, u32, u32)>);

fn align16(x: usize) -> usize {
    x.div_ceil(16) * 16
}

/// A pointer of the resource's virtual section: `0x5` in bits 28-31, the offset below.
fn pointer(at: usize) -> u64 {
    (0x5 << 28) | len64(at)
}

/// A pool's number (1-based).
#[derive(Clone, Copy)]
struct Pool(usize);

/// A reference into pool `pool`, at `offset` in it.
fn reference(pool: Pool, offset: usize) -> u64 {
    (len64(offset) << 20) | len64(pool.0)
}

/// Fields with a name: (row type, name, offset, type, extra); the others are named 0x100.
fn named() -> Vec<(u32, &'static str, u32, u32, u32)> {
    vec![
        (MODEL, "vehicleClass", len32(CLASS_AT), T_ENUM, CLASS_ENUM),
        (MODEL, "year", len32(YEAR_AT), T_I32, 0),
        (MODEL, "layout", len32(LAYOUT_AT), T_HASH, 0),
        (MODEL, "gameName", len32(NAME_AT), T_HASH, 0),
        (APPEARANCE, "colour", len32(COLOUR_AT), T_COLOUR, 0),
    ]
}

fn types() -> Vec<Ty> {
    let h = |o| (o, T_HASH, 0);
    let el = (0, T_HASH, 0);
    vec![
        (APPEARANCE, 144, vec![h(8), h(16), h(20)]),
        (
            PRESET,
            240,
            vec![h(8), h(12), h(16), (24, T_HASH64, 0), h(124)],
        ),
        (GROUP, 208, vec![h(8), (24, T_HASH64, 0)]),
        (
            MODEL,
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

/// The 32-bit name of a family's car: `donor1` for `0xF1`, `other` otherwise.
fn family_car(fam: u32) -> u32 {
    joaat(if fam == 0xF1 { "donor1" } else { "other" })
}

/// The key lists: `donor1` = [info, hull, handling] [x]; `other` = [info].
fn keys() -> Vec<u8> {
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
    keys
}

fn appearances() -> Vec<u8> {
    let mut app = Vec::new();
    for (k, fam) in [(0xA1, 0xF1), (0xA2, 0xF1), (0xA3, 0xF2)] {
        let mut r = vec![0u8; 144];
        put(&mut r, 8, &u32::to_le_bytes(k));
        put(&mut r, 16, &u32::to_le_bytes(fam));
        // an opaque colour
        r[COLOUR_AT + 3] = 0xFF;
        put(&mut r, 20, &u32::to_le_bytes(family_car(fam)));
        app.extend(r);
    }
    app
}

/// The model hashes of the two cars: `donor1` and `other`.
#[derive(Clone, Copy)]
struct Models {
    donor: u64,
    other: u64,
}

fn presets(models: Models) -> Vec<u8> {
    let Models { donor: id, other } = models;
    let mut pre = Vec::new();
    for (k, fam, m, parent) in [
        (0xB1, 0xF1, id, 0),
        (0xB2, 0xF1, id, 0xB1),
        (0xB3, 0xF2, other, 0),
    ] {
        let mut r = vec![0u8; 240];
        put(&mut r, 8, &u32::to_le_bytes(k));
        put(&mut r, 12, &u32::to_le_bytes(fam));
        put(&mut r, 16, &u32::to_le_bytes(family_car(fam)));
        put(&mut r, 24, &u64::to_le_bytes(m));
        put(&mut r, 124, &u32::to_le_bytes(parent));
        pre.extend(r);
    }
    pre
}

fn groups(models: Models) -> Vec<u8> {
    let Models { donor: id, other } = models;
    let mut grp = Vec::new();
    for (fam, m) in [(0xF1, id), (0xF2, other)] {
        let mut r = vec![0u8; 208];
        put(&mut r, 8, &u32::to_le_bytes(fam));
        put(&mut r, 24, &u64::to_le_bytes(m));
        grp.extend(r);
    }
    grp
}

/// The model rows: their names in pool 2, their dependencies' keys in pool 3.
fn models() -> Vec<u8> {
    let mut model = Vec::new();
    for (name_off, deps) in [
        (0usize, vec![(64, 0usize, 3u32), (128, 12, 1)]),
        (7, vec![(64, 16, 1)]),
    ] {
        let mut r = vec![0u8; 1152];
        put(&mut r, 8, &u64::to_le_bytes(reference(Pool(2), name_off)));
        for (f, off, n) in deps {
            put(&mut r, f, &u32::to_le_bytes(n));
            put(&mut r, f + 4, &u32::to_le_bytes(n));
            put(&mut r, f + 8, &u64::to_le_bytes(reference(Pool(3), off)));
        }
        put(
            &mut r,
            172,
            &u32::to_le_bytes(family_car(if name_off == 0 { 0xF1 } else { 0 })),
        );
        // `other`'s seat layout
        if name_off != 0 {
            put(&mut r, LAYOUT_AT, &u32::to_le_bytes(0x1A));
        }
        model.extend(r);
    }
    model
}

/// The references to every row: pool numbers 4 appearances, 5 presets, 6 groups, 7 models.
fn refs() -> Vec<u8> {
    let mut refs = Vec::new();
    for (pool, n, stride) in [(4, 3, 144), (5, 3, 240), (6, 2, 208), (7, 2, 1152)] {
        for k in 0..n {
            refs.extend(reference(Pool(pool), k * stride).to_le_bytes());
        }
    }
    refs
}

/// The pools, numbered from 1: refs, strings, keys, appearances, presets, groups, models, a trailer.
fn pools() -> Vec<(u32, Vec<u8>)> {
    let models = Models {
        donor: name_hash("donor1"),
        other: name_hash("other"),
    };
    vec![
        (POOL_REFS, refs()),
        (POOL_STRINGS, b"donor1\0other\0".to_vec()),
        (POOL_HASHES, keys()),
        (APPEARANCE, appearances()),
        (PRESET, presets(models)),
        (GROUP, groups(models)),
        (MODEL, models()),
        (0x1234_5678, vec![7u8; 100]),
    ]
}

/// The pools and the root block laid out after the header, then their directory; where the directory is.
fn directory(b: &mut Vec<u8>, pools: &[(u32, Vec<u8>)]) -> usize {
    let nrefs = 3 + 3 + 2 + 2;
    let mut root = vec![0u8; 184];
    put(&mut root, 40, &u32::to_le_bytes(nrefs));
    put(&mut root, 44, &u32::to_le_bytes(nrefs));
    put(&mut root, 48, &u64::to_le_bytes(reference(Pool(1), 0)));
    let mut dir_entries = Vec::new();
    for (tag, data) in pools {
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
        put(b, dir + 16 * i, &u32::to_le_bytes(*tag));
        put(b, dir + 16 * i + 4, &u32::to_le_bytes(len32(*n)));
        put(b, dir + 16 * i + 8, &u64::to_le_bytes(pointer(*at)));
    }
    dir
}

/// The schema's rows and their fields, laid out at the end of `b`; where the rows are, and how many.
fn schema(b: &mut Vec<u8>) -> (usize, usize) {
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
        put(b, row, &u32::to_le_bytes(*tag));
        put(b, row + 16, &u64::to_le_bytes(pointer(at)));
        put(b, row + 24, &u32::to_le_bytes(*size));
        put(b, row + 30, &len16(fields.len()).to_le_bytes());
    }
    (schema, types.len())
}

/// The one enum, its row then its entries, laid out at the end of `b`; where its row is.
fn enums(b: &mut Vec<u8>) -> usize {
    b.resize(align16(b.len()), 0);
    let enums = b.len();
    b.resize(enums + 24, 0);
    let entries = b.len();
    for (v, name) in CLASSES {
        for w in [v, 0, joaat_exact(name), 0] {
            b.extend(w.to_le_bytes());
        }
    }
    put(b, enums, &u32::to_le_bytes(CLASS_ENUM));
    put(b, enums + 8, &u64::to_le_bytes(pointer(entries)));
    put(b, enums + 16, &len16(CLASSES.len()).to_le_bytes());
    enums
}

/// A small table like the stock one, with `tail` zero bytes at the end.
///
/// It has a donor `donor1` (2 appearances, 2 presets, one a child of the other) and `other`, the pools in the stock
/// order.
#[must_use]
pub fn synthetic(tail: usize) -> Vec<u8> {
    let pools = pools();
    let mut b = vec![0u8; 0x80];
    b[16..20].copy_from_slice(b"0DRP");
    let dir = directory(&mut b, &pools);
    let (schema, types) = schema(&mut b);
    let enums = enums(&mut b);
    put(&mut b, 32, &u32::to_le_bytes(len32(pools.len() + 1)));
    put(&mut b, 40, &u64::to_le_bytes(pointer(schema)));
    put(&mut b, 48, &u64::to_le_bytes(pointer(enums)));
    put(&mut b, 56, &u64::to_le_bytes(pointer(dir)));
    put(&mut b, 72, &len16(types).to_le_bytes());
    put(&mut b, 74, &1u16.to_le_bytes());
    put(&mut b, 76, &len16(pools.len() + 1).to_le_bytes());
    b.push(1); // a last non-zero byte
    b.resize(align16(b.len()) + tail, 0);
    b
}
