//! Made-up light presets and lamp rows, laid out as the game's, and a car's lamps.

use autoport_ir::hash::name_hash;
use autoport_ir::ir::lamps::{Lamp, Lamps, Size, Smoke};

use crate::words::{len16, len32, len64, put};

/// Field type codes of the schema.
const T_STRUCT: u32 = 0x05;
const T_REF: u32 = 0x07;
const T_U64: u32 = 0x08;
const T_FLAGS: u32 = 0x15;
const T_GUID: u32 = 0x17;
const T_HALF: u32 = 0x20;
const T_F32: u32 = 0x21;
const T_VEC3: u32 = 0x33;
const T_HASH: u32 = 0x4A;
const T_HASH64: u32 = 0x54F;
const T_LIST: u32 = 0x52;
const T_ARRAY: u32 = 0x5C;

/// The row types' tags: the presets' root, an archetype, its light extension, a group, a light and a lamp row.
const ROOT_TAG: u32 = 0xD98B_B561;
const ARCHETYPE_TAG: u32 = 0x82D6_FC83;
const LIGHTS_TAG: u32 = 0x7AF0_58F7;
const GROUP_TAG: u32 = 0x7640_2C3C;
const LIGHT_TAG: u32 = 0xF54B_227B;
const LAMP_ROW_TAG: u32 = 0xBA86_0A07;

/// An archetype's fields: its 64-bit name, its extensions.
const NAME64: usize = 0x08;
const EXTENSIONS: usize = 0x90;
/// A light's fields.
const LUMENS: usize = 0x138;
const FLAGS: usize = 0x140;
const REACH: usize = 0x148;
const HAZE: [usize; 2] = [0x270, 0x272];
const ALONG: usize = 0x274;
const ACROSS: usize = 0x276;
/// A lamp row's fields: its code, its preset and group, its offset.
const CODE: usize = 0;
const PRESET: usize = 0x08;
const PRESET_GROUP: usize = 0x10;
const OFFSET: usize = 0x30;

/// A schema type: its tag, size and fields (name, offset, type word, extra).
struct Type {
    tag: u32,
    size: usize,
    fields: Vec<(u32, u32, u32, u32)>,
}

/// An element field of an array (its type word names it by number).
const ELEMENT: u32 = 0x100;

/// Another extension of an archetype (the game's `CExtensionDefLightEffect`).
const OTHER: u32 = 0x2792_2C43;
/// The groups of the presets.
pub const G1: u32 = 0x20f1_cded;
pub const G2: u32 = 0x1111_1111;
pub const G3: u32 = 0x3333_3333;
/// The size of a light row.
pub const LIGHT_SIZE: usize = 0x2A0;

/// The lamp codes of the car's rows.
pub const X: u32 = 0xb60a_41e1;
pub const Y: u32 = 0x1b68_61aa;
pub const Z: u32 = 0x0000_0005;
pub const W: u32 = 0x0000_0006;
pub const V: u32 = 0x0000_0007;
/// A preset of the game's that the presets file has not: a headlight.
pub const HEADLIGHT: u64 = 0x2c9f_9d62_92f4_c1ac;

fn le(b: &mut Vec<u8>, at: usize, v: &[u8]) {
    if b.len() < at + v.len() {
        b.resize(at + v.len(), 0);
    }
    b[at..at + v.len()].copy_from_slice(v);
}

fn ptr(at: usize) -> [u8; 8] {
    (0x5000_0000 + len64(at)).to_le_bytes()
}

/// The schema of `types` at the end of `b`, their fields after their rows; where it is.
fn schema(b: &mut Vec<u8>, types: &[Type]) -> usize {
    let schema = b.len();
    let mut fields = schema + 32 * types.len();
    for t in types {
        let row = b.len();
        le(b, row, &t.tag.to_le_bytes());
        le(b, row + 16, &ptr(fields));
        le(b, row + 24, &len32(t.size).to_le_bytes());
        le(b, row + 30, &len16(t.fields.len()).to_le_bytes());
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
    schema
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
        b.extend(len32(*size).to_le_bytes());
        b.extend(ptr(*at));
    }
    let schema = schema(&mut b, types);
    le(&mut b, 0x28, &ptr(schema));
    le(&mut b, 0x30, &ptr(schema));
    le(&mut b, 0x38, &ptr(d));
    le(&mut b, 0x48, &len16(types.len()).to_le_bytes());
    le(&mut b, 0x4C, &len16(pools.len()).to_le_bytes());
    le(&mut b, 0x4E, &1u16.to_le_bytes());
    b
}

