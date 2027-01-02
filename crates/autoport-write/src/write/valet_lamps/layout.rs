//! Where the presets file keeps what the lamps read and write: its record types, checked by the
//! file's own schema, and the reads and writes of their fields. FORMATS.md -> "Lamps
//! (`valet_lights.txt`)".

use super::pso::{
    self, Pso, Spec, T_ARRAY, T_F32, T_FLAGS, T_GUID, T_HALF, T_HASH, T_HASH64, T_LIST, T_REF,
    T_STRUCT, T_U64, Want, Words,
};
use super::{Error, R};
use autoport_ir::ir::lamps::{Lamp, Smoke};
use autoport_ir::le;

/// `CMapTypes`, the root: its archetypes, a list of references.
pub(super) const ARCHETYPES: usize = 0x18;
pub(super) const ROOT: Spec = Spec {
    what: "map types",
    tag: 0xD98B_B561,
    size: 0x50,
    fields: &[Want {
        name: 0x018A_3B1B,
        offset: ARCHETYPES,
        code: T_LIST,
        element: Some((T_REF, 0)),
    }],
};
/// `CBaseArchetypeDef`: its 64-bit name (the key a lamp row names), name, extensions, and ids.
pub(super) const NAME64: usize = 0x08;
pub(super) const NAME: usize = 0x78;
pub(super) const EXTENSIONS: usize = 0x90;
pub(super) const GUID: usize = 0xA0;
pub(super) const ID: usize = 0xA8;
pub(super) const ARCHETYPE: Spec = Spec {
    what: "archetype",
    tag: 0x82D6_FC83,
    size: 0xB8,
    fields: &[
        Want {
            name: 0x8BFB_6095,
            offset: NAME64,
            code: T_HASH64,
            element: None,
        },
        Want {
            name: 0xE6E1_7F14,
            offset: NAME,
            code: T_HASH,
            element: None,
        },
        Want {
            name: 0xF17E_7F28,
            offset: EXTENSIONS,
            code: T_LIST,
            element: Some((T_REF, 0)),
        },
        Want {
            name: 0x9A7B_6E6D,
            offset: GUID,
            code: T_GUID,
            element: None,
        },
        Want {
            name: 0x1B60_404D,
            offset: ID,
            code: T_U64,
            element: None,
        },
    ],
};
/// The light extension: its groups.
pub(super) const INSTANCES: usize = 0x20;
pub(super) const GROUP_TAG: u32 = 0x7640_2C3C;
pub(super) const LIGHT_TAG: u32 = 0xF54B_227B;
pub(super) const LIGHTS: Spec = Spec {
    what: "light extension",
    tag: 0x7AF0_58F7,
    size: 0x40,
    fields: &[Want {
        name: 0x1057_9DF2,
        offset: INSTANCES,
        code: T_ARRAY,
        element: Some((T_STRUCT, GROUP_TAG)),
    }],
};
/// A group: its key (a lamp row's group) and its light rows.
pub(super) const GROUP_KEY: usize = 0;
pub(super) const GROUP_ROWS: usize = 8;
pub(super) const GROUP: Spec = Spec {
    what: "light group",
    tag: GROUP_TAG,
    size: 0x18,
    fields: &[
        Want {
            name: 0xE6E1_7F14,
            offset: GROUP_KEY,
            code: T_HASH,
            element: None,
        },
        Want {
            name: 0x1057_9DF2,
            offset: GROUP_ROWS,
            code: T_ARRAY,
            element: Some((T_STRUCT, LIGHT_TAG)),
        },
    ],
};
/// A light row: what Valet sets (0x14079b160 copies them into the light: lumens to +0x2c, flags
/// to +0x98, reach to +0xc, haze to +0xe0 and +0xe2, sizes to +0xc0 and +0xc2).
pub(super) const LUMENS: usize = 0x138;
pub(super) const FLAGS: usize = 0x140;
pub(super) const REACH: usize = 0x148;
pub(super) const HAZE: [usize; 2] = [0x270, 0x272];
pub(super) const ALONG: usize = 0x274;
pub(super) const ACROSS: usize = 0x276;
pub(super) const LIGHT: Spec = Spec {
    what: "light",
    tag: LIGHT_TAG,
    size: 0x2A0,
    fields: &[
        Want {
            name: 0xEFCD_993D,
            offset: LUMENS,
            code: T_F32,
            element: None,
        },
        Want {
            name: 0x67D2_6872,
            offset: FLAGS,
            code: T_FLAGS,
            element: None,
        },
        Want {
            name: 0xCC68_06E8,
            offset: REACH,
            code: T_F32,
            element: None,
        },
        Want {
            name: 0xC078_72A9,
            offset: HAZE[0],
            code: T_HALF,
            element: None,
        },
        Want {
            name: 0xEDAC_CD15,
            offset: HAZE[1],
            code: T_HALF,
            element: None,
        },
        Want {
            name: 0x4855_CDE5,
            offset: ALONG,
            code: T_HALF,
            element: None,
        },
        Want {
            name: 0x0DA3_D86E,
            offset: ACROSS,
            code: T_HALF,
            element: None,
        },
    ],
};
/// Valet's light flags: not on smoke and glass, and the cutting plane (cleared).
pub(super) const NOT_ON_SMOKE: u32 = 0x80_0000;
pub(super) const CUTTING_PLANE: u32 = 0x4_0000;
/// Valet's half floats (`f_half`, `f_whole`): sizes and haze from 0.0001 to about 60000, kept to
/// 15 bits (no sign).
pub(super) const HALF_LEAST: f32 = 0.0001;
pub(super) const HALF_MOST: u16 = 0x7BFF;
pub(super) const HALF_ROUND: u32 = 0x1000;
pub(super) const HALF_BITS: u32 = 0x7FFF;
pub(super) const HALF_EXPONENT: u16 = 0x7C00;
pub(super) const HALF_MANTISSA: u32 = 0x3FF;
pub(super) const HALF_MANTISSA_BITS: u32 = 10;
pub(super) const HALF_EXPONENT_MOST: i64 = 30;
pub(super) const FLOAT_MANTISSA_BITS: u32 = 23;
pub(super) const MANTISSA_SHIFT: u32 = FLOAT_MANTISSA_BITS - HALF_MANTISSA_BITS;
/// The exponent bias of a float less a half's.
pub(super) const REBIAS: u32 = 112;

