//! A vehicle's rows found in the table, and an add-on's own values set in a new row.

use std::collections::BTreeSet;

use super::words::{Pooled, reference};
use super::{
    APPEARANCE, APPEARANCE_FAMILY, ARRAY_COUNT, ARRAY_REF, Array, DEPENDENCIES, Error, GROUP,
    GROUP_MODEL, KEY, MODEL, MODEL_NAME, POOL_HASHES, PRESET, PRESET_FAMILY, PRESET_MODEL, R, RGB,
    Row, Spec, T_COLOUR, T_ENUM, T_HASH, T_I32, Table, U32, U64,
};
use autoport_ir::hash::name_hash;
use autoport_ir::ir::catalogue::Rows;
use autoport_ir::ir::catalogue::Set;
use autoport_ir::ir::catalogue::Value;
use autoport_ir::le::{put32, u32_at, u64_at};

/// A vehicle's rows as the table holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vehicle {
    pub group: Vec<u8>,
    pub appearances: Vec<Vec<u8>>,
    pub presets: Vec<Vec<u8>>,
    pub model: Vec<u8>,
    /// The model's dependency keys, all arrays in order.
    pub dependencies: Vec<u32>,
    /// Every row above is in the root vector.
    pub registered: bool,
}

fn one<T>(mut v: Vec<T>, what: &str) -> R<T> {
    match v.len() {
        1 => Ok(v.remove(0)),
        0 => Err(Error::NoneOf(what.to_owned())),
        count => Err(Error::Many {
            count,
            what: what.to_owned(),
        }),
    }
}

/// The dependency arrays of a model row: (cap offset, (pool, byte offset), cap).
pub(super) fn dependency_arrays(t: &Table<'_>, row: &[u8]) -> R<Vec<Array>> {
    let mut out = Vec::new();
    for f in DEPENDENCIES {
        let cap = u32_at(row, f)?;
        let n = u32_at(row, f + ARRAY_COUNT)?;
        let r = u64_at(row, f + ARRAY_REF)?;
        if cap == 0 && n == 0 && r == 0 {
            continue;
        }
        let cap = cap as usize;
        let at = t.address(r, U32 * cap)?;
        if t.blocks[at.0].tag != POOL_HASHES || n as usize > cap {
            return Err(Error::NotKeyList);
        }
        out.push((f, at, cap));
    }
    Ok(out)
}

pub(super) fn find_vehicle(t: &Table<'_>, name: &str) -> R<(Vehicle, Vec<u64>)> {
    let id = name_hash(name);
    let at64 = |r: &[u8], o| u64_at(r, o).unwrap_or(0);
    let at32 = |r: &[u8], o| u32_at(r, o).unwrap_or(0);
    let groups: Vec<_> = t
        .rows(&GROUP)?
        .into_iter()
        .filter(|r| at64(r.2, GROUP_MODEL) == id)
        .collect();
    if groups.is_empty() {
        return Err(Error::NoneOf(format!("{name} group")));
    }
    let appearance_rows = t.rows(&APPEARANCE)?;
    let preset_rows = t.rows(&PRESET)?;
    // a model with several groups (a police and a civilian look): the first whole family
    let family_of = |group: &Row<'_>| {
        let family = at32(group.2, KEY);
        let appearances: Vec<_> = appearance_rows
            .iter()
            .filter(|r| at32(r.2, APPEARANCE_FAMILY) == family)
            .copied()
            .collect();
        let presets: Vec<_> = preset_rows
            .iter()
            .filter(|r| at32(r.2, PRESET_FAMILY) == family)
            .copied()
            .collect();
        let whole = !appearances.is_empty()
            && !presets.is_empty()
            && presets.iter().all(|r| at64(r.2, PRESET_MODEL) == id);
        whole.then_some((appearances, presets))
    };
    let Some((group, (appearances, presets))) = groups
        .into_iter()
        .find_map(|g| family_of(&g).map(|f| (g, f)))
    else {
        return Err(Error::NotFamily(name.to_owned()));
    };
    let model = model_row(t, name)?;
    let mut dependencies = Vec::new();
    for (_, (_, at), cap) in dependency_arrays(t, model.2)? {
        for k in 0..cap {
            dependencies.push(u32_at(t.b, at + U32 * k)?);
        }
    }
    let rows: Vec<&Row<'_>> = std::iter::once(&group)
        .chain(&appearances)
        .chain(&presets)
        .chain(std::iter::once(&model))
        .collect();
    let mut refs = Vec::with_capacity(rows.len());
    for r in &rows {
        refs.push(reference(Pooled {
            pool: r.0 + 1,
            offset: r.1,
        })?);
    }
    let rv = t.blocks[t.refs];
    let mut missing: BTreeSet<u64> = refs.iter().copied().collect();
    for k in 0..rv.size / U64 {
        if missing.is_empty() {
            break;
        }
        missing.remove(&u64_at(t.b, rv.at + U64 * k)?);
    }
    let registered = missing.is_empty();
    Ok((
        Vehicle {
            group: group.2.to_vec(),
            appearances: appearances.iter().map(|r| r.2.to_vec()).collect(),
            presets: presets.iter().map(|r| r.2.to_vec()).collect(),
            model: model.2.to_vec(),
            dependencies,
            registered,
        },
        refs,
    ))
}

