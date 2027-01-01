//! Add-ons as `clone` rows of `tables.json`: vise-vfs copies their donors' rows from the player's
//! own register at each scan (VISE #673, 1.2.6), so the package ships no rows made from the game.
//!
//! VISE's clone is a port of the same cloning as [`super::fragment`] (the same rows, the same new
//! keys `joaat("<name>_<donor key>")`, the same sheet and handling links), but it sets a field on the
//! copied appearances and model wherever they have it, takes no Vehicle Forge body and no value of
//! another model's row, and only model names of at most 15 characters. An add-on it would give other
//! rows keeps its fragment ([`Cloned::kept`], with why).

use super::{
    APPEARANCE, APPEARANCE_FAMILY, APPEARANCE_HANDLING, AddOn, KEY, MODEL, MODEL_HANDLING,
    MODEL_NAME, Rows, Set, Spec, Stock, Table, Value,
};
use crate::hash::joaat_exact;
use crate::ir::vise::{CLONE_SET_NAME, CLONE_SETS, CloneRow, CloneValue, MAX_CLONES, clone_name};

/// The sheets a clone names as the add-on's own: its `vehicleinfostr` always, its `handlinginfo`
/// with a handling row of its own ([`AddOn::handling`]), as [`super::fragment`] links them.
const INFO: &str = "vehicleinfostr";
const HANDLING: &str = "handlinginfo";
/// Hex digits of a name VISE takes as a hash as it is (`0x` before them).
const HASH_DIGITS: usize = 8;

/// The add-ons of [`Stock::clones`]: as clone rows, or kept in the fragment.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cloned {
    pub rows: Vec<CloneRow>,
    /// The add-ons whose rows stay in the fragment, in order.
    pub kept: Vec<String>,
    /// One line per add-on, for the log.
    pub log: Vec<String>,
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
                (Err(e), _) => Err(e.to_string()),
                (_, None) => Err("no stock donor known".to_owned()),
                (Ok(_), Some(_)) => Err(format!("past vise-vfs's {MAX_CLONES} clones")),
            };
            match row {
                Ok(row) => {
                    out.log.push(format!(
                        "{v}: catalogue rows cloned from {} by vise-vfs at its start (`clone` of tables/tables.json)",
                        row.from
                    ));
                    out.rows.push(row);
                }
                Err(why) => {
                    out.log.push(format!(
                        "{v}: catalogue rows in the register fragment; not a vise-vfs clone: {why}"
                    ));
                    out.kept.push(v.clone());
                }
            }
        }
        out
    }
}

/// `add` as a clone row over the table `t`, or why vise-vfs's clone would give it other rows.
fn clone_row(t: &Table<'_>, add: &AddOn) -> Result<CloneRow, String> {
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    if !clone_name(name) || !clone_name(donor) || name == donor {
        return Err(format!(
            "{name} (from {donor}): a clone takes model names of 1 to 15 lowercase letters, digits or _"
        ));
    }
    if add.sets.len() > CLONE_SETS {
        return Err(format!("more than {CLONE_SETS} values"));
    }
    let mut set: Vec<(String, CloneValue)> = Vec::new();
    for s in &add.sets {
        if set.iter().any(|(f, _)| *f == s.field) {
            return Err(format!("{} given twice", s.field));
        }
        set.push((s.field.clone(), value(t, s)?));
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

/// What a clone sets for `s`: only in the rows `s` names, in a field that is not one the clone
/// writes itself.
fn value(t: &Table<'_>, s: &Set) -> Result<CloneValue, String> {
    let field = &s.field;
    let (spec, other, managed): (&Spec, &Spec, &[usize]) = match s.rows {
        Rows::Model => (&MODEL, &APPEARANCE, &[MODEL_NAME, MODEL_HANDLING]),
        Rows::Appearances => (
            &APPEARANCE,
            &MODEL,
            &[KEY, APPEARANCE_FAMILY, APPEARANCE_HANDLING],
        ),
        Rows::Body => return Err("a Vehicle Forge body of its own".to_owned()),
    };
    if field.is_empty() || field.len() > CLONE_SET_NAME || hash_like(field) {
        return Err(format!("field {field}: not a name a clone takes"));
    }
    let count = |of: &Spec| {
        t.named_fields(of.tag)
            .map(|(_, fields)| fields.iter().filter(|f| f.0 == joaat_exact(field)).count())
            .map_err(|e| e.to_string())
    };
    if count(spec)? != 1 || count(other)? != 0 {
        return Err(format!(
            "field {field}: a clone sets it in the model and the appearances alike"
        ));
    }
    let (at, _, _) = t.named(spec, field, 0).map_err(|e| e.to_string())?;
    if managed.contains(&at) {
        return Err(format!("field {field}: one the clone writes itself"));
    }
    match &s.value {
        Value::Enum(entry)
            if !entry.is_empty() && entry.len() <= CLONE_SET_NAME && !hash_like(entry) =>
        {
            Ok(CloneValue::Name(entry.clone()))
        }
        Value::I32(n) => Ok(CloneValue::Number(*n)),
        Value::Rgb(rgb) => Ok(CloneValue::Rgb(*rgb)),
        Value::Hash(key) => Ok(CloneValue::Name(format!("0x{key:08x}"))),
        Value::SameAs(model) => Err(format!(
            "field {field}: {model}'s value, which a clone does not read"
        )),
        Value::Enum(entry) => Err(format!("field {field}: {entry}: not a name a clone takes")),
        Value::Body(_) => Err("a Vehicle Forge body of its own".to_owned()),
    }
}

/// Whether VISE reads `name` as a hash as it is (`0x` and 8 hex digits), not as a name to hash.
fn hash_like(name: &str) -> bool {
    name.len() == 2 + HASH_DIGITS
        && (name.starts_with("0x") || name.starts_with("0X"))
        && name[2..].bytes().all(|b| b.is_ascii_hexdigit())
}