/// The list (`{u64 ref, u16 count, u16 capacity}`) at `at`: its references.
pub(super) fn list(p: &Pso<'_>, at: usize) -> R<Vec<u64>> {
    let n = usize::from(p.b.u16(at + pso::LIST_COUNT)?);
    if n == 0 {
        return Ok(Vec::new());
    }
    let r = p.b.u64(at)?;
    let (_, refs) = p.at(r, T_REF, n * size_of::<u64>())?;
    (0..n)
        .map(|i| p.b.u64(refs + size_of::<u64>() * i))
        .collect()
}

/// The rows of the array (`{u32 count, u32 capacity, u64 ref}`) at `at`, of `spec`'s type.
pub(super) fn array(p: &Pso<'_>, at: usize, spec: &Spec) -> R<Vec<usize>> {
    let n = p.b.size(at)?;
    if p.b.size(at + pso::ARRAY_CAPACITY)? != n {
        return Err(Error::Counts { at });
    }
    if n == 0 {
        return Ok(Vec::new());
    }
    let r = p.b.u64(at + pso::ARRAY_REF)?;
    let (_, rows) = p.at(r, spec.tag, n * spec.size)?;
    Ok((0..n).map(|i| rows + spec.size * i).collect())
}

/// Where the root (`CMapTypes`) starts.
pub(super) fn root(p: &Pso<'_>) -> R<usize> {
    let r = p.b.u64(pso::ROOT_AT)?;
    Ok(p.at(r, ROOT.tag, ROOT.size)?.1)
}

/// The root's archetypes: (reference, where each starts).
pub(super) fn archetypes(p: &Pso<'_>) -> R<Vec<(u64, usize)>> {
    let root = root(p)?;
    list(p, root + ARCHETYPES)?
        .into_iter()
        .map(|r| Ok((r, p.at(r, ARCHETYPE.tag, ARCHETYPE.size)?.1)))
        .collect()
}

