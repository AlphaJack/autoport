//! A VISE package's rows of the shared tables and its stock entries under new keys.
//!
//! `tables/tables.json` (`vise.table_merge.v1`) and `entries/entries.json`
//! (`vise.stock_entries.v1`), as vise-vfs 1.3.0 reads them (`src/table_merge.hpp` `parse_manifest`, `src/stock_entries.hpp`
//! `parse_manifest`). A manifest that does not parse, is past 1 MiB, has a key vise-vfs does not
//! know, a path it does not take or a value out of its limits is rejected whole ([`Error`]).
//!
//! The data files the manifest names are read by the caller (`read/scan/vise_package.rs`).

use autoport_ir::hash;
use autoport_ir::ir::vise::{
    CLONE_SET_NAME, CLONE_SETS, CloneRow, CloneValue, MAX_ITEMS, MAX_PATH, PackageClone, SCHEMA,
    archive_path, car_name, clone_name, entry_type, is_table, table_key,
};
use autoport_ir::ir::vise_package::{ENTRIES_SCHEMA, StockEntry};
use autoport_ir::names::{Name as _, PartKind, StockEntriesKey, TableMergeKey as Key};
use autoport_ir::text;
use autoport_ir::text::{HEX, MIB_SHIFT};

/// vise-vfs's largest manifest.
const MAX_MANIFEST: usize = 1 << MIB_SHIFT;
/// The entry type a diff has when it gives none.
const DEFAULT_EXT: &str = "zmt";
/// The sheets a register clone may name as the new vehicle's own.
const SHEETS: [&str; 3] = ["vehicleinfostr", "hullinfo", "handlinginfo"];
/// How an entry number starts, and its hex digits.
const HEX_PREFIX: &str = "0x";
const ENTRY_DIGITS: usize = 16;
/// The characters vise-vfs takes in no path.
const NOT_IN_PATH: [char; 7] = [':', '*', '?', '"', '<', '>', '|'];

/// The keys of the manifest, of a part, of a diff and of a clone.
const TOP: [Key; 7] = [
    Key::Schema,
    Key::Description,
    Key::Vehicles,
    Key::Register,
    Key::Parts,
    Key::Diffs,
    Key::Clone,
];
const PART: [Key; 3] = [Key::Table, Key::Data, Key::Note];
const DIFF: [Key; 6] = [
    Key::Entry,
    Key::Ext,
    Key::File,
    Key::Archive,
    Key::Data,
    Key::Note,
];
const CLONE: [Key; 6] = [
    Key::Table,
    Key::From,
    Key::As,
    Key::Set,
    Key::Sheets,
    Key::Note,
];
/// The keys of the stock entries' manifest, and of an entry.
const ENTRIES_TOP: [StockEntriesKey; 3] = [
    StockEntriesKey::Schema,
    StockEntriesKey::Description,
    StockEntriesKey::Entries,
];
const ENTRY: [StockEntriesKey; 8] = [
    StockEntriesKey::Key,
    StockEntriesKey::Name,
    StockEntriesKey::Ext,
    StockEntriesKey::From,
    StockEntriesKey::File,
    StockEntriesKey::Archive,
    StockEntriesKey::Diff,
    StockEntriesKey::Note,
];
/// vise-vfs's longest name of a new entry.
const MAX_ENTRY_NAME: usize = 80;
/// Windows device names, which no new entry may be named.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
const NUMBERED_DEVICES: [&str; 2] = ["com", "lpt"];

type Object = serde_json::Map<String, serde_json::Value>;

