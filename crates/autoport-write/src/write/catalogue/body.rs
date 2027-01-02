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
use super::words::{Pooled, put32, put64, reference, u32_at, u64_at, usize_at};
use super::{
    APPEARANCE, ARRAY_COUNT, ARRAY_REF, AddOn, Error, GROUP, KEY, Kind, POOL_HASHES, PRESET,
    PRESET_PARENT, R, Spec, Table, U32,
};
use crate::hash::{joaat_exact, name_hash};
use crate::ir::catalogue::{Body, Induction};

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

/// `keys` with `swap` done where `swap.old` is, once, and those of `remove`, all there, left out.
fn swapped(keys: &[u32], swap: Swap, remove: &BTreeSet<u32>) -> R<Vec<u32>> {
    if keys.iter().filter(|&&k| k == swap.old).count() != 1 {
        return Err(Error::OwnBody("the body is not in its list once"));
    }
    let kept: Vec<u32> = keys
        .iter()
        .filter(|k| !remove.contains(*k))
        .map(|&k| if k == swap.old { swap.new } else { k })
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

/// The own body of `from.add` over its donor's rows: the body visual and part cloned, the group's
/// parts, the one appearance and the presets that choose the body.
#[expect(
    clippy::too_many_lines,
    reason = "Vehicle Forge's one `own_body` pass, step by step"
)]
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
    let visual_of = |model: u64| -> R<Vec<u32>> {
        let mut out = Vec::new();
        for (_, _, row) in &visuals {
            if u64_at(row, VISUAL_MODEL)? == model {
                out.push(u32_at(row, KEY)?);
            }
        }
        Ok(out)
    };
    let body_rows: Vec<&[u8]> = visuals
        .iter()
        .filter(|row| u64_at(row.2, VISUAL_MODEL).is_ok_and(|model| model == name_hash(donor)))
        .map(|row| row.2)
        .collect();
    let [body_row] = body_rows.as_slice() else {
        return Err(Error::OwnBody("the donor has not one body visual"));
    };
    let visual = u32_at(body_row, KEY)?;
    let parts = t.rows(&PART)?;
    let mut part_rows = Vec::new();
    for (_, _, row) in &parts {
        if keys(t, row, PART_ELEMENTS)?.contains(&visual) {
            part_rows.push(*row);
        }
    }
    let [part_row] = part_rows.as_slice() else {
        return Err(Error::OwnBody("the donor has not one body part"));
    };
    let part = u32_at(part_row, KEY)?;
    let taken: BTreeSet<u32> = reserved.iter().chain(ids.values()).copied().collect();
    let more = new_keys(t.b, name, &[visual, part], &taken)?;
    ids.extend(more);
    let (new_visual, new_part) = (ids[&visual], ids[&part]);

    // the attachments taken off the body part
    let mut remove = BTreeSet::new();
    for attachment in &body.omit {
        let found = visual_of(name_hash(&format!("{donor}_{attachment}")))?;
        if found.len() != 1 {
            return Err(Error::OwnBody("an attachment that is not the donor's once"));
        }
        remove.extend(found);
    }
    let mut refs = Vec::new();
    let mut row = body_row.to_vec();
    put32(&mut row, KEY, new_visual)?;
    put64(&mut row, VISUAL_MODEL, name_hash(name))?;
    refs.push(adds.add(t, pools.visual, &row)?);
    let mut row = part_row.to_vec();
    put32(&mut row, KEY, new_part)?;
    let to_visual = Swap {
        old: visual,
        new: new_visual,
    };
    copy_keys(
        t,
        adds,
        (hashes, &mut row),
        PART_ELEMENTS,
        (to_visual, &remove),
    )?;
    let part_ref = PART_ELEMENTS + ARRAY_REF;
    refs.push(adds.add_row(t, pools.part, &row, &[part_ref])?);

    let mut group = rows.group.clone();
    let to_part = Swap {
        old: part,
        new: new_part,
    };
    copy_keys(
        t,
        adds,
        (hashes, &mut group),
        GROUP_PARTS,
        (to_part, &BTreeSet::new()),
    )?;

    // parts of one damage option or roof visual, and the blowers
    let damage: BTreeSet<u64> = DAMAGE_PARTS
        .iter()
        .flat_map(|part| {
            (1..=DAMAGE_VARIANTS).map(move |i| name_hash(&format!("{donor}_dmg_mod_{part}_{i:03}")))
        })
        .collect();
    let mut damaged = BTreeSet::new();
    for (_, _, row) in &visuals {
        if damage.contains(&u64_at(row, VISUAL_MODEL)?) {
            damaged.insert(u32_at(row, KEY)?);
        }
    }
    let roof_visuals: BTreeSet<u32> = visual_of(name_hash(&format!("{donor}_{ROOF}")))?
        .into_iter()
        .collect();
    let (mut options, mut roofs) = (BTreeSet::new(), BTreeSet::new());
    let mut counts_of = BTreeMap::new();
    for (_, _, row) in &parts {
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
        let bases = visual_of(name_hash(INDUCTION_BASE))?;
        let [base] = bases.as_slice() else {
            return Err(Error::OwnBody(
                "the Phoenix's induction base is not there once",
            ));
        };
        let mut blowers = BTreeSet::new();
        for (_, _, row) in &parts {
            if u32_at(row, PART_SLOT)? == INDUCTION_SLOT
                && keys(t, row, PART_ELEMENTS)?.contains(base)
            {
                blowers.insert(u32_at(row, KEY)?);
            }
        }
        if blowers.is_empty() {
            return Err(Error::OwnBody("no blower assemblies of the Phoenix"));
        }
        options.extend(blowers);
    }
    let choices = slot_choices(t)?;
    let mut plates = choices.get(&PLATE_SLOT).cloned().unwrap_or_default();
    plates.remove(&null);
    let shared = choices
        .iter()
        .any(|(slot, chosen)| *slot != PLATE_SLOT && !chosen.is_disjoint(&plates));
    if plates.is_empty() || shared {
        return Err(Error::OwnBody("no plate choices of their own"));
    }
    let families = if body.wheels.is_empty() {
        BTreeMap::new()
    } else {
        wheel_families(&choices, null)?
    };
    let wheel_slots = wheel_slots();
    let own_wheels = |slot: u32| {
        wheel_slots
            .get(&slot)
            .is_some_and(|family| body.wheels.iter().any(|own| own.as_str() == *family))
    };

    // the appearance with the fewest donor parts besides the body
    let mut candidates = Vec::new();
    for look in &rows.appearances {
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
    let gone: BTreeSet<u32> = roofs
        .iter()
        .chain(&options)
        .chain(&plates)
        .chain(&replaced)
        .copied()
        .collect();
    let kept: Vec<u32> = installed
        .iter()
        .filter(|k| !gone.contains(*k))
        .map(|&k| if k == part { new_part } else { k })
        .collect();
    let mut appearance = appearance.clone();
    put_keys(t, adds, (hashes, &mut appearance), APPEARANCE_PARTS, &kept)?;

    // the presets: optional roof, damage, plate, front and own wheel choices set to nothing
    let nothing = [null.to_le_bytes(), FULL.to_le_bytes()].concat();
    let weights_pool = t.blocks[pools.weights];
    let stock_weights = &t.b[weights_pool.at..weights_pool.at + weights_pool.size];
    let nothing_at = (0..stock_weights.len())
        .step_by(WEIGHT.size)
        .find(|&o| stock_weights[o..].starts_with(&nothing))
        .ok_or(Error::OwnBody("no choice of nothing"))?;
    let nothing_ref = reference(Pooled {
        pool: pools.weights + 1,
        offset: nothing_at,
    })?;
    let front: BTreeSet<u32> = DEVIANT_FRONT.into_iter().collect();
    let preset_keys: BTreeSet<u32> = rows
        .presets
        .iter()
        .map(|preset| u32_at(preset, KEY))
        .collect::<Result<_, _>>()?;
    let seen = counts(t.b, &preset_keys);
    let (mut presets, mut excluded, mut bodies) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    for preset in &rows.presets {
        let mut preset = preset.clone();
        let set = array(t, &preset, PRESET_CHOICES, CHOICES)?;
        if set.count == 0 {
            presets.push((preset, Vec::new()));
            continue;
        }
        let mut slots = t.b[set.start..set.start + CHOICE.size * set.cap].to_vec();
        let (mut changed, mut binds, mut fixes) = (false, false, Vec::new());
        for j in 0..set.count {
            let at = CHOICE.size * j;
            let weighted = array(t, &slots[at..at + CHOICE.size], CHOICE_WEIGHTS, WEIGHTS)?;
            if weighted.count == 0 {
                continue;
            }
            let mut weights =
                t.b[weighted.start..weighted.start + WEIGHT.size * weighted.cap].to_vec();
            let chosen: BTreeSet<u32> = element_keys(t, &weighted, WEIGHT.size)?
                .into_iter()
                .collect();
            let drawn: BTreeSet<u32> = chosen.iter().copied().filter(|&k| k != null).collect();
            binds |= chosen.contains(&part);
            let slot = u32_at(&slots, at)?;
            let is_front = donor == DEVIANT && slot == FRONT_SLOT && !chosen.is_disjoint(&front);
            if is_front
                && chosen
                    != front
                        .iter()
                        .copied()
                        .chain([null])
                        .collect::<BTreeSet<u32>>()
            {
                return Err(Error::OwnBody(
                    "other bumper and grille choices of the deviant",
                ));
            }
            let plate = slot == PLATE_SLOT;
            if plate && !drawn.is_subset(&plates) {
                return Err(Error::OwnBody("another plate choice"));
            }
            let optional = !drawn.is_empty()
                && (drawn.is_subset(&roofs)
                    || (chosen.contains(&null) && drawn.is_subset(&options)));
            if is_front || plate || own_wheels(slot) || optional {
                put32(&mut slots, at + CHOICE_WEIGHTS, 1)?;
                put32(&mut slots, at + CHOICE_WEIGHTS + ARRAY_COUNT, 1)?;
                put64(&mut slots, at + CHOICE_WEIGHTS + ARRAY_REF, nothing_ref)?;
                changed = true;
                continue;
            }
            let mut swapped_any = false;
            for k in 0..weighted.count {
                if u32_at(&weights, WEIGHT.size * k)? == part {
                    put32(&mut weights, WEIGHT.size * k, new_part)?;
                    swapped_any = true;
                }
            }
            if swapped_any {
                changed = true;
                let added = adds.add(t, pools.weights, &weights)?;
                put64(&mut slots, at + CHOICE_WEIGHTS + ARRAY_REF, added)?;
                fixes.push(at + CHOICE_WEIGHTS + ARRAY_REF);
            }
        }
        let key = u32_at(&preset, KEY)?;
        let parent = u32_at(&preset, PRESET_PARENT)?;
        // the Phoenix keeps one body preset of each parent
        let redundant = !binds || (donor == PHOENIX && bodies.contains(&parent));
        if redundant && seen.get(&key).copied().unwrap_or(0) == 1 {
            excluded.insert(key);
            continue;
        }
        if binds {
            bodies.insert(parent);
        }
        let mut own_refs = Vec::new();
        if changed {
            let added = adds.add_row(t, pools.choices, &slots, &fixes)?;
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
    Ok(Owned {
        refs,
        group: (group, vec![GROUP_PARTS + ARRAY_REF]),
        appearance: (appearance, vec![APPEARANCE_PARTS + ARRAY_REF]),
        presets,
    })
}