/// The archetype whose 64-bit name is `key`: (reference, where it starts).
pub(super) fn archetype(p: &Pso<'_>, key: u64) -> R<(u64, usize)> {
    for (r, at) in archetypes(p)? {
        if p.b.u64(at + NAME64)? == key {
            return Ok((r, at));
        }
    }
    Err(Error::NoPreset(key))
}

/// Where the light extension of the archetype at `at` (named `key`) starts.
pub(super) fn light_extension(p: &Pso<'_>, at: usize, key: u64) -> R<usize> {
    let found: Vec<usize> = list(p, at + EXTENSIONS)?
        .into_iter()
        .filter_map(|r| p.at(r, LIGHTS.tag, LIGHTS.size).ok())
        .map(|(_, e)| e)
        .collect();
    match found[..] {
        [one] => Ok(one),
        _ => Err(Error::NoLights(key)),
    }
}

/// A preset's group: the group's record and its light rows.
pub(super) fn group(p: &Pso<'_>, source: Source) -> R<(usize, Vec<usize>)> {
    let (_, at) = archetype(p, source.preset)?;
    let lights = light_extension(p, at, source.preset)?;
    for g in array(p, lights + INSTANCES, &GROUP)? {
        if p.b.u32(g + GROUP_KEY)? == source.group {
            return Ok((g, array(p, g + GROUP_ROWS, &LIGHT)?));
        }
    }
    Err(Error::NoGroup {
        preset: source.preset,
        group: source.group,
    })
}

/// Writes `v` at `at`.
pub(super) fn put<const N: usize>(b: &mut [u8], at: usize, v: [u8; N]) -> R<()> {
    Ok(le::put(b, at, &v)?)
}

/// `v` as Valet's half float (`f_half`): 0 up to 0.0001, the most past 60000.
pub(super) fn half(v: f32) -> u16 {
    if v.is_nan() || v <= HALF_LEAST {
        return 0;
    }
    let u = v.to_bits() + HALF_ROUND;
    let exponent = i64::from(u >> FLOAT_MANTISSA_BITS) - i64::from(REBIAS);
    if exponent > HALF_EXPONENT_MOST {
        return HALF_MOST;
    }
    if exponent < 1 {
        return 0;
    }
    let bits = (exponent << HALF_MANTISSA_BITS) | i64::from((u >> MANTISSA_SHIFT) & HALF_MANTISSA);
    u16::try_from(bits).unwrap_or(HALF_MOST)
}

/// Valet's half float `h` as a float (`f_whole`): no sign, 0 for none.
pub(super) fn whole(h: u16) -> f32 {
    if h & HALF_EXPONENT == 0 {
        return 0.0;
    }
    f32::from_bits(((u32::from(h) & HALF_BITS) << MANTISSA_SHIFT) + (REBIAS << FLOAT_MANTISSA_BITS))
}

/// Sets `lamp`'s values in `row`, a light row, as Valet sets them in the light made from it
/// (`f_made`); its haze scaled by `haze` unless that is 1.
pub(super) fn set(row: &mut [u8], lamp: &Lamp, haze: f32) -> R<()> {
    put(row, LUMENS, lamp.lumens.to_le_bytes())?;
    put(row, REACH, lamp.reach.to_le_bytes())?;
    put(row, ALONG, half(lamp.size.along).to_le_bytes())?;
    put(row, ACROSS, half(lamp.size.across).to_le_bytes())?;
    let mut flags = Words(row).u32(FLAGS).unwrap_or_default();
    if lamp.smoke == Smoke::Passes {
        flags |= NOT_ON_SMOKE;
    }
    put(row, FLAGS, (flags & !CUTTING_PLANE).to_le_bytes())?;
    if (haze - 1.0).abs() > f32::EPSILON {
        for at in HAZE {
            let h = Words(row).u16(at).unwrap_or_default();
            put(row, at, half(whole(h) * haze).to_le_bytes())?;
        }
    }
    Ok(())
}

/// A preset group a lamp takes its lights from: the lamp (its place in [`Lamps::lamps`]), and the
/// preset and group its row names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Source {
    pub(super) lamp: usize,
    pub(super) preset: u64,
    pub(super) group: u32,
}