/// Why vise-vfs rejects a manifest whole.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("larger than 1 MiB")]
    Large,
    #[error("not JSON: {0}")]
    Json(#[source] serde_json::Error),
    #[error("not a JSON object")]
    NotObject,
    #[error("{at}unknown key '{key}'")]
    Key { at: String, key: String },
    #[error("schema must be \"{0}\"")]
    Schema(&'static str),
    #[error("{at}{what}")]
    Value { at: String, what: &'static str },
    #[error("nothing to merge: give vehicles, register, parts, diffs or clone")]
    Empty,
}

/// A diff of `tables.json`: of a stock entry, or of a shared table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffItem {
    /// Its place in `diffs`.
    pub index: usize,
    pub key: u64,
    pub ext: String,
    /// The archive holding the entry and its nested archive (0: none); `None` for a shared
    /// table's entry, whose archive is known.
    pub place: Option<(String, u64)>,
    /// Its `S21DIFF1` file, below `tables/`.
    pub data: String,
}

/// A `tables.json`, read; its data files by their paths below `tables/`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tables {
    pub vehicles: Vec<String>,
    pub register: Option<String>,
    pub parts: Vec<(PartKind, String)>,
    pub diffs: Vec<DiffItem>,
    pub clones: Vec<PackageClone>,
    /// What vise-vfs takes but Autoport does not carry, for the log.
    pub left: Vec<String>,
}

/// Reads `text`, a package's `tables/tables.json`.
///
/// # Errors
/// What vise-vfs rejects the manifest for ([`Error`]).
pub fn tables(text: &str) -> Result<Tables, Error> {
    let top = object(text)?;
    known(&top, &TOP, "")?;
    schema(&top, Key::Schema, SCHEMA)?;
    description(&top, Key::Description)?;
    let mut out = Tables::default();
    if let Some(v) = top.get(Key::Vehicles.as_str()) {
        let what = "vehicles: must be an array of at most 256 names";
        for (i, name) in list(v, what)?.iter().enumerate() {
            let name = name
                .as_str()
                .filter(|n| car_name(n))
                .ok_or_else(|| Error::Value {
                    at: format!("vehicles[{i}]: "),
                    what: "1 to 15 printable ASCII characters, no space",
                })?;
            if !out.vehicles.iter().any(|n| n == name) {
                out.vehicles.push(name.to_owned());
            }
        }
    }
    if let Some(r) = top.get(Key::Register.as_str()) {
        out.register = Some(path(r, "register: ")?);
    }
    if let Some(v) = top.get(Key::Parts.as_str()) {
        let what = "parts: must be an array of at most 256 items";
        for (i, item) in list(v, what)?.iter().enumerate() {
            let at = format!("parts[{i}]: ");
            let item = item_of(item, &at, &PART)?;
            let kind = (item.get(Key::Table.as_str()))
                .and_then(serde_json::Value::as_str)
                .and_then(PartKind::of)
                .ok_or_else(|| {
                    At(&at).fail("table: one of models, walk, tints, rig, rims, handling")
                })?;
            out.parts.push((kind, data(item, Key::Data, &at)?));
        }
    }
    if let Some(v) = top.get(Key::Diffs.as_str()) {
        let what = "diffs: must be an array of at most 256 items";
        for (i, item) in list(v, what)?.iter().enumerate() {
            out.diffs.push(diff(i, item)?);
        }
    }
    if let Some(v) = top.get(Key::Clone.as_str()) {
        let what = "clone: must be an array of at most 256 items";
        let mut seen: Vec<(&'static str, String)> = Vec::new();
        for (i, item) in list(v, what)?.iter().enumerate() {
            let at = format!("clone[{i}]: ");
            let (c, wide) = clone(item, &at)?;
            let named = (c.table(), c.to().to_owned());
            if seen.contains(&named) {
                return Err(At(&at).fail("as: cloned into this table already"));
            }
            seen.push(named);
            match wide {
                Some(field) => out.left.push(format!(
                    "{at}as {}: left out; its set.{field} is past a 32-bit number",
                    c.to()
                )),
                None => out.clones.push(c),
            }
        }
    }
    let given = !out.vehicles.is_empty()
        || out.register.is_some()
        || !out.parts.is_empty()
        || !out.diffs.is_empty()
        || !out.clones.is_empty()
        || !out.left.is_empty();
    if given { Ok(out) } else { Err(Error::Empty) }
}

/// A stock entry of `entries.json`, and its diff's file below `entries/` when it gives one
/// (decoded by the caller into [`StockEntry::diff`]).
pub type EntryItem = (StockEntry, Option<String>);

/// Reads `text`, a package's `entries/entries.json`.
///
/// # Errors
/// What vise-vfs rejects the manifest for ([`Error`]).
pub fn entries(text: &str) -> Result<Vec<EntryItem>, Error> {
    type K = StockEntriesKey;
    let top = object(text)?;
    known(&top, &ENTRIES_TOP, "")?;
    schema(&top, K::Schema, ENTRIES_SCHEMA)?;
    description(&top, K::Description)?;
    let what = "entries: must be an array of 1 to 256 items";
    let items = top
        .get(K::Entries.as_str())
        .ok_or_else(|| At("").fail(what))
        .and_then(|v| list(v, what))?;
    if items.is_empty() {
        return Err(At("").fail(what));
    }
    let mut out: Vec<EntryItem> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let at = format!("entries[{i}]: ");
        let item = item_of(item, &at, &ENTRY)?;
        let (key, name) = match (item.get(K::Key.as_str()), item.get(K::Name.as_str())) {
            (Some(_), None) => (
                number(item, K::Key)
                    .ok_or_else(|| At(&at).fail("key: must be \"0x\" and 16 hex digits"))?,
                None,
            ),
            (None, Some(n)) => {
                let name = n
                    .as_str()
                    .filter(|n| entry_name(n))
                    .ok_or_else(|| {
                        At(&at).fail(
                            "name: 1 to 80 lowercase letters, digits or _, not a number or a device name",
                        )
                    })?
                    .to_owned();
                (hash::name_hash(&name), Some(name))
            }
            _ => return Err(At(&at).fail("key, name: one of them")),
        };
        let from = number(item, K::From).ok_or_else(|| {
            At(&at).fail("from: must be \"0x\" and 16 hex digits (the stock entry's key)")
        })?;
        if key == from {
            return Err(At(&at).fail("key: another key than from"));
        }
        let ext = ext_of(item.get(K::Ext.as_str()), &at)?;
        let (file, archive) = place(item, &at, (K::File, K::Archive))?;
        if out.iter().any(|(e, _)| e.key == key) {
            return Err(At(&at).fail("key: given twice"));
        }
        let diff = match item.get(K::Diff.as_str()) {
            Some(d) => Some(path(d, &at)?),
            None => None,
        };
        let entry = StockEntry {
            key,
            name,
            ext: ext.to_owned(),
            from,
            file,
            archive,
            diff: None,
        };
        out.push((entry, diff));
    }
    Ok(out)
}