/// The model row named `name` (any case).
pub(super) fn model_row<'a>(t: &Table<'a>, name: &str) -> R<Row<'a>> {
    let mut models = Vec::new();
    for r in t.rows(&MODEL)? {
        let model_name = u64_at(r.2, MODEL_NAME)?;
        if t.string(model_name)?.eq_ignore_ascii_case(name.as_bytes()) {
            models.push(r);
        }
    }
    one(models, &format!("{name} model"))
}

/// The rows of vehicle `name` in `table` (a model name as the table spells it, any case).
///
/// # Errors
/// The table is not one the writer understands, or the vehicle's rows are missing or ambiguous.
pub fn vehicle(table: &[u8], name: &str) -> R<Vehicle> {
    let t = Table::parse(table)?;
    find_vehicle(&t, name).map(|v| v.0)
}

/// `sets` of `which` rows in `row`, a new row of `spec`'s type.
pub(super) fn apply(
    t: &Table<'_>,
    spec: &Spec,
    which: Rows,
    sets: &[Set],
    row: &mut [u8],
) -> R<()> {
    for s in sets.iter().filter(|s| s.rows == which) {
        let (off, ty, extra) = t.named(spec, &s.field, U32)?;
        let kind = |want: &[u32]| {
            if want.contains(&ty) {
                Ok(())
            } else {
                Err(Error::FieldKind {
                    what: spec.what,
                    field: s.field.clone(),
                })
            }
        };
        match &s.value {
            Value::Enum(entry) => {
                kind(&[T_ENUM])?;
                let v = t.enum_value(extra, entry)?;
                put32(row, off, v)?;
            }
            Value::I32(v) => {
                kind(&[T_I32])?;
                row[off..off + U32].copy_from_slice(&v.to_le_bytes());
            }
            Value::SameAs(model) => {
                kind(if which == Rows::Model {
                    &[T_HASH, T_I32, T_ENUM]
                } else {
                    &[]
                })?;
                let from = model_row(t, model)?.2;
                row[off..off + U32].copy_from_slice(&from[off..off + U32]);
            }
            Value::Rgb(rgb) => {
                kind(&[T_COLOUR])?;
                row[off..off + RGB].copy_from_slice(rgb);
            }
            Value::Hash(key) => {
                kind(&[T_HASH])?;
                put32(row, off, *key)?;
            }
            // no field: the rows it takes are cloned as `body.rs` makes them
            Value::Body(_) => kind(&[])?,
        }
    }
    Ok(())
}
