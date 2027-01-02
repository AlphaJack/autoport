//! New vehicles cloned from their donors' rows into the table's pools, which grow or move to make
//! room, then read back.

use std::collections::{BTreeMap, BTreeSet};

use vicerpf_core::hash::joaat;

use super::added::{Additions, Room, new_keys, present};
use super::body;
use super::vehicles::{Vehicle, apply, dependency_arrays, find_vehicle};
use super::words::{Pooled, align16, pointer, reference, usize_of};
use super::{
    APPEARANCE, APPEARANCE_FAMILY, APPEARANCE_HANDLING, ARRAY_COUNT, ARRAY_REF, ARRAY_WORDS, AddOn,
    DIR_ENTRY, DIR_POINTER, DIR_SIZE, Error, GROUP, GROUP_MODEL, KEY, MODEL, MODEL_HANDLING,
    MODEL_NAME, POOL_HASHES, POOL_STRINGS, PRESET, PRESET_FAMILY, PRESET_HANDLING, PRESET_MODEL,
    PRESET_PARENT, R, REF_OFFSET_SHIFT, REF_POOL, ROOT_VECTOR, Readback, Table, U32, U64,
};
use autoport_ir::hash::name_hash;
use autoport_ir::ir::catalogue::Body;
use autoport_ir::ir::catalogue::Rows;
use autoport_ir::ir::catalogue::Value;
use autoport_ir::ir::s21::{Block, Fragment, Place};
use autoport_ir::le::{put32, put64, u32_at, u64_at};
use autoport_ir::vise;

/// The pools the writer appends to; those of an own body only when an add-on has one.
struct Targets {
    appearance: usize,
    preset: usize,
    group: usize,
    model: usize,
    strings: usize,
    hashes: usize,
    body: Option<body::Pools>,
}

/// How many appearances and presets an add-on has once cloned: its donor's, or those of its own
/// body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shape {
    appearances: usize,
    presets: usize,
}

/// The own body `add` asks for, if any ([`Rows::Body`]).
fn body_of(add: &AddOn) -> Option<&Body> {
    add.sets.iter().find_map(|s| match (&s.rows, &s.value) {
        (Rows::Body, Value::Body(b)) => Some(b),
        _ => None,
    })
}

/// The donor's model definition with the add-on's name and its dependency keys, copied with the
/// add-on's own `vehicleinfostr` (and `handlinginfo`).
fn clone_model(
    t: &Table<'_>,
    to: &Targets,
    add: &AddOn,
    from: &[u8],
    adds: &mut Additions,
) -> R<u64> {
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    let handling_id = (joaat(donor), joaat(name));
    let mut model = from.to_vec();
    let arrays = dependency_arrays(t, from)?;
    let (pool, lo) = arrays
        .iter()
        .map(|a| a.1)
        .min_by_key(|a| a.1)
        .ok_or_else(|| Error::NoDependencies(donor.to_owned()))?;
    let words: usize = arrays.iter().map(|a| a.2).sum();
    let hi = arrays.iter().map(|a| a.1.1 + U32 * a.2).max().unwrap_or(lo);
    if arrays.iter().any(|a| a.1.0 != pool) || hi - lo != U32 * words {
        return Err(Error::NotOneAllocation(donor.to_owned()));
    }
    let mut payload = t.b[lo..hi].to_vec();
    let mut swap = |old: &str, new: &str| -> R<()> {
        let (old, new) = (joaat(old), joaat(new));
        let at: Vec<usize> = (0..words)
            .filter(|k| u32_at(&payload, U32 * k).is_ok_and(|v| v == old))
            .collect();
        let [k] = at.as_slice() else {
            return Err(Error::Dependency {
                donor: donor.to_owned(),
                key: old,
            });
        };
        put32(&mut payload, U32 * k, new)?;
        Ok(())
    };
    swap(
        &format!("{donor}/vehicleinfostr"),
        &format!("{name}_vehicleinfostr"),
    )?;
    if add.handling {
        if u32_at(&model, MODEL_HANDLING)? != handling_id.0 {
            return Err(Error::HandlingId(donor.to_owned()));
        }
        put32(&mut model, MODEL_HANDLING, handling_id.1)?;
        swap(
            &format!("{donor}/handlinginfo"),
            &format!("{name}_handlinginfo"),
        )?;
    }
    let base = adds.add(t, to.hashes, &payload)?;
    for (field, (_, at), _) in &arrays {
        put64(
            &mut model,
            field + ARRAY_REF,
            base + (((at - lo) as u64) << REF_OFFSET_SHIFT),
        )?;
    }
    apply(t, &MODEL, Rows::Model, &add.sets, &mut model)?;
    let mut text = name.as_bytes().to_vec();
    text.push(0);
    let name_ref = adds.add(t, to.strings, &text)?;
    put64(&mut model, MODEL_NAME, name_ref)?;
    let refs: Vec<usize> = arrays
        .iter()
        .map(|(field, ..)| field + ARRAY_REF)
        .chain([MODEL_NAME])
        .collect();
    adds.add_row(t, to.model, &model, &refs)
}