/// Whether vise-vfs takes `name` as a new entry's: 1 to 80 lowercase letters, digits or `_`, not
/// `0x` and 16 hex digits, not a Windows device name.
fn entry_name(name: &str) -> bool {
    let device = DEVICES.contains(&name)
        || NUMBERED_DEVICES.iter().any(|d| {
            name.strip_prefix(d)
                .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
        });
    (1..=MAX_ENTRY_NAME).contains(&name.len())
        && name
            .bytes()
            .all(|b| b == b'_' || b.is_ascii_digit() || b.is_ascii_lowercase())
        && entry_number(name).is_none()
        && !device
}

/// The manifest `text` as a JSON object, a byte order mark before it skipped.
fn object(text: &str) -> Result<Object, Error> {
    if text.len() > MAX_MANIFEST {
        return Err(Error::Large);
    }
    let json: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(Error::Json)?;
    match json {
        serde_json::Value::Object(o) => Ok(o),
        _ => Err(Error::NotObject),
    }
}

/// Where in the manifest an error is (`parts[2]: `), empty at its top.
#[derive(Clone, Copy)]
struct At<'a>(&'a str);

impl At<'_> {
    /// The error `what` here.
    fn fail(self, what: &'static str) -> Error {
        Error::Value {
            at: self.0.to_owned(),
            what,
        }
    }
}

/// An error for the first key of `o` not among `allowed`.
fn known<K: AsRef<str>>(o: &Object, allowed: &[K], at: &str) -> Result<(), Error> {
    match o
        .keys()
        .find(|k| !allowed.iter().any(|a| a.as_ref() == k.as_str()))
    {
        Some(key) => Err(Error::Key {
            at: at.to_owned(),
            key: key.clone(),
        }),
        None => Ok(()),
    }
}

