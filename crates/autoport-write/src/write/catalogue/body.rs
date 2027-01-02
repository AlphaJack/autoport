//! A Vehicle Forge package's own body over its donor's rows ([`Body`]).
//!
//! Ported from Vehicle Forge (GPL-3.0, <https://github.com/zexrox/vehicle-forge>, `b1e9ac9`):
//! `research/startup_family.py` `extend`, its `own_body` path, with `attachment_filters`,
//! `component_choices`, `native_plate_parts`, `wheel_choices`, `replaced_wheel_parts` and
//! `deviant_front_group`. Vehicle Forge finds the pools by their directory index on the table it
//! pins; here they are found by type tag where pools can grow, and the fields checked in the
//! table's schema. What it reads of its own linked component catalogue (`early_info`) is the car
//! copy's class file here, so no pool is added.

use std::collections::{BTreeMap, BTreeSet};

use super::added::{Additions, counts, new_keys};
use super::vehicles::Vehicle;
use super::words::{Pooled, reference, usize_at};
use super::{
    APPEARANCE, ARRAY_COUNT, ARRAY_REF, AddOn, Error, GROUP, KEY, Kind, POOL_HASHES, PRESET,
    PRESET_PARENT, R, Row, Spec, Table, U32,
};
use autoport_ir::hash::{joaat_exact, name_hash};
use autoport_ir::ir::catalogue::{Body, Induction};
use autoport_ir::le::{put32, put64, u32_at, u64_at};

/// A body visual: its key, and the model it draws (64-bit name hash).
pub(super) const VISUAL: Spec = Spec {
    what: "body visual",
    tag: 0x77F2_B89E,
    size: 48,
    fields: &[(KEY, Kind::Hash), (VISUAL_MODEL, Kind::Hash64)],
};
const VISUAL_MODEL: usize = 32;
/// A part: its key, its slot, and the visuals it is made of (`elements`).
pub(super) const PART: Spec = Spec {
    what: "part",
    tag: 0x0CAE_F606,
    size: 72,
    fields: &[
        (KEY, Kind::Hash),
        (PART_SLOT, Kind::Hash),
        (PART_ELEMENTS, Kind::Hashes),
    ],
};
const PART_SLOT: usize = 12;
const PART_ELEMENTS: usize = 32;
/// A slot's weighted choices in a preset (its slot at +0).
pub(super) const CHOICE: Spec = Spec {
    what: "component choice",
    tag: 0x3AAC_E08D,
    size: 64,
    fields: &[(CHOICE_WEIGHTS, Kind::Structs(WEIGHT.tag))],
};
const CHOICE_WEIGHTS: usize = 8;
/// A weighted part: its key (+0), its weight (`f32`).
pub(super) const WEIGHT: Spec = Spec {
    what: "weighted part",
    tag: 0x6442_E507,
    size: 8,
    fields: &[],
};
/// The parts an appearance has installed, a group's parts, a preset's slot choices.
const APPEARANCE_PARTS: usize = 32;
const GROUP_PARTS: usize = 40;
const PRESET_CHOICES: usize = 48;
/// The appearance flag the deviant's default spawn checks (`+0x83`, a `bool`).
const FALLBACK: usize = 131;
const FALLBACK_BIT: u8 = 1;

/// Slot keys Vehicle Forge pins on 1.0.2.1: the plate (`PLATE_GROUP`), the Phoenix's blowers
/// (`INDUCTION_GROUP`) and the deviant's front (`FRONT_GROUP`).
const PLATE_SLOT: u32 = 0xA239_AC32;
const INDUCTION_SLOT: u32 = 0xDA2A_A669;
const FRONT_SLOT: u32 = 0xE7A4_B1F5;
/// The deviant's three front parts, each a bumper and grille of one damage variant.
const DEVIANT_FRONT: [u32; 3] = [0xBDF5_723A, 0xB433_5EB6, 0xA148_B8E1];
const DEVIANT: &str = "deviant";
const PHOENIX: &str = "phoenix";
/// The Phoenix's induction base, whose blower assemblies `omitVisuals` can take off.
const INDUCTION_BASE: &str = "phoenix_induction_hrmu_base_a";
/// The donor's damage option visuals (`<donor>_dmg_mod_<part>_<001..003>`) and roof, whose
/// one-visual parts the own body leaves out.
const DAMAGE_PARTS: [&str; 6] = [
    "bumper_f", "bumper_r", "bonnet", "boot", "wing_lf", "wing_rf",
];
const DAMAGE_VARIANTS: u32 = 3;
const ROOF: &str = "roof";
/// The key of the choice of nothing, and its full weight.
const NULL: &str = "null";
const FULL: f32 = 100.0;

