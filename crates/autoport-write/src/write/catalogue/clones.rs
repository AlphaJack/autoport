//! Add-ons as `clone` rows of `tables.json`: vise-vfs copies their donors' rows from the player's
//! own register at each scan (VISE #673), so the package ships no rows made from the game.
//!
//! VISE's clone is a port of the same cloning as [`super::fragment`] (the same rows, the same new
//! keys `joaat("<name>_<donor key>")`, the same sheet and handling links). A field set only in the
//! model or only in the appearances, where both rows have one of that name, is named with its row
//! (`model/`, `appearance/`, VISE 1.3.0); a value of another model's row ([`Value::SameAs`]) is
//! read from the table here and given as it is. It takes no Vehicle Forge body, and only model
//! names of at most 15 characters. An add-on it would give other rows keeps its fragment
//! ([`Cloned::kept`], with why).

use super::vehicles::model_row;
use super::{
    APPEARANCE, APPEARANCE_FAMILY, APPEARANCE_HANDLING, AddOn, EnumValue, KEY, MODEL,
    MODEL_HANDLING, MODEL_NAME, Spec, Stock, T_ENUM, T_HASH, T_I32, Table,
};
use autoport_ir::hash::joaat_exact;
use autoport_ir::ir::catalogue::Rows;
use autoport_ir::ir::catalogue::Set;
use autoport_ir::ir::catalogue::Value;
use autoport_ir::ir::vise::{
    CLONE_SET_NAME, CLONE_SETS, CloneRow, CloneValue, MAX_CLONES, clone_name,
};
use autoport_ir::le::u32_at;

/// The sheets a clone names as the add-on's own: its `vehicleinfostr` always, its `handlinginfo`
/// with a handling row of its own ([`AddOn::handling`]), as [`super::fragment`] links them.
const INFO: &str = "vehicleinfostr";
const HANDLING: &str = "handlinginfo";
/// Hex digits of a name VISE takes as a hash as it is (`0x` before them).
const HASH_DIGITS: usize = 8;
/// The rows a clone's field name may start with, `<row>/` (VISE 1.3.0).
const MODEL_ROW: &str = "model";
const APPEARANCE_ROW: &str = "appearance";

/// Why vise-vfs's clone would not give an add-on the rows its fragment has.
#[derive(Debug, thiserror::Error)]
pub enum NoClone {
    #[error("{0}")]
    Table(#[from] super::Error),
    /// The table does not read (the same error for each add-on).
    #[error("{0}")]
    Unread(String),
    #[error("no stock donor known")]
    NoDonor,
    #[error("past vise-vfs's {MAX_CLONES} clones")]
    TooMany,
    #[error(
        "{name} (from {donor}): a clone takes model names of 1 to 15 lowercase letters, digits or _"
    )]
    Name { name: String, donor: String },
    #[error("more than {CLONE_SETS} values")]
    TooManyValues,
    #[error("field {0}: given twice")]
    Twice(String),
    #[error("a Vehicle Forge body of its own")]
    Body,
    #[error("field {0}: not a name a clone takes")]
    FieldName(String),
    #[error("field {0}: not one field of its rows")]
    NotOnce(String),
    #[error("field {0}: one the clone writes itself")]
    Managed(String),
    #[error("field {field}: {model}'s value, not one a clone takes")]
    SameAs { field: String, model: String },
    #[error("field {field}: {entry}: not a name a clone takes")]
    EntryName { field: String, entry: String },
}

/// The add-ons of [`Stock::clones`]: as clone rows, or kept in the fragment.
#[derive(Debug, Default)]
pub struct Cloned {
    pub rows: Vec<CloneRow>,
    /// The add-ons whose rows stay in the fragment, in order, with why.
    pub kept: Vec<(String, NoClone)>,
}

impl Stock {
    /// Each of `vehicles` (add-ons whose fragment rows build: [`Stock::fragment`]'s `added`) as a
    /// clone row when vise-vfs's clone gives it the rows the fragment has; else kept, with why.
    #[must_use]
    pub fn clones(&self, vehicles: &[String]) -> Cloned {
        let mut out = Cloned::default();
        let table = Table::parse(&self.decoded);
        for v in vehicles {
            if self.covered.contains(v) {
                continue;
            }
            let row = match (&table, self.addon(v)) {
                (Ok(t), Some(add)) if out.rows.len() < MAX_CLONES => clone_row(t, &add),
                (Err(e), _) => Err(NoClone::Unread(e.to_string())),
                (_, None) => Err(NoClone::NoDonor),
                (Ok(_), Some(_)) => Err(NoClone::TooMany),
            };
            match row {
                Ok(row) => out.rows.push(row),
                Err(why) => out.kept.push((v.clone(), why)),
            }
        }
        out
    }
}