fn schema<K: AsRef<str>>(o: &Object, key: K, want: &'static str) -> Result<(), Error> {
    let given = o.get(key.as_ref()).and_then(serde_json::Value::as_str);
    if given == Some(want) {
        Ok(())
    } else {
        Err(Error::Schema(want))
    }
}

/// An error when `o`'s `key` is there and no string.
fn description<K: AsRef<str>>(o: &Object, key: K) -> Result<(), Error> {
    match o.get(key.as_ref()) {
        Some(v) if !v.is_string() => Err(At("").fail("description, note: must be a string")),
        _ => Ok(()),
    }
}

/// `v` as an array of at most [`MAX_ITEMS`] items, else `what`.
fn list<'a>(
    v: &'a serde_json::Value,
    what: &'static str,
) -> Result<&'a Vec<serde_json::Value>, Error> {
    v.as_array()
        .filter(|a| a.len() <= MAX_ITEMS)
        .ok_or_else(|| At("").fail(what))
}

/// An item of a list at `at`: an object of the keys `allowed`, its `note` a string if given.
fn item_of<'a, K: AsRef<str> + Copy>(
    item: &'a serde_json::Value,
    at: &str,
    allowed: &[K],
) -> Result<&'a Object, Error> {
    let o = item
        .as_object()
        .ok_or_else(|| At(at).fail("must be an object"))?;
    known(o, allowed, at)?;
    if o.get(Key::Note.as_str()).is_some_and(|n| !n.is_string()) {
        return Err(At(at).fail("note: must be a string"));
    }
    Ok(o)
}

/// A path vise-vfs takes (`package_paths.hpp` `normalize_relative`), with `/` between its parts.
fn path(v: &serde_json::Value, at: &str) -> Result<String, Error> {
    let p = v.as_str().ok_or_else(|| At(at).fail("must be a string"))?;
    let why = if p.is_empty() {
        Some("empty path")
    } else if p.len() > MAX_PATH {
        Some("path longer than 250 bytes")
    } else if p.starts_with(['/', '\\']) {
        Some("absolute path")
    } else if p.split(['/', '\\']).any(text::dot_or_empty) {
        Some("empty, '.' or '..' path segment")
    } else if p
        .chars()
        .any(|c| c.is_ascii_control() || NOT_IN_PATH.contains(&c))
    {
        Some("character not allowed in a path")
    } else {
        None
    };
    match why {
        Some(what) => Err(At(at).fail(what)),
        None => Ok(p.replace('\\', "/")),
    }
}

/// The path `o`'s `key` gives.
fn data<K: AsRef<str>>(o: &Object, key: K, at: &str) -> Result<String, Error> {
    let v = o
        .get(key.as_ref())
        .ok_or_else(|| At(at).fail("data: must be a string"))?;
    path(v, at)
}

/// `o`'s `key` as an entry number: `0x` and 16 hex digits, not 0.
fn number<K: AsRef<str>>(o: &Object, key: K) -> Option<u64> {
    entry_number(o.get(key.as_ref())?.as_str()?)
}

fn entry_number(s: &str) -> Option<u64> {
    let digits = s
        .strip_prefix(HEX_PREFIX)
        .or_else(|| s.strip_prefix("0X"))?;
    if digits.len() != ENTRY_DIGITS || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(digits, HEX).ok().filter(|&n| n != 0)
}

/// The game archive (`file`, relative `.rpf`) and nested archive (`archive`, 0: none) keys `keys`
/// of `o` give.
fn place<K: AsRef<str> + Copy>(o: &Object, at: &str, keys: (K, K)) -> Result<(String, u64), Error> {
    let (file, archive) = keys;
    let file = o
        .get(file.as_ref())
        .and_then(|v| path(v, at).ok())
        .filter(|f| archive_path(f))
        .ok_or_else(|| {
            At(at).fail("file: the game archive holding the entry, a relative .rpf path")
        })?;
    let archive = if o.contains_key(archive.as_ref()) {
        number(o, archive).ok_or_else(|| {
            At(at).fail("archive: must be \"0x\" and 16 hex digits (the nested archive's key)")
        })?
    } else {
        0
    };
    Ok((file, archive))
}