/// The wheel families' slot suffixes, and the stock names Vehicle Forge adds to each family
/// (`wheel_choices`): `<family without s>_<pattern>_<001..limit><suffix>`.
const WHEEL_SUFFIXES: [&str; 3] = ["", "_rear", "_front"];
const WHEEL_PATTERNS: [(&str, &[&str], u32); 4] = [
    (
        "rims",
        &[
            "uni_steel",
            "uni_70_sports",
            "uni_80_sports",
            "uni_90_sports",
            "highend",
            "street",
            "lowrider",
            "muscle",
            "offroad",
            "truck",
        ],
        45,
    ),
    (
        "tyres",
        &[
            "car", "muscle", "drag", "lowrider", "offroad", "race", "truck",
        ],
        2,
    ),
    ("brakediscs", &["std", "sport", "drum", "race"], 3),
    ("calipers", &["2pot", "4pot", "6pot"], 3),
];
/// Calipers outside every weighted group (`FIXED_REAR_CALIPER` among them).
const FIXED_CALIPERS: (&str, u32) = ("caliper_drum_rear", 0x84D3_4F89);
const CALIPERS: &str = "calipers";
/// The families a wheel selection has both of.
const ROLLING: [&str; 2] = ["rims", "tyres"];

/// The pools an own body adds to.
pub(super) struct Pools {
    visual: usize,
    part: usize,
    weights: usize,
    choices: usize,
}

impl Pools {
    /// The pools of [`VISUAL`], [`PART`], [`WEIGHT`] and [`CHOICE`] where pools can grow, the
    /// row types and the arrays of the rows cloned checked.
    pub(super) fn find(t: &Table<'_>, area: &[usize]) -> R<Self> {
        for s in [&VISUAL, &PART, &CHOICE, &WEIGHT] {
            t.check(s)?;
        }
        t.check_fields(
            APPEARANCE.what,
            APPEARANCE.tag,
            &[(APPEARANCE_PARTS, Kind::Hashes)],
        )?;
        t.check_fields(GROUP.what, GROUP.tag, &[(GROUP_PARTS, Kind::Hashes)])?;
        t.check_fields(
            PRESET.what,
            PRESET.tag,
            &[(PRESET_CHOICES, Kind::Structs(CHOICE.tag))],
        )?;
        Ok(Self {
            visual: t.target(area, VISUAL.tag, VISUAL.what)?,
            part: t.target(area, PART.tag, PART.what)?,
            weights: t.target(area, WEIGHT.tag, WEIGHT.what)?,
            choices: t.target(area, CHOICE.tag, CHOICE.what)?,
        })
    }
}

/// Where an array's elements are: its `cap` and `count` words, and the byte offset of the first.
struct Array {
    cap: usize,
    count: usize,
    start: usize,
}

/// The elements of an array: their size and the tag of their pool.
#[derive(Clone, Copy)]
struct Of {
    stride: usize,
    tag: u32,
}

const KEYS: Of = Of {
    stride: U32,
    tag: POOL_HASHES,
};
const CHOICES: Of = Of {
    stride: CHOICE.size,
    tag: CHOICE.tag,
};
const WEIGHTS: Of = Of {
    stride: WEIGHT.size,
    tag: WEIGHT.tag,
};

/// The array whose `cap` word is at `at` in `row`; an empty one reads as no elements.
fn array(t: &Table<'_>, row: &[u8], at: usize, of: Of) -> R<Array> {
    let cap = usize_at(row, at)?;
    let count = usize_at(row, at + ARRAY_COUNT)?;
    if count == 0 {
        return Ok(Array {
            cap,
            count,
            start: 0,
        });
    }
    let r = u64_at(row, at + ARRAY_REF)?;
    let (pool, start) = t.address(r, of.stride * cap)?;
    if t.blocks[pool].tag != of.tag || count > cap {
        return Err(Error::NotKeyList);
    }
    Ok(Array { cap, count, start })
}

/// The first `count` keys of the key array at `at` in `row`.
fn keys(t: &Table<'_>, row: &[u8], at: usize) -> R<Vec<u32>> {
    let a = array(t, row, at, KEYS)?;
    (0..a.count)
        .map(|k| u32_at(t.b, a.start + U32 * k).map_err(Error::from))
        .collect()
}