/// A pool's number (1-based).
#[derive(Clone, Copy)]
struct Pool(u64);

/// A reference into pool `pool`, at `offset` in it.
const fn r(pool: Pool, offset: u64) -> u64 {
    (offset << 20) | pool.0
}

/// A light's fields: (name, offset, type word).
fn light_fields() -> Vec<(u32, u32, u32, u32)> {
    [
        (0xEFCD_993D, LUMENS, T_F32),
        (0x67D2_6872, FLAGS, T_FLAGS),
        (0xCC68_06E8, REACH, T_F32),
        (0xC078_72A9, HAZE[0], T_HALF),
        (0xEDAC_CD15, HAZE[1], T_HALF),
        (0x4855_CDE5, ALONG, T_HALF),
        (0x0DA3_D86E, ACROSS, T_HALF),
    ]
    .into_iter()
    .map(|(name, offset, code)| (name, len32(offset), code, 0))
    .collect()
}

fn types(light_size: usize) -> Vec<Type> {
    vec![
        Type {
            tag: ROOT_TAG,
            size: 0x50,
            fields: vec![(ELEMENT, 0, T_REF, 0), (0x018A_3B1B, 0x18, T_LIST, 0)],
        },
        Type {
            tag: ARCHETYPE_TAG,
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
            tag: LIGHTS_TAG,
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
            fields: light_fields(),
        },
        Type {
            tag: OTHER,
            size: 0x50,
            fields: vec![(0xE6E1_7F14, 8, T_HASH, 0)],
        },
    ]
}

/// The name of preset A.
#[must_use]
pub fn a() -> u64 {
    name_hash("veh_proxy_a")
}

fn b() -> u64 {
    name_hash("veh_proxy_b")
}

fn light_row(lumens: f32) -> Vec<u8> {
    let mut row = vec![0u8; LIGHT_SIZE];
    put(&mut row, LUMENS, &lumens.to_le_bytes());
    put(&mut row, REACH, &0.01f32.to_le_bytes());
    put(&mut row, FLAGS, &0x4_0001u32.to_le_bytes());
    for at in HAZE {
        put(&mut row, at, &0x3c00u16.to_le_bytes());
    }
    row
}

/// A group's rows: how many, and the reference to the first.
struct Rows {
    count: u32,
    at: u64,
}

fn group_record(key: u32, rows: &Rows) -> Vec<u8> {
    let &Rows { count: n, at: rows } = rows;
    let mut g = vec![0u8; 0x18];
    put(&mut g, 0, &key.to_le_bytes());
    put(&mut g, 8, &n.to_le_bytes());
    put(&mut g, 12, &n.to_le_bytes());
    put(&mut g, 16, &rows.to_le_bytes());
    g
}

/// An archetype's extensions: the reference to the first, and how many.
struct Extensions {
    at: u64,
    count: u16,
}

fn archetype_record(name: u64, extensions: &Extensions) -> Vec<u8> {
    let &Extensions { at: exts, count: n } = extensions;
    let mut a = vec![0u8; 0xB8];
    put(&mut a, NAME64, &name.to_le_bytes());
    put(&mut a, 0x20, &name.to_le_bytes());
    put(&mut a, EXTENSIONS, &exts.to_le_bytes());
    put(&mut a, EXTENSIONS + 8, &n.to_le_bytes());
    put(&mut a, EXTENSIONS + 10, &n.to_le_bytes());
    a
}

/// The light groups G1 (2 rows), G2 and G3 (1 row each).
fn preset_groups() -> Vec<u8> {
    [
        group_record(
            G1,
            &Rows {
                count: 2,
                at: r(Pool(1), 0),
            },
        ),
        group_record(
            G2,
            &Rows {
                count: 1,
                at: r(Pool(1), 2 * 0x2A0),
            },
        ),
        group_record(
            G3,
            &Rows {
                count: 1,
                at: r(Pool(1), 3 * 0x2A0),
            },
        ),
    ]
    .concat()
}