/// The entry type `v` gives: 1 to 8 lowercase letters or digits.
fn ext_of<'a>(v: Option<&'a serde_json::Value>, at: &str) -> Result<&'a str, Error> {
    v.and_then(serde_json::Value::as_str)
        .filter(|e| entry_type(e))
        .ok_or_else(|| At(at).fail("ext: 1 to 8 lowercase letters or digits"))
}

/// Diff `i` of the manifest.
fn diff(i: usize, item: &serde_json::Value) -> Result<DiffItem, Error> {
    let at = format!("diffs[{i}]: ");
    let item = item_of(item, &at, &DIFF)?;
    let no_entry = || At(&at).fail("entry: must be \"0x\" and 16 hex digits, or a table name");
    let entry = (item.get(Key::Entry.as_str()))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(no_entry)?;
    let (key, table) = if let Some(key) = table_key(entry) {
        (key, true)
    } else {
        let key = entry_number(entry).ok_or_else(no_entry)?;
        (key, is_table(key))
    };
    let placed = [Key::File, Key::Archive]
        .iter()
        .any(|k| item.contains_key(k.as_str()));
    let place = match (table, placed) {
        (true, true) => {
            return Err(At(&at).fail("file, archive: not given for a table (its archive is known)"));
        }
        (true, false) => None,
        (false, _) => Some(place(item, &at, (Key::File, Key::Archive))?),
    };
    let ext = match item.get(Key::Ext.as_str()) {
        None => DEFAULT_EXT,
        given => ext_of(given, &at)?,
    };
    Ok(DiffItem {
        index: i,
        key,
        ext: ext.to_owned(),
        place,
        data: data(item, Key::Data, &at)?,
    })
}

/// A clone, at `at`, and the first field it sets to a number past 32 bits, if any.
fn clone(item: &serde_json::Value, at: &str) -> Result<(PackageClone, Option<String>), Error> {
    let item = item_of(item, at, &CLONE)?;
    let table = (item.get(Key::Table.as_str())).and_then(serde_json::Value::as_str);
    let name = |k: Key| {
        (item.get(k.as_str()))
            .and_then(serde_json::Value::as_str)
            .filter(|n| clone_name(n))
            .map(str::to_owned)
            .ok_or_else(|| {
                At(at).fail("from, as: a model name, 1 to 15 lowercase letters, digits or _")
            })
    };
    let from = name(Key::From)?;
    let to = name(Key::As)?;
    if from == to {
        return Err(At(at).fail("as: another name than from"));
    }
    let (set, sheets) = (item.get(Key::Set.as_str()), item.get(Key::Sheets.as_str()));
    if table == Some(PartKind::Walk.as_str()) {
        if set.is_some() || sheets.is_some() {
            return Err(At(at).fail("set, sheets: only for the register and the handling"));
        }
        return Ok((PackageClone::Walk { from, to }, None));
    }
    if table == Some(PartKind::Handling.as_str()) {
        if sheets.is_some() {
            return Err(At(at).fail("sheets: only for the register"));
        }
        let set = match set {
            None => Vec::new(),
            Some(s) => numbers(s, at)?,
        };
        return Ok((PackageClone::Handling { from, to, set }, None));
    }
    if table != Some(Key::Register.as_str()) {
        return Err(At(at).fail("table: register, walk or handling"));
    }
    let (set, wide) = match set {
        None => (Vec::new(), None),
        Some(s) => sets(s, at)?,
    };
    let sheets = match sheets {
        None => Vec::new(),
        Some(s) => sheets_of(s, at)?,
    };
    let row = CloneRow {
        from,
        to,
        set,
        sheets,
    };
    Ok((PackageClone::Register(row), wide))
}

/// A register clone's `set`, and the first field of a number past 32 bits, which Autoport has no
/// value for.
type Sets = (Vec<(String, CloneValue)>, Option<String>);