/// A key of each element of `a`, a `stride`-byte array of [`Of`]'s kind (its key at +0).
fn element_keys(t: &Table<'_>, a: &Array, stride: usize) -> R<Vec<u32>> {
    (0..a.count)
        .map(|k| u32_at(t.b, a.start + stride * k).map_err(Error::from))
        .collect()
}

/// Which wheel family each wheel slot is (`WHEEL_GROUPS`).
fn wheel_slots() -> BTreeMap<u32, &'static str> {
    WHEEL_PATTERNS
        .iter()
        .flat_map(|(family, ..)| {
            WHEEL_SUFFIXES
                .iter()
                .map(move |s| (joaat_exact(&format!("{family}{s}")), *family))
        })
        .collect()
}

/// Every slot's choices in the table's presets, whoever has them (`component_choices`).
fn slot_choices(t: &Table<'_>) -> R<BTreeMap<u32, BTreeSet<u32>>> {
    let mut out: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for (_, _, row) in t.rows(&CHOICE)? {
        let a = array(t, row, CHOICE_WEIGHTS, WEIGHTS)?;
        if a.count == 0 {
            continue;
        }
        out.entry(u32_at(row, 0)?)
            .or_default()
            .extend(element_keys(t, &a, WEIGHT.size)?);
    }
    Ok(out)
}

/// The parts of each wheel family (`wheel_choices`): its slots' choices and the stock names.
fn wheel_families(
    choices: &BTreeMap<u32, BTreeSet<u32>>,
    null: u32,
) -> R<BTreeMap<&'static str, BTreeSet<u32>>> {
    let slots = wheel_slots();
    let mut families: BTreeMap<&str, BTreeSet<u32>> = BTreeMap::new();
    for (slot, family) in &slots {
        let all = families.entry(*family).or_default();
        all.extend(choices.get(slot).into_iter().flatten());
    }
    for (family, patterns, limit) in WHEEL_PATTERNS {
        let one = family.strip_suffix('s').unwrap_or(family);
        let all = families.entry(family).or_default();
        for p in patterns {
            for i in 1..=limit {
                for s in WHEEL_SUFFIXES {
                    all.insert(joaat_exact(&format!("{one}_{p}_{i:03}{s}")));
                }
            }
        }
    }
    let calipers = families.entry(CALIPERS).or_default();
    calipers.insert(joaat_exact(FIXED_CALIPERS.0));
    calipers.insert(FIXED_CALIPERS.1);
    let mut known = BTreeSet::new();
    for all in families.values_mut() {
        all.remove(&null);
        known.extend(all.iter().copied());
    }
    let other = choices
        .iter()
        .filter(|(slot, _)| !slots.contains_key(*slot))
        .any(|(_, c)| !c.is_disjoint(&known));
    if other {
        return Err(Error::OwnBody("wheel parts in other slots too"));
    }
    Ok(families)
}

/// A new row, and where it holds references to new bytes.
pub(super) type Fixed = (Vec<u8>, Vec<usize>);

/// The donor rows an own body takes, and what it changes in them.
pub(super) struct Owned {
    /// The new body visual and part rows' references, for the root vector.
    pub(super) refs: Vec<u64>,
    /// The group with its parts array, the one appearance, the presets kept; their references
    /// to new bytes at these offsets.
    pub(super) group: Fixed,
    pub(super) appearance: Fixed,
    pub(super) presets: Vec<Fixed>,
}

/// What an own body is built from: the add-on, its donor's rows, the new keys of those rows.
pub(super) struct Inputs<'a> {
    pub(super) add: &'a AddOn,
    pub(super) body: &'a Body,
    pub(super) donor: &'a Vehicle,
    pub(super) ids: &'a mut BTreeMap<u32, u32>,
    pub(super) reserved: &'a BTreeSet<u32>,
}

/// A key and the one that takes its place.
#[derive(Clone, Copy)]
struct Swap {
    old: u32,
    new: u32,
}

impl Swap {
    /// `key`, or the one that takes its place.
    const fn apply(self, key: u32) -> u32 {
        if key == self.old { self.new } else { key }
    }
}

/// `keys` with `swap` done where `swap.old` is, once, and those of `remove`, all there, left out.
fn swapped(keys: &[u32], swap: Swap, remove: &BTreeSet<u32>) -> R<Vec<u32>> {
    if keys.iter().filter(|&&k| k == swap.old).count() != 1 {
        return Err(Error::OwnBody("the body is not in its list once"));
    }
    let kept: Vec<u32> = keys
        .iter()
        .filter(|k| !remove.contains(*k))
        .map(|&k| swap.apply(k))
        .collect();
    if keys.len() - kept.len() != remove.len() {
        return Err(Error::OwnBody("an attachment that is not on the body part"));
    }
    Ok(kept)
}