/// The lights record of presets A and B: their groups.
fn preset_lights() -> Vec<u8> {
    let mut lights = vec![0u8; 0x80];
    put(&mut lights, 0x20, &2u32.to_le_bytes());
    put(&mut lights, 0x24, &2u32.to_le_bytes());
    put(&mut lights, 0x28, &r(Pool(2), 0).to_le_bytes());
    put(&mut lights, 0x60, &1u32.to_le_bytes());
    put(&mut lights, 0x64, &1u32.to_le_bytes());
    put(&mut lights, 0x68, &r(Pool(2), 0x30).to_le_bytes());
    lights
}

/// The references of the root vector.
fn preset_refs() -> Vec<u8> {
    [
        r(Pool(6), 0),
        r(Pool(6), 0xB8),
        r(Pool(4), 0),
        r(Pool(3), 0),
        r(Pool(3), 0x40),
    ]
    .iter()
    .flat_map(|x| x.to_le_bytes())
    .collect()
}

/// Archetypes A (two extensions) and B (one).
fn preset_archetypes() -> Vec<u8> {
    [
        archetype_record(
            a(),
            &Extensions {
                at: r(Pool(5), 0x10),
                count: 2,
            },
        ),
        archetype_record(
            b(),
            &Extensions {
                at: r(Pool(5), 0x20),
                count: 1,
            },
        ),
    ]
    .concat()
}

/// Presets A (groups G1 of 2 rows, G2 of 1, and another extension) and B (G3 of 1 row).
#[must_use]
pub fn presets(light_size: usize) -> Vec<u8> {
    let rows = [
        light_row(8.0),
        light_row(9.0),
        light_row(1.0),
        light_row(2.0),
    ]
    .concat();
    let groups = preset_groups();
    let lights = preset_lights();
    let refs = preset_refs();
    let archetypes = preset_archetypes();
    let mut root = vec![0u8; 0x50];
    put(&mut root, 0x18, &r(Pool(5), 0).to_le_bytes());
    put(&mut root, 0x20, &2u16.to_le_bytes());
    put(&mut root, 0x22, &2u16.to_le_bytes());
    resource(
        &types(light_size),
        &[
            (LIGHT_TAG, rows),
            (GROUP_TAG, groups),
            (LIGHTS_TAG, lights),
            (OTHER, vec![0u8; 0x50]),
            (T_REF, refs),
            (ARCHETYPE_TAG, archetypes),
            (ROOT_TAG, root),
        ],
        7,
    )
}

fn lamp_row(code: u32, preset: u64, group: u32, at: f32) -> Vec<u8> {
    let mut row = vec![0u8; 0x40];
    put(&mut row, CODE, &code.to_le_bytes());
    put(&mut row, PRESET, &preset.to_le_bytes());
    put(&mut row, PRESET_GROUP, &group.to_le_bytes());
    put(&mut row, OFFSET, &at.to_le_bytes());
    row
}

/// A car's lights, rows of `row_size` bytes.
///
/// Rows of lamps X (twice, at two places), Y, Z (on a headlight), W (on a group its preset has not).
#[must_use]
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
        tag: LAMP_ROW_TAG,
        size: row_size,
        fields: vec![
            (0xE6E1_7F14, 0, T_HASH, 0),
            (0xEA42_CB63, 8, T_HASH64, 0),
            (0x0665_32DD, 0x10, T_HASH, 0),
            (0x0116_6164, 0x30, T_VEC3, 0),
        ],
    };
    resource(&[t], &[(LAMP_ROW_TAG, rows)], 0)
}

/// The lamp `code` of `lumens`, at `at` if it says where.
#[must_use]
pub fn lamp(code: u32, lumens: f32, at: Option<[f32; 3]>) -> Lamp {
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

/// The car's lamps: X (placed), Y (shown in smoke), Z, W and V.
#[must_use]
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