/// A register clone's `set` ([`Sets`]): at most 64 fields, each a name (1 to 255 bytes), a whole
/// number or `[red, green, blue]`.
fn sets(s: &serde_json::Value, at: &str) -> Result<Sets, Error> {
    let fields = s
        .as_object()
        .filter(|o| o.len() <= CLONE_SETS)
        .ok_or_else(|| At(at).fail("set: an object of at most 64 fields"))?;
    let mut out = Vec::new();
    let mut wide = None;
    for (field, v) in fields {
        if field.is_empty() || field.len() > CLONE_SET_NAME {
            return Err(At(at).fail("set: a field name of 1 to 255 bytes"));
        }
        let rgb = || -> Option<[u8; 3]> {
            let [red, green, blue] = v.as_array()?.as_slice() else {
                return None;
            };
            let byte = |part: &serde_json::Value| u8::try_from(part.as_u64()?).ok();
            Some([byte(red)?, byte(green)?, byte(blue)?])
        };
        let value_of = if let Some(n) = v
            .as_str()
            .filter(|n| (1..=CLONE_SET_NAME).contains(&n.len()))
        {
            CloneValue::Name(n.to_owned())
        } else if v.is_i64() || v.is_u64() {
            let Some(n) = v.as_i64().map(i32::try_from).and_then(Result::ok) else {
                wide.get_or_insert_with(|| field.clone());
                continue;
            };
            CloneValue::Number(n)
        } else if let Some(rgb) = rgb() {
            CloneValue::Rgb(rgb)
        } else {
            return Err(
                At(at).fail("set: a name (1 to 255 bytes), a whole number or [red, green, blue]")
            );
        };
        out.push((field.clone(), value_of));
    }
    Ok((out, wide))
}

/// A handling clone's `set`: at most 64 fields, each a name (1 to 255 bytes) and a number.
fn numbers(s: &serde_json::Value, at: &str) -> Result<Vec<(String, serde_json::Number)>, Error> {
    let fields = s
        .as_object()
        .filter(|o| o.len() <= CLONE_SETS)
        .ok_or_else(|| At(at).fail("set: an object of at most 64 fields"))?;
    fields
        .iter()
        .map(|(field, v)| match v {
            serde_json::Value::Number(n) if (1..=CLONE_SET_NAME).contains(&field.len()) => {
                Ok((field.clone(), n.clone()))
            }
            _ => Err(At(at).fail("set: a field name of 1 to 255 bytes and a number")),
        })
        .collect()
}