/// The key array at `at` in `row` copied to new bytes with `swap` done, and set in `row`: its
/// whole capacity, as Vehicle Forge copies it, or only the keys kept when `remove` takes some out.
fn copy_keys(
    t: &Table<'_>,
    adds: &mut Additions,
    into: (usize, &mut [u8]),
    at: usize,
    change: (Swap, &BTreeSet<u32>),
) -> R<()> {
    let (hashes, row) = into;
    let (swap, remove) = change;
    let a = array(t, row, at, KEYS)?;
    let all: Vec<u32> = (0..a.cap)
        .map(|k| u32_at(t.b, a.start + U32 * k))
        .collect::<Result<_, _>>()?;
    let (used, spare) = all.split_at(a.count);
    let mut kept = swapped(used, swap, remove)?;
    if !remove.is_empty() {
        return put_keys(t, adds, (hashes, row), at, &kept);
    }
    kept.extend(spare);
    let bytes: Vec<u8> = kept.iter().flat_map(|k| k.to_le_bytes()).collect();
    let r = adds.add(t, hashes, &bytes)?;
    put64(row, at + ARRAY_REF, r)?;
    Ok(())
}

/// `keys` as a new array in the key pool, set at `at` in `row`: its words and reference.
fn put_keys(
    t: &Table<'_>,
    adds: &mut Additions,
    pools: (usize, &mut [u8]),
    at: usize,
    keys: &[u32],
) -> R<()> {
    let (hashes, row) = pools;
    let bytes: Vec<u8> = keys.iter().flat_map(|k| k.to_le_bytes()).collect();
    let r = adds.add(t, hashes, &bytes)?;
    let n = u32::try_from(keys.len()).map_err(|_| Error::TooManyRows)?;
    put32(row, at, n)?;
    put32(row, at + ARRAY_COUNT, n)?;
    put64(row, at + ARRAY_REF, r)?;
    Ok(())
}

/// The keys of the body visuals that draw `model` (a 64-bit name hash).
fn visuals_of(visuals: &[Row<'_>], model: u64) -> R<Vec<u32>> {
    let mut out = Vec::new();
    for (_, _, row) in visuals {
        if u64_at(row, VISUAL_MODEL)? == model {
            out.push(u32_at(row, KEY)?);
        }
    }
    Ok(out)
}

/// The one row of `rows`, or `what` is wrong.
const fn only<'a>(rows: &[&'a [u8]], what: &'static str) -> R<&'a [u8]> {
    let [row] = rows else {
        return Err(Error::OwnBody(what));
    };
    Ok(*row)
}

/// The donor's one body visual row: the visual that draws the donor's model.
fn body_visual<'a>(visuals: &[Row<'a>], donor: &str) -> R<&'a [u8]> {
    let body_rows: Vec<&[u8]> = visuals
        .iter()
        .filter(|row| u64_at(row.2, VISUAL_MODEL).is_ok_and(|model| model == name_hash(donor)))
        .map(|row| row.2)
        .collect();
    only(&body_rows, "the donor has not one body visual")
}

/// The donor's one body part row: the part made of the body `visual`.
fn body_part<'a>(t: &Table<'_>, parts: &[Row<'a>], visual: u32) -> R<&'a [u8]> {
    let mut part_rows = Vec::new();
    for (_, _, row) in parts {
        if keys(t, row, PART_ELEMENTS)?.contains(&visual) {
            part_rows.push(*row);
        }
    }
    only(&part_rows, "the donor has not one body part")
}

/// The attachments `body.omit` takes off the body part: each the donor's visual once.
fn omitted(visuals: &[Row<'_>], donor: &str, body: &Body) -> R<BTreeSet<u32>> {
    let mut remove = BTreeSet::new();
    for attachment in &body.omit {
        let found = visuals_of(visuals, name_hash(&format!("{donor}_{attachment}")))?;
        if found.len() != 1 {
            return Err(Error::OwnBody("an attachment that is not the donor's once"));
        }
        remove.extend(found);
    }
    Ok(remove)
}

/// The donor's body visual and part rows, and their keys' swaps to the own body's.
struct DonorBody<'a> {
    visual_row: &'a [u8],
    part_row: &'a [u8],
    visual: Swap,
    part: Swap,
}

/// The donor's body from its visual row: its part, and the new keys of both (kept in `ids`, none
/// of `reserved`).
fn donor_body<'a>(
    t: &Table<'_>,
    rows: (&'a [u8], &[Row<'a>]),
    name: &str,
    known: (&mut BTreeMap<u32, u32>, &BTreeSet<u32>),
) -> R<DonorBody<'a>> {
    let (visual_row, parts) = rows;
    let (ids, reserved) = known;
    let visual = u32_at(visual_row, KEY)?;
    let part_row = body_part(t, parts, visual)?;
    let part = u32_at(part_row, KEY)?;
    let taken: BTreeSet<u32> = reserved.iter().chain(ids.values()).copied().collect();
    let more = new_keys(t.b, name, &[visual, part], &taken)?;
    ids.extend(more);
    Ok(DonorBody {
        visual_row,
        part_row,
        visual: Swap {
            old: visual,
            new: ids[&visual],
        },
        part: Swap {
            old: part,
            new: ids[&part],
        },
    })
}