/// `add` as a clone row over the table `t`, or why vise-vfs's clone would give it other rows.
fn clone_row(t: &Table<'_>, add: &AddOn) -> Result<CloneRow, NoClone> {
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    if !clone_name(name) || !clone_name(donor) || name == donor {
        return Err(NoClone::Name {
            name: name.to_owned(),
            donor: donor.to_owned(),
        });
    }
    if add.sets.len() > CLONE_SETS {
        return Err(NoClone::TooManyValues);
    }
    let mut set: Vec<(String, CloneValue)> = Vec::new();
    for s in &add.sets {
        let (name, v) = value(t, s)?;
        if set.iter().any(|(f, _)| *f == name) {
            return Err(NoClone::Twice(s.field.clone()));
        }
        set.push((name, v));
    }
    let mut sheets = vec![INFO];
    if add.handling {
        sheets.push(HANDLING);
    }
    Ok(CloneRow {
        from: donor.to_owned(),
        to: name.to_owned(),
        set,
        sheets,
    })
}

/// The name and value a clone sets for `s`: only in the rows `s` names (with the row before the
/// field when the other rows have a field of that name), in a field that is not one the clone
/// writes itself.
fn value(t: &Table<'_>, s: &Set) -> Result<(String, CloneValue), NoClone> {
    let field = &s.field;
    let (spec, other, managed, row): (&Spec, &Spec, &[usize], &str) = match s.rows {
        Rows::Model => (
            &MODEL,
            &APPEARANCE,
            &[MODEL_NAME, MODEL_HANDLING],
            MODEL_ROW,
        ),
        Rows::Appearances => (
            &APPEARANCE,
            &MODEL,
            &[KEY, APPEARANCE_FAMILY, APPEARANCE_HANDLING],
            APPEARANCE_ROW,
        ),
        Rows::Body => return Err(NoClone::Body),
    };
    let name = |with_row: bool| {
        if with_row {
            format!("{row}/{field}")
        } else {
            field.clone()
        }
    };
    if field.is_empty() || field.contains(['/', '.']) || hash_like(field) {
        return Err(NoClone::FieldName(field.clone()));
    }
    let count = |of: &Spec| -> Result<usize, NoClone> {
        let (_, fields) = t.named_fields(of.tag)?;
        Ok(fields.iter().filter(|f| f.0 == joaat_exact(field)).count())
    };
    if count(spec)? != 1 {
        return Err(NoClone::NotOnce(field.clone()));
    }
    let named = name(count(other)? != 0);
    if named.len() > CLONE_SET_NAME {
        return Err(NoClone::FieldName(field.clone()));
    }
    let (at, ty, extra) = t.named(spec, field, 0)?;
    if managed.contains(&at) {
        return Err(NoClone::Managed(field.clone()));
    }
    let v = match &s.value {
        Value::Enum(entry)
            if !entry.is_empty() && entry.len() <= CLONE_SET_NAME && !hash_like(entry) =>
        {
            Ok(CloneValue::Name(entry.clone()))
        }
        Value::I32(n) => Ok(CloneValue::Number(*n)),
        Value::Rgb(rgb) => Ok(CloneValue::Rgb(*rgb)),
        Value::Hash(key) => Ok(hash(*key)),
        Value::SameAs(model) if s.rows == Rows::Model => {
            let (_, _, from) = model_row(t, model)?;
            let now = u32_at(from, at).map_err(super::Error::from)?;
            match ty {
                T_HASH => Ok(hash(now)),
                T_I32 => Ok(CloneValue::Number(i32::from_le_bytes(now.to_le_bytes()))),
                // the entry by its name's hash, as VISE takes an enum entry
                T_ENUM => Ok(hash(t.enum_entry(EnumValue {
                    tag: extra,
                    value: now,
                })?)),
                _ => Err(NoClone::SameAs {
                    field: field.clone(),
                    model: model.clone(),
                }),
            }
        }
        Value::SameAs(model) => Err(NoClone::SameAs {
            field: field.clone(),
            model: model.clone(),
        }),
        Value::Enum(entry) => Err(NoClone::EntryName {
            field: field.clone(),
            entry: entry.clone(),
        }),
        Value::Body(_) => Err(NoClone::Body),
    }?;
    Ok((named, v))
}

/// A key as VISE takes it as it is: `0x` and 8 hex digits.
fn hash(key: u32) -> CloneValue {
    CloneValue::Name(format!("0x{key:08x}"))
}

/// Whether VISE reads `name` as a hash as it is (`0x` and 8 hex digits), not as a name to hash.
fn hash_like(name: &str) -> bool {
    name.len() == 2 + HASH_DIGITS
        && (name.starts_with("0x") || name.starts_with("0X"))
        && name[2..].bytes().all(|b| b.is_ascii_hexdigit())
}