/// Fails unless `name` is a valid name whose hashes no row of the table has yet.
fn check_name(t: &Table<'_>, name: &str) -> R<()> {
    if !vise::changeset::valid_name(name) {
        return Err(Error::InvalidName(name.to_owned()));
    }
    let key = name_hash(name).to_le_bytes();
    if t.b.windows(key.len()).any(|w| w == key)
        || !present(t.b, &BTreeSet::from([joaat(name)])).is_empty()
    {
        return Err(Error::HashTaken(name.to_owned()));
    }
    Ok(())
}

/// The donor rows an add-on clones, each with the offsets of its references to new bytes, and
/// the references of the new rows of its own body.
struct DonorRows {
    refs: Vec<u64>,
    appearances: Vec<body::Fixed>,
    presets: Vec<body::Fixed>,
    group: body::Fixed,
}

/// The donor rows `add` clones: `from`'s, or those of its own body (see [`body::own`]), whose
/// new keys go in `known`'s map.
fn donor_rows(
    t: &Table<'_>,
    to: &Targets,
    add: &AddOn,
    from: &Vehicle,
    adds: &mut Additions,
    known: (&mut BTreeMap<u32, u32>, &BTreeSet<u32>),
) -> R<DonorRows> {
    let (ids, reserved) = known;
    // each row with the offsets of its references to new bytes
    let no_refs = |rows: &[Vec<u8>]| -> Vec<body::Fixed> {
        rows.iter().map(|r| (r.clone(), Vec::new())).collect()
    };
    match (body_of(add), &to.body) {
        (None, _) => Ok(DonorRows {
            refs: Vec::new(),
            appearances: no_refs(&from.appearances),
            presets: no_refs(&from.presets),
            group: (from.group.clone(), Vec::new()),
        }),
        (Some(b), Some(pools)) => {
            let owned = body::own(
                t,
                (pools, to.hashes),
                body::Inputs {
                    add,
                    body: b,
                    donor: from,
                    ids,
                    reserved,
                },
                adds,
            )?;
            Ok(DonorRows {
                refs: owned.refs,
                appearances: vec![owned.appearance],
                presets: owned.presets,
                group: owned.group,
            })
        }
        (Some(_), None) => Err(Error::OwnBody("no pools of its rows")),
    }
}

/// What the cloned rows of one add-on take: its new keys, its family's key, its model hash and
/// its handling's.
struct Cloning<'a> {
    add: &'a AddOn,
    ids: BTreeMap<u32, u32>,
    family: u32,
    id: u64,
    handling: Handling,
}

/// The donor's handling key and the add-on's own.
struct Handling {
    donor: u32,
    own: u32,
}

impl Cloning<'_> {
    /// The new key of the donor's `key`.
    fn key(&self, key: u32) -> u32 {
        self.ids[&key]
    }

    /// The handling key at `at` in `row`, the donor's (or `wrong`), set to the add-on's own when
    /// it has one.
    fn own_handling(&self, row: &mut [u8], at: usize, wrong: fn(String) -> Error) -> R<()> {
        if self.add.handling {
            if u32_at(row, at)? != self.handling.donor {
                return Err(wrong(self.add.donor.clone()));
            }
            put32(row, at, self.handling.own)?;
        }
        Ok(())
    }
}

/// A cloned appearance row added: its new keys and handling, the add-on's sets applied.
fn add_appearance(
    t: &Table<'_>,
    to: &Targets,
    cloning: &Cloning<'_>,
    adds: &mut Additions,
    donor_row: &body::Fixed,
) -> R<u64> {
    let (row, fixes) = donor_row;
    let mut row = row.clone();
    cloning.own_handling(&mut row, APPEARANCE_HANDLING, Error::AppearanceHandling)?;
    let key = cloning.key(u32_at(&row, KEY)?);
    put32(&mut row, KEY, key)?;
    put32(&mut row, APPEARANCE_FAMILY, cloning.key(cloning.family))?;
    apply(
        t,
        &APPEARANCE,
        Rows::Appearances,
        &cloning.add.sets,
        &mut row,
    )?;
    adds.add_row(t, to.appearance, &row, fixes)
}

