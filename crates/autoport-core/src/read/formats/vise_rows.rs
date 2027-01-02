//! A VISE package's rows of the shared tables (`tables/tables.json`, `vise.table_merge.v1`) and
//! its stock entries under new keys (`entries/entries.json`, `vise.stock_entries.v1`), as vise-vfs
//! 1.2.6 reads them (`src/table_merge.hpp` `parse_manifest`, `src/stock_entries.hpp`
//! `parse_manifest`). A manifest that does not parse, is past 1 MiB, has a key vise-vfs does not
//! know, a path it does not take or a value out of its limits is rejected whole ([`Error`]).
//!
//! The data files the manifest names are read by the caller (`read/scan/vise_package.rs`).

use crate::ir::vise::{
    CLONE_SET_NAME, CLONE_SETS, CloneRow, CloneValue, MAX_ITEMS, MAX_PATH, PackageClone, SCHEMA,
    archive_path, car_name, clone_name, entry_type, is_table, table_key,
};
use crate::ir::vise_package::{ENTRIES_SCHEMA, StockEntry};
use crate::names::{Name as _, PartKind, StockEntriesKey, TableMergeKey as Key};
use crate::text::{HEX, MIB_SHIFT};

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
const ENTRY: [StockEntriesKey; 6] = [
    StockEntriesKey::Key,
    StockEntriesKey::Ext,
    StockEntriesKey::From,
    StockEntriesKey::File,
    StockEntriesKey::Archive,
    StockEntriesKey::Note,
];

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
                    value(
                        &at,
                        "table: one of models, walk, tints, rig, rims, handling",
                    )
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
                return Err(value(&at, "as: cloned into this table already"));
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

/// Reads `text`, a package's `entries/entries.json`.
///
/// # Errors
/// What vise-vfs rejects the manifest for ([`Error`]).
pub fn entries(text: &str) -> Result<Vec<StockEntry>, Error> {
    type K = StockEntriesKey;
    let top = object(text)?;
    known(&top, &ENTRIES_TOP, "")?;
    schema(&top, K::Schema, ENTRIES_SCHEMA)?;
    description(&top, K::Description)?;
    let what = "entries: must be an array of 1 to 256 items";
    let items = top
        .get(K::Entries.as_str())
        .ok_or_else(|| value("", what))
        .and_then(|v| list(v, what))?;
    if items.is_empty() {
        return Err(value("", what));
    }
    let mut out: Vec<StockEntry> = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let at = format!("entries[{i}]: ");
        let item = item_of(item, &at, &ENTRY)?;
        let key = number(item, K::Key)
            .ok_or_else(|| value(&at, "key: must be \"0x\" and 16 hex digits"))?;
        let from = number(item, K::From).ok_or_else(|| {
            value(
                &at,
                "from: must be \"0x\" and 16 hex digits (the stock entry's key)",
            )
        })?;
        if key == from {
            return Err(value(&at, "key: another key than from"));
        }
        let ext = (item.get(K::Ext.as_str()))
            .and_then(serde_json::Value::as_str)
            .filter(|e| entry_type(e))
            .ok_or_else(|| value(&at, "ext: 1 to 8 lowercase letters or digits"))?;
        let (file, archive) = place(item, &at, (K::File, K::Archive))?;
        if out.iter().any(|e| e.key == key) {
            return Err(value(&at, "key: given twice"));
        }
        out.push(StockEntry {
            key,
            ext: ext.to_owned(),
            from,
            file,
            archive,
        });
    }
    Ok(out)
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

fn value(at: &str, what: &'static str) -> Error {
    Error::Value {
        at: at.to_owned(),
        what,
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
        Some(v) if !v.is_string() => Err(value("", "description, note: must be a string")),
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
        .ok_or_else(|| value("", what))
}

/// An item of a list at `at`: an object of the keys `allowed`, its `note` a string if given.
fn item_of<'a, K: AsRef<str> + Copy>(
    item: &'a serde_json::Value,
    at: &str,
    allowed: &[K],
) -> Result<&'a Object, Error> {
    let o = item
        .as_object()
        .ok_or_else(|| value(at, "must be an object"))?;
    known(o, allowed, at)?;
    if o.get(Key::Note.as_str()).is_some_and(|n| !n.is_string()) {
        return Err(value(at, "note: must be a string"));
    }
    Ok(o)
}

/// A path vise-vfs takes (`package_paths.hpp` `normalize_relative`), with `/` between its parts.
fn path(v: &serde_json::Value, at: &str) -> Result<String, Error> {
    let p = v.as_str().ok_or_else(|| value(at, "must be a string"))?;
    let why = if p.is_empty() {
        Some("empty path")
    } else if p.len() > MAX_PATH {
        Some("path longer than 250 bytes")
    } else if p.starts_with(['/', '\\']) {
        Some("absolute path")
    } else if p.split(['/', '\\']).any(crate::text::dot_or_empty) {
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
        Some(what) => Err(value(at, what)),
        None => Ok(p.replace('\\', "/")),
    }
}

/// The path `o`'s `key` gives.
fn data<K: AsRef<str>>(o: &Object, key: K, at: &str) -> Result<String, Error> {
    let v = o
        .get(key.as_ref())
        .ok_or_else(|| value(at, "data: must be a string"))?;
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
            value(
                at,
                "file: the game archive holding the entry, a relative .rpf path",
            )
        })?;
    let archive = match o.get(archive.as_ref()) {
        None => 0,
        Some(_) => number(o, archive).ok_or_else(|| {
            value(
                at,
                "archive: must be \"0x\" and 16 hex digits (the nested archive's key)",
            )
        })?,
    };
    Ok((file, archive))
}