/// The own body's visual and part rows added, the part without `remove`: their references.
fn add_body_rows(
    t: &Table<'_>,
    adds: &mut Additions,
    to: (&Pools, usize),
    from: (&DonorBody<'_>, &BTreeSet<u32>),
    name: &str,
) -> R<Vec<u64>> {
    let (pools, hashes) = to;
    let (body, remove) = from;
    let mut refs = Vec::new();
    let mut row = body.visual_row.to_vec();
    put32(&mut row, KEY, body.visual.new)?;
    put64(&mut row, VISUAL_MODEL, name_hash(name))?;
    refs.push(adds.add(t, pools.visual, &row)?);
    let mut row = body.part_row.to_vec();
    put32(&mut row, KEY, body.part.new)?;
    copy_keys(
        t,
        adds,
        (hashes, &mut row),
        PART_ELEMENTS,
        (body.visual, remove),
    )?;
    let part_ref = PART_ELEMENTS + ARRAY_REF;
    refs.push(adds.add_row(t, pools.part, &row, &[part_ref])?);
    Ok(refs)
}

/// The donor's parts the own body leaves out of its appearance and presets: those of one damage
/// option or roof visual, the Phoenix's blowers when `body.induction` is off, and how many visuals
/// each part has.
struct Left {
    options: BTreeSet<u32>,
    roofs: BTreeSet<u32>,
    counts_of: BTreeMap<u32, usize>,
}

/// The donor's damage option visuals (`<donor>_dmg_mod_<part>_<001..003>`).
fn damaged(visuals: &[Row<'_>], donor: &str) -> R<BTreeSet<u32>> {
    let damage: BTreeSet<u64> = DAMAGE_PARTS
        .iter()
        .flat_map(|part| {
            (1..=DAMAGE_VARIANTS).map(move |i| name_hash(&format!("{donor}_dmg_mod_{part}_{i:03}")))
        })
        .collect();
    let mut damaged = BTreeSet::new();
    for (_, _, row) in visuals {
        if damage.contains(&u64_at(row, VISUAL_MODEL)?) {
            damaged.insert(u32_at(row, KEY)?);
        }
    }
    Ok(damaged)
}

/// The Phoenix's blower assemblies: the induction slot's parts on its induction base.
fn blowers(t: &Table<'_>, rows: (&[Row<'_>], &[Row<'_>])) -> R<BTreeSet<u32>> {
    let (visuals, parts) = rows;
    let bases = visuals_of(visuals, name_hash(INDUCTION_BASE))?;
    let [base] = bases.as_slice() else {
        return Err(Error::OwnBody(
            "the Phoenix's induction base is not there once",
        ));
    };
    let mut blowers = BTreeSet::new();
    for (_, _, row) in parts {
        if u32_at(row, PART_SLOT)? == INDUCTION_SLOT && keys(t, row, PART_ELEMENTS)?.contains(base)
        {
            blowers.insert(u32_at(row, KEY)?);
        }
    }
    if blowers.is_empty() {
        return Err(Error::OwnBody("no blower assemblies of the Phoenix"));
    }
    Ok(blowers)
}

/// The parts of one damage option or roof visual, and the blowers (see [`Left`]).
fn left_out(t: &Table<'_>, rows: (&[Row<'_>], &[Row<'_>]), donor: &str, body: &Body) -> R<Left> {
    let (visuals, parts) = rows;
    let damaged = damaged(visuals, donor)?;
    let roof_visuals: BTreeSet<u32> = visuals_of(visuals, name_hash(&format!("{donor}_{ROOF}")))?
        .into_iter()
        .collect();
    let (mut options, mut roofs) = (BTreeSet::new(), BTreeSet::new());
    let mut counts_of = BTreeMap::new();
    for (_, _, row) in parts {
        let key = u32_at(row, KEY)?;
        let elements = usize_at(row, PART_ELEMENTS + ARRAY_COUNT)?;
        counts_of.insert(key, elements);
        if elements == 1 {
            let only = keys(t, row, PART_ELEMENTS)?[0];
            if damaged.contains(&only) {
                options.insert(key);
            }
            if roof_visuals.contains(&only) {
                roofs.insert(key);
            }
        }
    }
    if body.induction == Induction::Off {
        options.extend(blowers(t, rows)?);
    }
    Ok(Left {
        options,
        roofs,
        counts_of,
    })
}

/// The plate slot's parts but nothing (`native_plate_parts`): no other slot may choose them.
fn own_plates(choices: &BTreeMap<u32, BTreeSet<u32>>, null: u32) -> R<BTreeSet<u32>> {
    let mut plates = choices.get(&PLATE_SLOT).cloned().unwrap_or_default();
    plates.remove(&null);
    let shared = choices
        .iter()
        .any(|(slot, chosen)| *slot != PLATE_SLOT && !chosen.is_disjoint(&plates));
    if plates.is_empty() || shared {
        return Err(Error::OwnBody("no plate choices of their own"));
    }
    Ok(plates)
}

/// The appearance with the fewest donor parts besides the body `part`, and the parts it installs.
fn fewest_parts<'a>(
    t: &Table<'_>,
    appearances: &'a [Vec<u8>],
    donor: &str,
    part: u32,
    counts_of: &BTreeMap<u32, usize>,
) -> R<(&'a Vec<u8>, Vec<u32>)> {
    let mut candidates = Vec::new();
    for look in appearances {
        let installed = keys(t, look, APPEARANCE_PARTS)?;
        let fallback = donor != DEVIANT || look[FALLBACK] & FALLBACK_BIT != 0;
        if fallback && installed.iter().filter(|&&k| k == part).count() == 1 {
            let drawn: usize = installed
                .iter()
                .filter(|&&k| k != part)
                .map(|k| counts_of.get(k).copied().unwrap_or(0))
                .sum();
            candidates.push(((drawn, installed.len()), look, installed));
        }
    }
    if donor == DEVIANT && candidates.len() != 1 {
        return Err(Error::OwnBody("not one fallback appearance of the deviant"));
    }
    let Some((_, appearance, installed)) =
        candidates.into_iter().min_by_key(|candidate| candidate.0)
    else {
        return Err(Error::OwnBody("no appearance with the body part"));
    };
    Ok((appearance, installed))
}

/// The donor's rims, tyres and other wheel parts of `body.wheels` that `installed` has
/// (`replaced_wheel_parts`).
fn replaced_wheels(
    body: &Body,
    families: &BTreeMap<&str, BTreeSet<u32>>,
    installed: &[u32],
) -> R<BTreeSet<u32>> {
    let mut replaced = BTreeSet::new();
    if !body.wheels.is_empty() {
        let has = |family: &str| {
            families
                .get(family)
                .is_some_and(|all| installed.iter().any(|k| all.contains(k)))
        };
        if !ROLLING.into_iter().all(has) {
            return Err(Error::OwnBody("no donor rims and tyres to replace"));
        }
        for family in &body.wheels {
            let all = families.get(family.as_str()).cloned().unwrap_or_default();
            replaced.extend(installed.iter().filter(|k| all.contains(*k)));
        }
    }
    Ok(replaced)
}

/// `installed` without the parts of `gone`, the body part swapped.
fn kept_parts(installed: &[u32], part: Swap, gone: &[&BTreeSet<u32>]) -> Vec<u32> {
    let gone: BTreeSet<u32> = gone.iter().flat_map(|set| set.iter()).copied().collect();
    installed
        .iter()
        .filter(|k| !gone.contains(*k))
        .map(|&k| part.apply(k))
        .collect()
}

/// The reference of the stock choice of nothing at full weight, in the weights pool.
fn nothing_ref(t: &Table<'_>, pools: &Pools, null: u32) -> R<u64> {
    let nothing = [null.to_le_bytes(), FULL.to_le_bytes()].concat();
    let weights_pool = t.blocks[pools.weights];
    let stock_weights = &t.b[weights_pool.at..weights_pool.at + weights_pool.size];
    let nothing_at = (0..stock_weights.len())
        .step_by(WEIGHT.size)
        .find(|&o| stock_weights[o..].starts_with(&nothing))
        .ok_or(Error::OwnBody("no choice of nothing"))?;
    reference(Pooled {
        pool: pools.weights + 1,
        offset: nothing_at,
    })
}

/// What the presets' choices are checked and set against.
struct Choosing<'a> {
    donor: &'a str,
    body: &'a Body,
    null: u32,
    part: Swap,
    front: BTreeSet<u32>,
    plates: &'a BTreeSet<u32>,
    left: &'a Left,
    wheel_slots: BTreeMap<u32, &'static str>,
    nothing_ref: u64,
    weights: usize,
}