/// A cloned preset row added: its new keys, handling, model and parent.
fn add_preset(
    t: &Table<'_>,
    to: &Targets,
    cloning: &Cloning<'_>,
    adds: &mut Additions,
    donor_row: &body::Fixed,
) -> R<u64> {
    let (row, fixes) = donor_row;
    let mut row = row.clone();
    cloning.own_handling(&mut row, PRESET_HANDLING, Error::PresetHandling)?;
    let key = cloning.key(u32_at(&row, KEY)?);
    put32(&mut row, KEY, key)?;
    put32(&mut row, PRESET_FAMILY, cloning.key(cloning.family))?;
    put64(&mut row, PRESET_MODEL, cloning.id)?;
    if let Some(&parent) = cloning.ids.get(&u32_at(&row, PRESET_PARENT)?) {
        put32(&mut row, PRESET_PARENT, parent)?;
    }
    adds.add_row(t, to.preset, &row, fixes)
}

/// Clones `add`'s donor rows into `adds` (its own body's, when it has one), returning the new
/// rows' references and how many appearances and presets it has.
fn clone_vehicle(
    t: &Table<'_>,
    to: &Targets,
    add: &AddOn,
    adds: &mut Additions,
    reserved: &mut BTreeSet<u32>,
) -> R<(Vec<u64>, Shape)> {
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    check_name(t, name)?;
    let (from, _) = find_vehicle(t, donor).map_err(|e| Error::Donor {
        donor: donor.to_owned(),
        error: Box::new(e),
    })?;
    let family = u32_at(&from.group, KEY)?;
    let keys: Vec<u32> = std::iter::once(&from.group)
        .chain(&from.appearances)
        .chain(&from.presets)
        .map(|r| u32_at(r, KEY).map_err(Error::from))
        .collect::<R<_>>()?;
    let mut ids = new_keys(t.b, name, &keys, reserved)?;
    let DonorRows {
        mut refs,
        appearances,
        presets,
        group,
    } = donor_rows(t, to, add, &from, adds, (&mut ids, &*reserved))?;
    let shape = Shape {
        appearances: appearances.len(),
        presets: presets.len(),
    };
    let cloning = Cloning {
        add,
        ids,
        family,
        id: name_hash(name),
        handling: Handling {
            donor: joaat(donor),
            own: joaat(name),
        },
    };
    for row in &appearances {
        refs.push(add_appearance(t, to, &cloning, adds, row)?);
    }
    for row in &presets {
        refs.push(add_preset(t, to, &cloning, adds, row)?);
    }
    let (mut group, fixes) = group;
    put32(&mut group, KEY, cloning.key(family))?;
    put64(&mut group, GROUP_MODEL, cloning.id)?;
    refs.push(adds.add_row(t, to.group, &group, &fixes)?);

    refs.push(clone_model(t, to, add, &from.model, adds)?);

    if cloning.ids.values().any(|v| reserved.contains(v)) {
        return Err(Error::KeyShared(name.to_owned()));
    }
    reserved.extend(cloning.ids.values());
    Ok((refs, shape))
}

/// `stock` with each of `addons` added; `stock` again, byte for byte, when there is none.
///
/// Every new row is a donor row with its keys, model hash and name replaced, appended to the pool
/// of its type where pools can grow, and registered in the root vector. The result is the same
/// size as `stock`. Afterwards every pool's old bytes are checked to be unchanged and each
/// add-on and donor read back.
///
/// # Errors
/// The table is not one the writer understands (another game version), a name is invalid or
/// taken, a donor is missing or not laid out as expected, or the rows do not fit.
pub fn extend(stock: &[u8], addons: &[AddOn]) -> R<Vec<u8>> {
    let t = Table::parse(stock)?;
    let area = t.area()?;
    let (mut adds, refs, shapes) = additions(&t, &area, addons, Room::Pool)?;
    let packed: Vec<u8> = refs.iter().flat_map(|r| r.to_le_bytes()).collect();
    if !packed.is_empty() {
        adds.add(&t, t.refs, &packed)?;
    }
    let mut out = relocate(&t, &area, &adds.by_pool)?;
    let n = u32::try_from(refs.len()).map_err(|_| Error::TooManyRows)?;
    let count = u32_at(&out, t.root + ROOT_VECTOR)? + n;
    put32(&mut out, t.root + ROOT_VECTOR, count)?;
    put32(&mut out, t.root + ROOT_VECTOR + ARRAY_COUNT, count)?;
    verify(&t, &out, (addons, &shapes), &refs)?;
    Ok(out)
}