/// Diff `i` of the manifest.
fn diff(i: usize, item: &serde_json::Value) -> Result<DiffItem, Error> {
    let at = format!("diffs[{i}]: ");
    let item = item_of(item, &at, &DIFF)?;
    let bad_entry = || {
        value(
            &at,
            "entry: must be \"0x\" and 16 hex digits, or a table name",
        )
    };
    let entry = (item.get(Key::Entry.as_str()))
        .and_then(serde_json::Value::as_str)
        .ok_or_else(bad_entry)?;
    let (key, table) = match table_key(entry) {
        Some(key) => (key, true),
        None => {
            let key = entry_number(entry).ok_or_else(bad_entry)?;
            (key, is_table(key))
        }
    };
    let placed = [Key::File, Key::Archive]
        .iter()
        .any(|k| item.contains_key(k.as_str()));
    let place = match (table, placed) {
        (true, true) => {
            return Err(value(
                &at,
                "file, archive: not given for a table (its archive is known)",
            ));
        }
        (true, false) => None,
        (false, _) => Some(place(item, &at, (Key::File, Key::Archive))?),
    };
    let ext = match item.get(Key::Ext.as_str()) {
        None => DEFAULT_EXT,
        Some(e) => e
            .as_str()
            .filter(|e| entry_type(e))
            .ok_or_else(|| value(&at, "ext: 1 to 8 lowercase letters or digits"))?,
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
                value(
                    at,
                    "from, as: a model name, 1 to 15 lowercase letters, digits or _",
                )
            })
    };
    let (from, to) = (name(Key::From)?, name(Key::As)?);
    if from == to {
        return Err(value(at, "as: another name than from"));
    }
    let (set, sheets) = (item.get(Key::Set.as_str()), item.get(Key::Sheets.as_str()));
    if table == Some(PartKind::Walk.as_str()) {
        if set.is_some() || sheets.is_some() {
            return Err(value(at, "set, sheets: only for the register"));
        }
        return Ok((PackageClone::Walk { from, to }, None));
    }
    if table != Some(Key::Register.as_str()) {
        return Err(value(at, "table: register or walk"));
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
        .ok_or_else(|| value(at, "set: an object of at most 64 fields"))?;
    let mut out = Vec::new();
    let mut wide = None;
    for (field, v) in fields {
        if field.is_empty() || field.len() > CLONE_SET_NAME {
            return Err(value(at, "set: a field name of 1 to 255 bytes"));
        }
        let rgb = || -> Option<[u8; 3]> {
            let a = v.as_array()?;
            let [r, g, b] = a.as_slice() else {
                return None;
            };
            let c = |x: &serde_json::Value| u8::try_from(x.as_u64()?).ok();
            Some([c(r)?, c(g)?, c(b)?])
        };
        let value_of = if let Some(n) = v
            .as_str()
            .filter(|n| (1..=CLONE_SET_NAME).contains(&n.len()))
        {
            CloneValue::Name(n.to_owned())
        } else if v.is_i64() || v.is_u64() {
            match v.as_i64().and_then(|n| i32::try_from(n).ok()) {
                Some(n) => CloneValue::Number(n),
                None => {
                    wide.get_or_insert_with(|| field.clone());
                    continue;
                }
            }
        } else if let Some(rgb) = rgb() {
            CloneValue::Rgb(rgb)
        } else {
            return Err(value(
                at,
                "set: a name (1 to 255 bytes), a whole number or [red, green, blue]",
            ));
        };
        out.push((field.clone(), value_of));
    }
    Ok((out, wide))
}

/// A register clone's `sheets`: known ones, each once.
fn sheets_of(s: &serde_json::Value, at: &str) -> Result<Vec<&'static str>, Error> {
    let bad = || {
        value(
            at,
            "sheets: an array of vehicleinfostr, hullinfo, handlinginfo, each once",
        )
    };
    let mut out: Vec<&'static str> = Vec::new();
    for sheet in s.as_array().ok_or_else(bad)? {
        let known = (sheet.as_str())
            .and_then(|n| SHEETS.iter().find(|k| **k == n))
            .copied()
            .ok_or_else(bad)?;
        if out.contains(&known) {
            return Err(bad());
        }
        out.push(known);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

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
                {"table":"walk","from":"akane","as":"mycar"}]}"#;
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
        assert_eq!(names, [("register", "two"), ("walk", "mycar")]);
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
                .contains("register or walk")
        );
        assert!(rejected(r#""clone":[{"table":"register","from":"a","as":"b","sheets":["hullinfo","hullinfo"]}]"#).contains("each once"));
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
            StockEntry {
                key: 0x0123_4567_89ab_cdef,
                ext: "zmt".into(),
                from: 0x89ab_cdef_0123_4567,
                file: "packs.rpf".into(),
                archive: 0x323d_f7ea_46ec_4c21,
            }
        );
        assert_eq!(e[1].archive, 0);
        let rejected = |body: &str| {
            entries(&format!(
                r#"{{"schema":"vise.stock_entries.v1","entries":[{body}]}}"#
            ))
            .unwrap_err()
            .to_string()
        };
        assert!(rejected("").contains("1 to 256"));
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