impl Choosing<'_> {
    /// Whether `slot` is of a wheel family the car has its own models of.
    fn own_wheels(&self, slot: u32) -> bool {
        self.wheel_slots
            .get(&slot)
            .is_some_and(|family| self.body.wheels.iter().any(|own| own.as_str() == *family))
    }
}

/// A preset's choices as the own body has them, when it has any.
struct Choices {
    slots: Vec<u8>,
    /// Where `slots` refers to new bytes.
    fixes: Vec<usize>,
    changed: bool,
    /// Whether a choice is the body part.
    binds: bool,
}

/// The choice at `at` in `choices.slots`: set to nothing where the own body leaves its parts out
/// (an optional roof or damage, the plate, the deviant's front, the own wheels), or the body part
/// swapped in new weights.
fn own_choice(
    t: &Table<'_>,
    adds: &mut Additions,
    c: &Choosing<'_>,
    choices: &mut Choices,
    at: usize,
) -> R<()> {
    let slots = &mut choices.slots;
    let weighted = array(t, &slots[at..at + CHOICE.size], CHOICE_WEIGHTS, WEIGHTS)?;
    if weighted.count == 0 {
        return Ok(());
    }
    let mut weights = t.b[weighted.start..weighted.start + WEIGHT.size * weighted.cap].to_vec();
    let chosen: BTreeSet<u32> = element_keys(t, &weighted, WEIGHT.size)?
        .into_iter()
        .collect();
    let drawn: BTreeSet<u32> = chosen.iter().copied().filter(|&k| k != c.null).collect();
    choices.binds |= chosen.contains(&c.part.old);
    let slot = u32_at(slots, at)?;
    let is_front = c.donor == DEVIANT && slot == FRONT_SLOT && !chosen.is_disjoint(&c.front);
    if is_front
        && chosen
            != c.front
                .iter()
                .copied()
                .chain([c.null])
                .collect::<BTreeSet<u32>>()
    {
        return Err(Error::OwnBody(
            "other bumper and grille choices of the deviant",
        ));
    }
    let plate = slot == PLATE_SLOT;
    if plate && !drawn.is_subset(c.plates) {
        return Err(Error::OwnBody("another plate choice"));
    }
    let optional = !drawn.is_empty()
        && (drawn.is_subset(&c.left.roofs)
            || (chosen.contains(&c.null) && drawn.is_subset(&c.left.options)));
    if is_front || plate || c.own_wheels(slot) || optional {
        put32(slots, at + CHOICE_WEIGHTS, 1)?;
        put32(slots, at + CHOICE_WEIGHTS + ARRAY_COUNT, 1)?;
        put64(slots, at + CHOICE_WEIGHTS + ARRAY_REF, c.nothing_ref)?;
        choices.changed = true;
        return Ok(());
    }
    let mut swapped_any = false;
    for k in 0..weighted.count {
        if u32_at(&weights, WEIGHT.size * k)? == c.part.old {
            put32(&mut weights, WEIGHT.size * k, c.part.new)?;
            swapped_any = true;
        }
    }
    if swapped_any {
        choices.changed = true;
        let added = adds.add(t, c.weights, &weights)?;
        put64(slots, at + CHOICE_WEIGHTS + ARRAY_REF, added)?;
        choices.fixes.push(at + CHOICE_WEIGHTS + ARRAY_REF);
    }
    Ok(())
}