/// Each of `addons`' rows cloned into new bytes of the pools of `area` (`room` says what their
/// limit counts), the new rows' references, in the order the root vector takes them, and each
/// add-on's shape.
fn additions(
    t: &Table<'_>,
    area: &[usize],
    addons: &[AddOn],
    room: Room,
) -> R<(Additions, Vec<u64>, Vec<Shape>)> {
    let to = Targets {
        appearance: t.target(area, APPEARANCE.tag, "appearance")?,
        preset: t.target(area, PRESET.tag, "preset")?,
        group: t.target(area, GROUP.tag, "group")?,
        model: t.target(area, MODEL.tag, "model")?,
        strings: t.target(area, POOL_STRINGS, "string")?,
        hashes: t.target(area, POOL_HASHES, "key list")?,
        body: if addons.iter().any(|a| body_of(a).is_some()) {
            Some(body::Pools::find(t, area)?)
        } else {
            None
        },
    };
    let mut adds = Additions::new(room);
    let mut reserved = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut refs = Vec::new();
    let mut shapes = Vec::new();
    for a in addons {
        if !names.insert(a.name.as_str()) {
            return Err(Error::AddedTwice(a.name.clone()));
        }
        let (more, shape) = clone_vehicle(t, &to, a, &mut adds, &mut reserved)?;
        refs.extend(more);
        shapes.push(shape);
    }
    Ok((adds, refs, shapes))
}

/// Each of `addons`' rows as a register fragment (`S21REG01`) over `stock`, for vise-vfs to merge.
///
/// One block per pool that takes new rows, holding them; a record for each row the
/// root vector would take; a fix-up at each reference to new bytes (a model's key lists and name).
/// The rows' other references stay those of the stock rows they are cloned from. vise-vfs lays a
/// block beside the stock one of its type when the two together pass 1 MiB, so the rows need no
/// room in the table, only each block at most 1 MiB.
///
/// # Errors
/// As [`extend`], but for room: the table is not one the writer understands, a name is invalid
/// or taken, a donor is missing or not laid out as expected, or a block would pass 1 MiB.
pub fn fragment(stock: &[u8], addons: &[AddOn]) -> R<Fragment> {
    let t = Table::parse(stock)?;
    let area = t.area()?;
    let (adds, refs, _) = additions(&t, &area, addons, Room::Added)?;
    let pools: Vec<usize> = adds.by_pool.keys().copied().collect();
    // a reference to new bytes as (fragment block, offset in it)
    let block_of = |pool: usize| pools.iter().position(|&other| other == pool);
    let local = |value: u64| -> R<(usize, usize)> {
        let number = usize_of(value & REF_POOL)?;
        let offset = usize_of(value >> REF_OFFSET_SHIFT)?;
        number
            .checked_sub(1)
            .and_then(|pool| {
                let block = block_of(pool)?;
                Some((block, offset.checked_sub(t.blocks[pool].size)?))
            })
            .ok_or(Error::NotAdded(value))
    };
    let mut blocks: Vec<Vec<u8>> = adds.by_pool.values().cloned().collect();
    let mut fixes = Vec::new();
    for &(pool, at) in &adds.refs_at {
        let block = block_of(pool).ok_or(Error::PoolNumber(pool + 1))?;
        let value = u64_at(&blocks[block], at)?;
        let (to, offset) = local(value)?;
        let moved = reference(Pooled {
            pool: to + 1,
            offset,
        })?;
        put64(&mut blocks[block], at, moved)?;
        fixes.push((block, at));
    }
    let word = |v: usize| u32::try_from(v).map_err(|_| Error::TooManyRows);
    let place = |(block, at): (usize, usize)| -> R<Place> {
        let block = word(block)?;
        Ok(Place {
            block,
            at: word(at)?,
        })
    };
    let records = refs.iter().map(|&value| local(value).and_then(place));
    let records = records.collect::<R<Vec<_>>>()?;
    let fixes = fixes.into_iter().map(place).collect::<R<Vec<_>>>()?;
    let blocks = pools.iter().zip(blocks).map(|(&pool, bytes)| Block {
        kind: t.blocks[pool].tag,
        bytes,
    });
    Ok(Fragment {
        blocks: blocks.collect(),
        records,
        fixes,
    })
}