/// A register clone's `sheets`: known ones, each once.
fn sheets_of(s: &serde_json::Value, at: &str) -> Result<Vec<&'static str>, Error> {
    let not_sheets =
        || At(at).fail("sheets: an array of vehicleinfostr, hullinfo, handlinginfo, each once");
    let mut out: Vec<&'static str> = Vec::new();
    for sheet in s.as_array().ok_or_else(not_sheets)? {
        let known = (sheet.as_str())
            .and_then(|n| SHEETS.iter().find(|k| **k == n))
            .copied()
            .ok_or_else(not_sheets)?;
        if out.contains(&known) {
            return Err(not_sheets());
        }
        out.push(known);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::hash;

    const HEAD: &str = r#""schema":"vise.table_merge.v1""#;

    fn rejected(body: &str) -> String {
        tables(&format!("{{{HEAD},{body}}}"))
            .unwrap_err()
            .to_string()
    }

    /// Every list as the README gives it.
    #[test]
    fn reads_the_rows_as_vise_vfs_takes_them() {
        let text = r#"{"schema":"vise.table_merge.v1","description":"d",
            "vehicles":["mycar","mycar","two"],
            "register":"mycar.s21reg",
            "parts":[{"table":"models","data":"parts\\models.s21psin"},{"table":"walk","data":"w.bin","note":"n"}],
            "diffs":[
                {"entry":"0x0123456789abcdef","file":"packs.rpf","archive":"0x323df7ea46ec4c21","data":"sheet.s21diff"},
                {"entry":"handling","data":"handling.s21diff"},
                {"entry":"0x00000000000000ab","ext":"ymt","file":"x64\\a.RPF","data":"b.s21diff"}],
            "clone":[
                {"table":"register","from":"akane","as":"mycar","set":{"vehicleClass":"VC_SPORT","paint":[200,30,30],"year":-1,"big":4294967296},
                 "sheets":["vehicleinfostr","hullinfo"]},
                {"table":"register","from":"akane","as":"two"},
                {"table":"walk","from":"akane","as":"mycar"},
                {"table":"handling","from":"akane","as":"mycar","set":{"0xb4e0f8b0/fMass":1450.5}}]}"#;
        let t = tables(text).unwrap();
        assert_eq!(t.vehicles, ["mycar", "two"]);
        assert_eq!(t.register.as_deref(), Some("mycar.s21reg"));
        assert_eq!(
            t.parts,
            [
                (PartKind::Models, "parts/models.s21psin".to_owned()),
                (PartKind::Walk, "w.bin".to_owned())
            ]
        );
        assert_eq!(t.diffs.len(), 3);
        assert_eq!(
            t.diffs[0].place,
            Some(("packs.rpf".to_owned(), 0x323d_f7ea_46ec_4c21))
        );
        assert_eq!(
            (t.diffs[0].key, t.diffs[0].ext.as_str()),
            (0x0123_4567_89ab_cdef, "zmt")
        );
        assert_eq!(
            (t.diffs[1].key, &t.diffs[1].place),
            (0xffa8_4d3f_6db6_3be3, &None)
        );
        assert_eq!(t.diffs[2].place, Some(("x64/a.RPF".to_owned(), 0)));
        assert_eq!(t.diffs[2].ext, "ymt");
        // the clone setting a number past 32 bits is left out, the others kept
        assert_eq!(t.left.len(), 1);
        assert!(t.left[0].starts_with("clone[0]: as mycar: left out; its set.big"));
        let names: Vec<(&str, &str)> = t.clones.iter().map(|c| (c.table(), c.to())).collect();
        assert_eq!(
            names,
            [
                ("register", "two"),
                ("walk", "mycar"),
                ("handling", "mycar")
            ]
        );
        let PackageClone::Handling { set, .. } = &t.clones[2] else {
            panic!("not a handling clone");
        };
        assert_eq!(set[0].0, "0xb4e0f8b0/fMass");
        assert_eq!(set[0].1.as_f64(), Some(1450.5));
    }

    #[test]
    fn rejects_what_vise_vfs_rejects() {
        assert!(rejected(r#""extra":1"#).contains("unknown key 'extra'"));
        assert!(
            tables(r#"{"schema":"v2","vehicles":["a"]}"#)
                .unwrap_err()
                .to_string()
                .contains("schema")
        );
        assert!(
            tables(&format!("{{{HEAD}}}"))
                .unwrap_err()
                .to_string()
                .starts_with("nothing to merge")
        );
        assert!(rejected(r#""vehicles":["a b"]"#).starts_with("vehicles[0]"));
        assert!(rejected(r#""register":"../r.s21reg""#).contains("'..'"));
        assert!(rejected(r#""register":"c:/r.s21reg""#).contains("character"));
        assert!(
            rejected(r#""parts":[{"table":"register","data":"a"}]"#).starts_with("parts[0]: table")
        );
        assert!(
            rejected(r#""parts":[{"table":"models","data":"a","x":1}]"#)
                .contains("unknown key 'x'")
        );
        let placed = r#""diffs":[{"entry":"handling","file":"data.rpf","data":"a"}]"#;
        assert!(rejected(placed).contains("not given for a table"));
        assert!(
            rejected(r#""diffs":[{"entry":"0x1","file":"a.rpf","data":"a"}]"#).contains("entry")
        );
        assert!(
            rejected(r#""diffs":[{"entry":"0x0000000000000001","file":"a.txt","data":"a"}]"#)
                .contains("file")
        );
        assert!(
            rejected(r#""clone":[{"table":"walk","from":"a","as":"a"}]"#).contains("another name")
        );
        let twice = r#""clone":[{"table":"walk","from":"a","as":"b"},{"table":"walk","from":"c","as":"b"}]"#;
        assert!(rejected(twice).starts_with("clone[1]: as"));
        assert!(
            rejected(r#""clone":[{"table":"walk","from":"a","as":"b","set":{}}]"#)
                .contains("only for the register")
        );
        assert!(
            rejected(r#""clone":[{"table":"rims","from":"a","as":"b"}]"#)
                .contains("register, walk or handling")
        );
        assert!(rejected(r#""clone":[{"table":"register","from":"a","as":"b","sheets":["hullinfo","hullinfo"]}]"#).contains("each once"));
        assert!(
            rejected(r#""clone":[{"table":"handling","from":"a","as":"b","set":{"f":"x"}}]"#)
                .contains("a number")
        );
        assert!(
            rejected(r#""clone":[{"table":"register","from":"a","as":"b","set":{"f":[1,2]}}]"#)
                .contains("set:")
        );
        assert!(matches!(tables("[]"), Err(Error::NotObject)));
        assert!(matches!(
            tables(&" ".repeat(MAX_MANIFEST + 1)),
            Err(Error::Large)
        ));
    }

    #[test]
    fn reads_stock_entries() {
        let text = r#"{"schema":"vise.stock_entries.v1","entries":[
            {"key":"0x0123456789abcdef","ext":"zmt","from":"0x89abcdef01234567","file":"packs.rpf","archive":"0x323df7ea46ec4c21","note":"n"},
            {"key":"0x0000000000000002","ext":"zft","from":"0x0000000000000001","file":"levels.rpf"}]}"#;
        let e = entries(text).unwrap();
        assert_eq!(e.len(), 2);
        assert_eq!(
            e[0],
            (
                StockEntry {
                    key: 0x0123_4567_89ab_cdef,
                    name: None,
                    ext: "zmt".into(),
                    from: 0x89ab_cdef_0123_4567,
                    file: "packs.rpf".into(),
                    archive: 0x323d_f7ea_46ec_4c21,
                    diff: None,
                },
                None
            )
        );
        assert_eq!(e[1].0.archive, 0);
        // VISE 1.3.0: a new name, whose hash is its key, and a diff
        let named = entries(r#"{"schema":"vise.stock_entries.v1","entries":[
            {"name":"mine_vehicleinfostr","ext":"zmt","from":"0x0000000000000001","file":"packs.rpf","diff":"d/mine.s21diff"}]}"#).unwrap();
        assert_eq!(named[0].0.name.as_deref(), Some("mine_vehicleinfostr"));
        assert_eq!(named[0].0.key, hash::name_hash("mine_vehicleinfostr"));
        assert_eq!(named[0].1.as_deref(), Some("d/mine.s21diff"));
        let rejected = |body: &str| {
            entries(&format!(
                r#"{{"schema":"vise.stock_entries.v1","entries":[{body}]}}"#
            ))
            .unwrap_err()
            .to_string()
        };
        assert!(rejected("").contains("1 to 256"));
        for name in ["Mine", "nul", "com1", "0x0000000000000002", ""] {
            let body = format!(
                r#"{{"name":"{name}","ext":"zmt","from":"0x0000000000000001","file":"a.rpf"}}"#
            );
            assert!(rejected(&body).contains("name: "), "{name}");
        }
        let both = r#"{"key":"0x0000000000000002","name":"a","ext":"zmt","from":"0x0000000000000001","file":"a.rpf"}"#;
        assert!(rejected(both).contains("one of them"));
        let one = r#"{"key":"0x0000000000000002","ext":"zmt","from":"0x0000000000000001","file":"a.rpf"}"#;
        assert!(rejected(&format!("{one},{one}")).contains("given twice"));
        assert!(rejected(r#"{"key":"0x0000000000000001","ext":"zmt","from":"0x0000000000000001","file":"a.rpf"}"#).contains("another key"));
        assert!(
            rejected(r#"{"key":"0x0000000000000002","from":"0x0000000000000001","file":"a.rpf"}"#)
                .contains("ext")
        );
        assert!(rejected(r#"{"key":"0x0000000000000002","ext":"zmt","from":"0x0000000000000001","file":"a.rpf","x":1}"#).contains("unknown key 'x'"));
    }
}