/// `preset`'s choices, each through [`own_choice`]; none when it has no choices.
fn own_choices(
    t: &Table<'_>,
    adds: &mut Additions,
    c: &Choosing<'_>,
    preset: &[u8],
) -> R<Option<Choices>> {
    let set = array(t, preset, PRESET_CHOICES, CHOICES)?;
    if set.count == 0 {
        return Ok(None);
    }
    let mut choices = Choices {
        slots: t.b[set.start..set.start + CHOICE.size * set.cap].to_vec(),
        fixes: Vec::new(),
        changed: false,
        binds: false,
    };
    for j in 0..set.count {
        own_choice(t, adds, c, &mut choices, CHOICE.size * j)?;
    }
    Ok(Some(choices))
}

/// The presets: optional roof, damage, plate, front and own wheel choices set to nothing, those
/// that choose no body (or, the Phoenix's, a second body of one parent) left out where nothing
/// else refers to them.
fn own_presets(
    t: &Table<'_>,
    adds: &mut Additions,
    c: &Choosing<'_>,
    to: (&[Vec<u8>], usize),
) -> R<Vec<Fixed>> {
    let (stock, pool) = to;
    let preset_keys: BTreeSet<u32> = stock
        .iter()
        .map(|preset| u32_at(preset, KEY))
        .collect::<Result<_, _>>()?;
    let seen = counts(t.b, &preset_keys);
    let (mut presets, mut excluded, mut bodies) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    for preset in stock {
        let mut preset = preset.clone();
        let Some(choices) = own_choices(t, adds, c, &preset)? else {
            presets.push((preset, Vec::new()));
            continue;
        };
        let key = u32_at(&preset, KEY)?;
        let parent = u32_at(&preset, PRESET_PARENT)?;
        // the Phoenix keeps one body preset of each parent
        let redundant = !choices.binds || (c.donor == PHOENIX && bodies.contains(&parent));
        if redundant && seen.get(&key).copied().unwrap_or(0) == 1 {
            excluded.insert(key);
            continue;
        }
        if choices.binds {
            bodies.insert(parent);
        }
        let mut own_refs = Vec::new();
        if choices.changed {
            let added = adds.add_row(t, pool, &choices.slots, &choices.fixes)?;
            put64(&mut preset, PRESET_CHOICES + ARRAY_REF, added)?;
            own_refs.push(PRESET_CHOICES + ARRAY_REF);
        }
        presets.push((preset, own_refs));
    }
    let orphan = presets.iter().any(|(preset, _)| {
        u32_at(preset, PRESET_PARENT).is_ok_and(|parent| excluded.contains(&parent))
    });
    if bodies.is_empty() || orphan {
        return Err(Error::OwnBody(
            "no body preset, or one whose parent is left out",
        ));
    }
    Ok(presets)
}