/// The table with each pool of `area` holding its bytes and its additions: packed in address
/// order from the root vector's pool on, and when that passes the directory, the fewest pools
/// from the end of the area moved to the zero tail.
fn relocate(t: &Table<'_>, area: &[usize], adds: &BTreeMap<usize, Vec<u8>>) -> R<Vec<u8>> {
    let start = t.area_start();
    let size = |i: usize| t.blocks[i].size + adds.get(&i).map_or(0, Vec::len);
    // where the last pool of `pools` ends when packed from `from`
    let end = |pools: &[usize], from: usize| {
        pools
            .iter()
            .fold((from, from), |(p, _), &i| {
                (align16(p + size(i)), p + size(i))
            })
            .1
    };
    let mut tail_pools = 0;
    loop {
        let (main, moved) = area.split_at(area.len() - tail_pools);
        if end(main, start) <= t.dir && end(moved, t.tail) <= t.b.len() {
            break;
        }
        if tail_pools == area.len() {
            return Err(Error::NoFit);
        }
        tail_pools += 1;
    }
    let mut out = t.b.to_vec();
    out[start..t.dir].fill(0);
    let (main, moved) = area.split_at(area.len() - tail_pools);
    let place = |i: usize, at: &mut usize, out: &mut Vec<u8>| -> R<()> {
        let b = t.blocks[i];
        let n = size(i);
        out[*at..*at + b.size].copy_from_slice(&t.b[b.at..b.at + b.size]);
        if let Some(extra) = adds.get(&i) {
            out[*at + b.size..*at + n].copy_from_slice(extra);
        }
        let entry = t.dir + DIR_ENTRY * i;
        let n32 = u32::try_from(n).map_err(|_| Error::PoolTooLarge)?;
        put32(out, entry + DIR_SIZE, n32)?;
        let p = pointer(*at)?;
        put64(out, entry + DIR_POINTER, p)?;
        *at = align16(*at + n);
        Ok(())
    };
    let mut at = start;
    for &i in main {
        place(i, &mut at, &mut out)?;
    }
    let mut at = t.tail;
    for &i in moved {
        place(i, &mut at, &mut out)?;
    }
    Ok(out)
}

/// What [`extend`] wrote reads back: old pool bytes unchanged, new references resolve, each
/// add-on (of its shape) and its donor found, donor rows unchanged.
fn verify(old: &Table<'_>, out: &[u8], cars: (&[AddOn], &[Shape]), refs: &[u64]) -> R<()> {
    let (addons, shapes) = cars;
    let t = Table::parse(out)?;
    if t.blocks.len() != old.blocks.len() {
        return Err(Readback::PoolCount.into());
    }
    for (i, (a, b)) in old.blocks.iter().zip(&t.blocks).enumerate() {
        let mut before = old.b[a.at..a.at + a.size].to_vec();
        let Some(after) = out.get(b.at..b.at + a.size) else {
            return Err(Readback::Shrank(i + 1).into());
        };
        let mut after = after.to_vec();
        // the root's count words change
        let r = old.root + ROOT_VECTOR;
        if (a.at..a.at + a.size).contains(&r) {
            before[r - a.at..r - a.at + ARRAY_WORDS].fill(0);
            after[r - a.at..r - a.at + ARRAY_WORDS].fill(0);
        }
        if a.tag != b.tag || b.size < a.size || before != after {
            return Err(Readback::Changed(i + 1).into());
        }
    }
    let rv = t.blocks[t.refs];
    let n = rv.size / U64;
    for (k, r) in refs.iter().enumerate() {
        if u64_at(out, rv.at + U64 * (n - refs.len() + k))? != *r {
            return Err(Readback::RootVector.into());
        }
        t.address(*r, 1)?;
    }
    for (a, shape) in addons.iter().zip(shapes) {
        let readback = |e| Readback::Vehicle(Box::new(e));
        let (new, _) = find_vehicle(&t, &a.name).map_err(readback)?;
        let donor = find_vehicle(&t, &a.donor).map_err(readback)?;
        let before = find_vehicle(old, &a.donor)?;
        if donor.0 != before.0
            || !new.registered
            || new.appearances.len() != shape.appearances
            || new.presets.len() != shape.presets
        {
            return Err(Readback::Rows(a.name.clone()).into());
        }
        if !new
            .dependencies
            .contains(&joaat(&format!("{}_vehicleinfostr", a.name)))
        {
            return Err(Readback::NoInfoStr(a.name.clone()).into());
        }
    }
    Ok(())
}