/// The own body of `from.add` over its donor's rows: the body visual and part cloned, the group's
/// parts, the one appearance and the presets that choose the body.
pub(super) fn own(
    t: &Table<'_>,
    to: (&Pools, usize),
    from: Inputs<'_>,
    adds: &mut Additions,
) -> R<Owned> {
    let (pools, hashes) = to;
    let Inputs {
        add,
        body,
        donor: rows,
        ids,
        reserved,
    } = from;
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    let null = joaat_exact(NULL);
    let visuals = t.rows(&VISUAL)?;
    let body_row = body_visual(&visuals, donor)?;
    let parts = t.rows(&PART)?;
    let donor_body = donor_body(t, (body_row, &parts), name, (ids, reserved))?;
    let remove = omitted(&visuals, donor, body)?;
    let refs = add_body_rows(t, adds, to, (&donor_body, &remove), name)?;
    let mut group = rows.group.clone();
    copy_keys(
        t,
        adds,
        (hashes, &mut group),
        GROUP_PARTS,
        (donor_body.part, &BTreeSet::new()),
    )?;

    let left = left_out(t, (&visuals, &parts), donor, body)?;
    let choices = slot_choices(t)?;
    let plates = own_plates(&choices, null)?;
    let families = if body.wheels.is_empty() {
        BTreeMap::new()
    } else {
        wheel_families(&choices, null)?
    };

    let (appearance, installed) = fewest_parts(
        t,
        &rows.appearances,
        donor,
        donor_body.part.old,
        &left.counts_of,
    )?;
    let replaced = replaced_wheels(body, &families, &installed)?;
    let gone = [&left.roofs, &left.options, &plates, &replaced];
    let kept = kept_parts(&installed, donor_body.part, &gone);
    let mut appearance = appearance.clone();
    put_keys(t, adds, (hashes, &mut appearance), APPEARANCE_PARTS, &kept)?;

    let c = Choosing {
        donor,
        body,
        null,
        part: donor_body.part,
        front: DEVIANT_FRONT.into_iter().collect(),
        plates: &plates,
        left: &left,
        wheel_slots: wheel_slots(),
        nothing_ref: nothing_ref(t, pools, null)?,
        weights: pools.weights,
    };
    let presets = own_presets(t, adds, &c, (&rows.presets, pools.choices))?;
    Ok(Owned {
        refs,
        group: (group, vec![GROUP_PARTS + ARRAY_REF]),
        appearance: (appearance, vec![APPEARANCE_PARTS + ARRAY_REF]),
        presets,
    })
}
