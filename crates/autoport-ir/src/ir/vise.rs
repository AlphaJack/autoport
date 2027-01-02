//! The rows vise-vfs merges into the shared tables at its start: `tables/tables.json`.
//!
//! VISE reads a package's `tables/tables.json` (`vise.table_merge.v1`) and its data files
//! (`plugins/vise-vfs/README.md`, "Shared tables").
//!
//! vise-vfs merges every package's rows into the stock tables and serves each merged table in place
//! of the stock entry, over any package's whole copy of it. It takes car names for the content list,
//! `S21PSIN1` fragments of the models, rims and handling lists, walk, rig and tint items, one
//! register fragment (`S21REG01`) and `S21DIFF1` diffs of stock entries. [`tables`] hands it a table only
//! when it takes every row Autoport puts in that table, so the two never both change one entry;
//! the register's fragment is made by the caller ([`Tables::hand_register`]), with the add-ons'
//! catalogue rows added by the package (`catalogue.rs`): as [`CloneRow`]s vise-vfs builds from the
//! stock register, else in the fragment. The tints vise-vfs serves in a `common.rpf` it rebuilds,
//! only when the player sets `allow_unsigned_archives = 1`. Autoport stages the others whole:
//! - a table that a vicerpf patch or an entry replaced by its path changes too: Autoport applies
//!   them over its own merge, and a path it cannot tell apart from the lists' counts for each
//! - an entry replaced whole, or by a diff that changes its virtual size or of a type not known

use std::collections::BTreeMap;

use vicerpf_cars::newcar;

use super::s21::Fragment;
use super::{Base, Car, RowSet, TableId, TableRows};
use crate::ir::HandlingField;
use crate::names::PartKind;
use crate::text::{dot_or_empty, lower_alnum, short_list};

mod by_pack;

/// The package folder vise-vfs reads the rows from, and its manifest.
pub const DIR: &str = "tables";
pub const MANIFEST: &str = "tables.json";
pub const SCHEMA: &str = "vise.table_merge.v1";
/// vise-vfs's most items in one list of the manifest (car names, parts, diffs).
pub const MAX_ITEMS: usize = 256;
/// vise-vfs's longest car name.
const MAX_NAME: usize = 15;
/// vise-vfs's largest data file.
pub const MAX_DATA: usize = 64 << crate::text::MIB_SHIFT;
/// vise-vfs's longest path.
pub const MAX_PATH: usize = 250;
/// vise-vfs's longest entry type (`ext`).
const MAX_EXT: usize = 8;
/// The manifest's name of the content list.
const VEHICLES: &str = "vehicles";
/// The content list's file name, as Autoport stages it.
const CONTENT_FILE: &str = "vehiclecontent.zmt";

/// The register, its file name as Autoport stages it whole, and its fragment's file under [`DIR`].
const REGISTER: u64 = 0x6c51_5f36_5f7b_df08;
pub const REGISTER_FILE: &str = "lights_and_vehicleinfo.zmt";
pub const REGISTER_DATA: &str = "register.s21reg";
/// The manifest's key of the register fragment.
const REGISTER_KEY: &str = "register";
/// The tint list, which vise-vfs serves only with its opt-in ([`TINTS_OPT_IN`]).
const TINTS: u64 = 0x2479_39e0_c7e0_3c72;
/// The walk list, which a clone may add a row to.
const WALK: u64 = 0x9cb6_b7b0_81fc_d2d2;
/// The manifest's key of the rows vise-vfs copies from stock vehicles at each scan (VISE #673),
/// and the table of those Autoport writes.
const CLONE_KEY: &str = "clone";
const CLONE_TABLE: &str = "register";
/// A clone row's keys of its table and of its new name.
const CLONE_OF: &str = "table";
const CLONE_AS: &str = "as";
/// vise-vfs's longest model name in a clone (`from`, `as`).
const CLONE_NAME: usize = 15;
/// vise-vfs's most fields one clone sets.
pub const CLONE_SETS: usize = 64;
/// vise-vfs's longest name a clone sets (a field, or a value given by name).
pub const CLONE_SET_NAME: usize = 255;
/// vise-vfs's most clones in one manifest.
pub const MAX_CLONES: usize = MAX_ITEMS;

/// A value a clone sets in a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CloneValue {
    /// An enum entry's name, or a key: a name (its joaat) or `0x` and 8 hex digits.
    Name(String),
    Number(i32),
    /// Red, green and blue of a colour.
    Rgb([u8; 3]),
}

/// A `clone` row of the register: the stock vehicle `from`'s rows under the name `to`.
///
/// vise-vfs copies them (its group, the appearances and presets of its family, its model) at each
/// scan from the player's own register, where Autoport would ship a register fragment of them
/// (`plugins/vise-vfs/README.md`, "Clones").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloneRow {
    pub from: String,
    pub to: String,
    /// Fields by the register's own names, set on the copied appearances and model wherever they
    /// have them.
    pub set: Vec<(String, CloneValue)>,
    /// The sheets the new model names as its own (`<to>_<sheet>`) in place of the donor's
    /// (`vehicleinfostr`, `hullinfo`, `handlinginfo`); with `handlinginfo`, its handling id too.
    pub sheets: Vec<&'static str>,
}

/// Whether vise-vfs takes `name` as a clone's model name: 1 to 15 lowercase letters, digits or `_`.
#[must_use]
pub fn clone_name(name: &str) -> bool {
    name.len() <= CLONE_NAME && crate::vise::valid(name)
}

/// A `clone` row of a VISE package in a pack (`packages/<id>/tables/tables.json`), which Autoport
/// carries into its own manifest ([`Tables::carry_clones`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageClone {
    Register(CloneRow),
    /// The stock vehicle `from`'s walk entry under the name `to`, merged as a `walk` part.
    Walk {
        from: String,
        to: String,
    },
    /// The stock vehicle `from`'s handling item under the name `to`, with numbers `set` by
    /// `<record type>/<path>` (VISE 1.3.0).
    Handling {
        from: String,
        to: String,
        set: Vec<(String, serde_json::Number)>,
    },
}

impl PackageClone {
    /// The table it adds rows to, as the manifest names it.
    #[must_use]
    pub const fn table(&self) -> &'static str {
        match self {
            Self::Register(_) => CLONE_TABLE,
            Self::Walk { .. } => PartKind::Walk.as_str(),
            Self::Handling { .. } => PartKind::Handling.as_str(),
        }
    }

    /// The stock vehicle it copies.
    #[must_use]
    pub fn from(&self) -> &str {
        match self {
            Self::Register(row) => &row.from,
            Self::Walk { from, .. } | Self::Handling { from, .. } => from,
        }
    }

    /// The name of the new vehicle (`as`).
    #[must_use]
    pub fn to(&self) -> &str {
        match self {
            Self::Register(row) => &row.to,
            Self::Walk { to, .. } | Self::Handling { to, .. } => to,
        }
    }

    fn json(&self) -> serde_json::Value {
        match self {
            Self::Register(row) => row.json(),
            Self::Walk { from, to } | Self::Handling { from, to, .. } => {
                let mut row = serde_json::Map::new();
                row.insert(CLONE_OF.to_owned(), self.table().into());
                row.insert("from".to_owned(), from.clone().into());
                row.insert(CLONE_AS.to_owned(), to.clone().into());
                if let Self::Handling { set, .. } = self
                    && !set.is_empty()
                {
                    let set: serde_json::Map<String, serde_json::Value> = (set.iter())
                        .map(|(field, n)| (field.clone(), n.clone().into()))
                        .collect();
                    row.insert("set".to_owned(), set.into());
                }
                serde_json::Value::Object(row)
            }
        }
    }
}

impl CloneRow {
    fn json(&self) -> serde_json::Value {
        let mut row = serde_json::Map::new();
        row.insert(CLONE_OF.to_owned(), CLONE_TABLE.into());
        row.insert("from".to_owned(), self.from.clone().into());
        row.insert(CLONE_AS.to_owned(), self.to.clone().into());
        if !self.set.is_empty() {
            let set: serde_json::Map<String, serde_json::Value> = self
                .set
                .iter()
                .map(|(field, value)| {
                    let value = match value {
                        CloneValue::Name(n) => n.clone().into(),
                        CloneValue::Number(n) => (*n).into(),
                        CloneValue::Rgb(rgb) => serde_json::json!(rgb),
                    };
                    (field.clone(), value)
                })
                .collect();
            row.insert("set".to_owned(), set.into());
        }
        if !self.sheets.is_empty() {
            row.insert("sheets".to_owned(), serde_json::json!(self.sheets));
        }
        serde_json::Value::Object(row)
    }
}

/// The rows a table vise-vfs merges takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Takes {
    /// Car names (the content list).
    Names,
    /// The items of an s21 part kind.
    Items(PartKind),
}

/// A shared table vise-vfs merges: its stock entry's key, and the rows it takes.
#[derive(Debug)]
struct Table {
    key: u64,
    takes: Takes,
}

/// The tables vise-vfs merges and serves (`table_merge.hpp`, `kTables`), but the register.
static TABLES: [Table; 7] = [
    Table {
        key: 0xfbdb_cf41_2c1e_487f,
        takes: Takes::Names,
    },
    Table {
        key: 0x9276_9c31_50ab_96c9,
        takes: Takes::Items(PartKind::Models),
    },
    Table {
        key: WALK,
        takes: Takes::Items(PartKind::Walk),
    },
    Table {
        key: 0x27b4_0c11_f3f0_4259,
        takes: Takes::Items(PartKind::Rig),
    },
    Table {
        key: 0xa95e_3468_b8ac_9fca,
        takes: Takes::Items(PartKind::Rims),
    },
    Table {
        key: 0xffa8_4d3f_6db6_3be3,
        takes: Takes::Items(PartKind::Handling),
    },
    // served only with vise-vfs's opt-in `allow_unsigned_archives = 1` ([`TINTS_OPT_IN`])
    Table {
        key: TINTS,
        takes: Takes::Items(PartKind::Tints),
    },
];

/// The log line when the tints go to vise-vfs: it serves them only when the player opts in.
pub const TINTS_OPT_IN: &str = "shared tables: tints served by VISE only with `allow_unsigned_archives = 1` in vise-vfs.ini (VISE then rebuilds common.rpf and turns the game's signature check off); without it the cars' paint tints are left out";

impl Table {
    /// Its name in the manifest.
    const fn name(&self) -> &'static str {
        match self.takes {
            Takes::Names => VEHICLES,
            Takes::Items(kind) => kind.as_str(),
        }
    }

    /// The file name Autoport stages it by, when it has one (else `0x<key>.<ext>`).
    fn file(&self) -> Option<&'static str> {
        match self.takes {
            Takes::Names => Some(CONTENT_FILE),
            Takes::Items(PartKind::Handling) => newcar::HANDLING.rsplit('/').next(),
            Takes::Items(_) => None,
        }
    }
}

/// A game entry: its file, its nested archive's key (0: none) and its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Located<'a> {
    pub file: &'a str,
    pub archive: u64,
    pub key: u64,
}

/// What goes to vise-vfs's merge, and what stays with Autoport.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tables {
    /// The package's files by their path in it: [`MANIFEST`] and its data files under [`DIR`];
    /// none when no table goes to vise-vfs.
    pub files: BTreeMap<String, Vec<u8>>,
    /// The tables and entries vise-vfs merges, for the log.
    pub merged: Vec<String>,
    /// The tables left to Autoport, and why, for the log.
    pub left: Vec<String>,
    /// The cars' register fragments (`S21REG01`), when vise-vfs may merge the register: nothing
    /// else changes it. [`Tables::hand_register`] hands it over.
    pub register: Option<Vec<Fragment>>,
    /// The keys of the entries vise-vfs merges.
    keys: Vec<u64>,
    /// The keys of the tables Autoport stages whole, as it merges their rows itself.
    whole: Vec<u64>,
    /// The tables left to Autoport and why, before [`tables`] makes them [`Self::left`].
    held: Vec<(String, Why)>,
    /// The diffs vise-vfs merges, each the first car's of its entry, with the entry's type: a
    /// pack's package takes one when its cars give the same ([`Tables::of_pack`]).
    chosen: Vec<Chosen>,
}

/// A diff vise-vfs merges: its entry (file, nested archive, key), the rows, the entry's type.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chosen {
    at: (String, u64, u64),
    rows: RowSet,
    ty: String,
}

impl Tables {
    /// Hands the register to vise-vfs: `fragment`, the cars' fragments made one, as the manifest's
    /// `register` (none: no rows of the cars, the stock register stays). Autoport then stages no
    /// copy of it; the package adds its add-ons' rows to the fragment.
    pub fn hand_register(&mut self, fragment: Option<&Fragment>) {
        self.register = None;
        self.keys.push(REGISTER);
        let Some(fragment) = fragment else {
            return;
        };
        let at = format!("{DIR}/{MANIFEST}");
        let Some(json) = with_register(self.files.get(&at).map(Vec::as_slice)) else {
            return;
        };
        self.files.insert(at, json);
        self.files
            .insert(format!("{DIR}/{REGISTER_DATA}"), fragment.encode());
        self.merged.push(REGISTER_KEY.to_owned());
    }

    /// Carries the `clone` rows of the VISE packages in the packs (`clones`, by package id, in
    /// their order: [`super::vise_package::settle`]) into the manifest, after
    /// [`Self::hand_register`]. One of a table Autoport stages whole is left out, with a line in
    /// [`Self::left`]: vise-vfs's merge of that table would replace Autoport's copy, rows and all.
    /// How many are carried.
    pub fn carry_clones(&mut self, clones: Vec<(String, PackageClone)>) -> usize {
        let mut rows = Vec::new();
        for (id, c) in clones {
            let whole = match &c {
                PackageClone::Register(_) => !self.keys.contains(&REGISTER),
                PackageClone::Walk { .. } => self.whole.contains(&WALK),
                PackageClone::Handling { .. } => {
                    table_key(PartKind::Handling.as_str()).is_some_and(|k| self.whole.contains(&k))
                }
            };
            if whole {
                self.left.push(format!(
                    "{id}: clone of {} as {} left out; Autoport stages the {} table whole, which vise-vfs's merge of it would replace",
                    c.from(),
                    c.to(),
                    c.table()
                ));
            } else {
                rows.push(c.json());
            }
        }
        if rows.is_empty() {
            return 0;
        }
        let at = format!("{DIR}/{MANIFEST}");
        let Some(mut json) = object_or_new(self.files.get(&at).map(Vec::as_slice)) else {
            self.left.push(format!(
                "{at}: the VISE packages' clone rows left out; it is no JSON object"
            ));
            return 0;
        };
        let n = rows.len();
        json.insert(CLONE_KEY.to_owned(), rows.into());
        self.files
            .insert(at, serde_json::Value::Object(json).to_string().into_bytes());
        self.merged.push(CLONE_KEY.to_owned());
        n
    }

    /// Whether vise-vfs merges the entry `key`.
    #[must_use]
    pub fn merges(&self, key: u64) -> bool {
        self.keys.contains(&key)
    }

    /// Whether vise-vfs serves the entry Autoport stages as the file `name` (`vehiclecontent.zmt`,
    /// `0x<key>.zmt`): it takes a file by an entry's name and by its number for one entry.
    #[must_use]
    pub fn serves(&self, name: &str) -> bool {
        let name = last(name);
        self.keys.iter().any(|&key| names_entry(&name, key))
    }
}

/// The last component of `path`, lowercase.
fn last(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase()
}

/// Whether the file name `name` (lowercase) is the entry `key`: by its number, or by the name of
/// the table it is.
fn names_entry(name: &str, key: u64) -> bool {
    name.starts_with(&format!("0x{key:016x}."))
        || (key == REGISTER && name == REGISTER_FILE)
        || TABLES
            .iter()
            .any(|t| t.key == key && t.file() == Some(name))
}

/// Whether the file name `name` (lowercase) tells which entry it is: by its number, or as a
/// table's.
fn named(name: &str) -> bool {
    name.starts_with("0x") || name == REGISTER_FILE || TABLES.iter().any(|t| t.file() == Some(name))
}

/// A new manifest: its schema and description.
fn new_manifest() -> serde_json::Map<String, serde_json::Value> {
    let mut json = serde_json::Map::new();
    json.insert("schema".to_owned(), SCHEMA.into());
    json.insert(
        "description".to_owned(),
        "Autoport: the shared-table rows of the car packs it loads".into(),
    );
    json
}

/// The manifest `manifest` as a JSON object (none: a new one); `None` when it is no JSON object.
fn object_or_new(manifest: Option<&[u8]>) -> Option<serde_json::Map<String, serde_json::Value>> {
    match manifest {
        Some(b) => match serde_json::from_slice(b).ok()? {
            serde_json::Value::Object(object) => Some(object),
            _ => None,
        },
        None => Some(new_manifest()),
    }
}

/// The manifest `manifest` (none: a new one) naming [`REGISTER_DATA`] as the register fragment;
/// none when `manifest` is no JSON object.
#[must_use]
pub fn with_register(manifest: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut json = object_or_new(manifest)?;
    json.insert(REGISTER_KEY.to_owned(), REGISTER_DATA.into());
    Some(serde_json::Value::Object(json).to_string().into_bytes())
}

/// The manifest `manifest` (none: a new one) with `clones`, the add-ons' clone rows, first.
///
/// The `clone` rows it has (the VISE packages' in the packs, [`Tables::carry_clones`]) follow, and
/// a line is given for each of those taken out; none when `manifest` is no JSON object. vise-vfs rejects a manifest that clones one name into one table twice, and of two packages'
/// clones of one name keeps the earlier package's: Autoport's add-ons come first, so a carried
/// clone of the register into the name of one of `clones` goes, as do the last carried rows past
/// vise-vfs's [`MAX_CLONES`].
#[must_use]
pub fn with_clones(manifest: Option<&[u8]>, clones: &[CloneRow]) -> Option<(Vec<u8>, Vec<String>)> {
    let mut json = object_or_new(manifest)?;
    let mut rows: Vec<serde_json::Value> = clones.iter().map(CloneRow::json).collect();
    let mut left = Vec::new();
    let carried = match json.remove(CLONE_KEY) {
        Some(serde_json::Value::Array(carried)) => carried,
        _ => Vec::new(),
    };
    for row in carried {
        let text = |key: &str| {
            (row.get(key).and_then(serde_json::Value::as_str))
                .unwrap_or_default()
                .to_owned()
        };
        let (table, to) = (text(CLONE_OF), text(CLONE_AS));
        if table == CLONE_TABLE && clones.iter().any(|c| c.to == to) {
            left.push(format!(
                "{to}: a VISE package's clone of the register left out; Autoport's add-on of that name comes first, and vise-vfs keeps the first"
            ));
        } else if rows.len() >= MAX_CLONES {
            left.push(format!(
                "{to}: a VISE package's clone of the {table} left out; past vise-vfs's {MAX_CLONES} clones"
            ));
        } else {
            rows.push(row);
        }
    }
    if !rows.is_empty() {
        json.insert(CLONE_KEY.to_owned(), rows.into());
    }
    Some((
        serde_json::Value::Object(json).to_string().into_bytes(),
        left,
    ))
}

/// The manifest `manifest` with no register fragment and no `clone` rows of the register.
///
/// The register is staged whole, which vise-vfs's merge would replace. Also how many clone rows it
/// had; `None` when nothing is left in it for vise-vfs to merge, or it is no JSON object: vise-vfs
/// refuses either.
#[must_use]
pub fn without_register(manifest: &[u8]) -> (Option<Vec<u8>>, usize) {
    let Some(mut json) = object_or_new(Some(manifest)) else {
        return (None, 0);
    };
    json.remove(REGISTER_KEY);
    let mut taken = 0;
    if let Some(serde_json::Value::Array(rows)) = json.get_mut(CLONE_KEY) {
        let had = rows.len();
        rows.retain(|r| r.get(CLONE_OF).and_then(serde_json::Value::as_str) != Some(CLONE_TABLE));
        taken = had - rows.len();
        if rows.is_empty() {
            json.remove(CLONE_KEY);
        }
    }
    let rest = [VEHICLES, "parts", "diffs", CLONE_KEY]
        .iter()
        .any(|k| json.contains_key(*k))
        .then(|| serde_json::Value::Object(json).to_string().into_bytes());
    (rest, taken)
}

/// The entry of the shared table the manifest names `name` (`register`, `vehicles`, `models`, ...).
#[must_use]
pub fn table_key(name: &str) -> Option<u64> {
    if name == REGISTER_KEY {
        Some(REGISTER)
    } else if name == PartKind::Tints.as_str() {
        Some(TINTS)
    } else {
        TABLES.iter().find(|t| t.name() == name).map(|t| t.key)
    }
}

/// Whether `key` is the entry of a shared table.
#[must_use]
pub fn is_table(key: u64) -> bool {
    [REGISTER, TINTS].contains(&key) || TABLES.iter().any(|t| t.key == key)
}

/// Whether a table changed by the path whose file name is `name` (lowercase) may be the entry
/// `key`, staged as `file`: a name that is no table's may be one of the lists named by number.
fn may_be(name: &str, key: u64, file: Option<&str>) -> bool {
    names_entry(name, key) || (file.is_none() && !named(name))
}

/// The table a vicerpf patch or an entry replaced whole by its path changes, by that path.
fn by_path(t: &TableRows) -> Option<&str> {
    match t.rows {
        RowSet::XmlPatch(_) | RowSet::Whole { .. } => t.table.path(),
        _ => None,
    }
}

/// What the cars put in the shared tables, gathered in priority order.
#[derive(Default)]
struct Given {
    names: Vec<String>,
    items: BTreeMap<PartKind, Vec<Vec<u8>>>,
    /// The cars' register fragments.
    frags: Vec<Fragment>,
    /// Entries replaced whole or by a diff: the first car's rows of each.
    entries: BTreeMap<(String, u64, u64), RowSet>,
    /// The file names of the tables changed by their path (lowercase).
    paths: Vec<String>,
    /// Whether a car appends rows to the content list's other lists, of which vise-vfs takes none.
    appended: bool,
}

impl Given {
    fn add(&mut self, car: &Car) {
        let own = super::s21::parts(car);
        self.frags.extend(own.register);
        for (kind, rows) in own.parts {
            let Some(b) = rows.s21_part() else {
                continue;
            };
            let items = self.items.entry(kind).or_default();
            if !items.contains(&b) {
                items.push(b);
            }
        }
        for t in &car.shared {
            match (&t.table, &t.rows) {
                (TableId::Content, RowSet::Names(n)) => {
                    for name in n {
                        if !self.names.contains(name) {
                            self.names.push(name.clone());
                        }
                    }
                }
                (TableId::Content, RowSet::PsinAppend(_)) => self.appended = true,
                (
                    TableId::Entry { file, archive, key },
                    rows @ (RowSet::Whole { .. } | RowSet::Diff { .. }),
                ) => {
                    self.entries
                        .entry((file.clone(), *archive, *key))
                        .or_insert_with(|| rows.clone());
                }
                _ => self.paths.extend(by_path(t).map(last)),
            }
        }
    }

    /// Why vise-vfs may not merge table `t`, when something else changes it.
    fn changed_otherwise(&self, t: &Table) -> Option<Why> {
        if t.takes == Takes::Names && self.appended {
            Some(APPENDED)
        } else if self.entries.keys().any(|(_, _, key)| *key == t.key) {
            Some(GRAFTED)
        } else if self.paths.iter().any(|p| may_be(p, t.key, t.file())) {
            Some(PATCHED)
        } else {
            None
        }
    }
}

/// Why a table is left to Autoport.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Why(&'static str);

const PATCHED: Why = Why("a vicerpf patch or an entry replaced by its path may change it");
const GRAFTED: Why = Why("an s21 graft replaces its entry");
const APPENDED: Why =
    Why("a car appends rows to its other lists, and vise-vfs takes car names only");
const TOO_MANY: Why = Why("past vise-vfs's 256 items");
const TOO_BIG: Why = Why("a file past vise-vfs's 64 MiB");

/// The manifest's lists.
#[derive(Default)]
struct Manifest {
    vehicles: Vec<String>,
    parts: Vec<serde_json::Value>,
    diffs: Vec<serde_json::Value>,
}

/// The log line of a table left to Autoport.
fn left(what: &str, why: Why) -> String {
    format!("shared tables: {what} not merged by vise-vfs; {}", why.0)
}

/// One line per reason for the tables left to Autoport (`held`), in the order of their first.
fn grouped(held: Vec<(String, Why)>) -> Vec<String> {
    let mut by_why: Vec<(Why, Vec<String>)> = Vec::new();
    for (what, why) in held {
        match by_why.iter_mut().find(|(w, _)| *w == why) {
            Some((_, whats)) => whats.push(what),
            None => by_why.push((why, vec![what])),
        }
    }
    by_why
        .into_iter()
        .map(|(why, whats)| left(&short_list(&whats), why))
        .collect()
}

/// Whether vise-vfs takes `name` as a car name: 1 to 15 printable ASCII characters, no space.
#[doc(hidden)]
#[must_use]
pub fn car_name(name: &str) -> bool {
    (1..=MAX_NAME).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_graphic())
}

/// Whether vise-vfs takes `file` as a game archive: a relative `.rpf` path of at most 250 bytes,
/// no drive, empty, `.` or `..` part.
#[doc(hidden)]
#[must_use]
pub fn archive_path(file: &str) -> bool {
    file.len() <= MAX_PATH
        && !file.contains(':')
        && file.to_ascii_lowercase().ends_with(".rpf")
        && !file.split(['/', '\\']).any(dot_or_empty)
}

/// Whether vise-vfs takes `ext` as an entry type: 1 to 8 lowercase letters or digits.
#[doc(hidden)]
#[must_use]
pub fn entry_type(ext: &str) -> bool {
    (1..=MAX_EXT).contains(&ext.len()) && ext.chars().all(lower_alnum)
}

/// The tables of `cars` (priority order) that vise-vfs merges, as the package's files, and those
/// left to Autoport. `ext` gives the type of a game entry (`zmt`), when the game has it once.
#[must_use]
pub fn tables(cars: &[Car], ext: &mut dyn FnMut(Located<'_>) -> Option<String>) -> Tables {
    let mut given = Given::default();
    for car in cars {
        given.add(car);
    }
    let mut out = Tables::default();
    let mut manifest = Manifest::default();
    let register = if given.entries.keys().any(|(_, _, key)| *key == REGISTER) {
        Some(GRAFTED)
    } else if given.paths.iter().any(|p| names_entry(p, REGISTER)) {
        Some(PATCHED)
    } else {
        None
    };
    match register {
        Some(why) => out.held.push((REGISTER_KEY.to_owned(), why)),
        None => out.register = Some(given.frags.clone()),
    }
    for t in &TABLES {
        list(&given, t, &mut manifest, &mut out);
    }
    for (at, rows) in &given.entries {
        diff(&given, at, rows, ext, &mut manifest, &mut out);
    }
    out.left = grouped(std::mem::take(&mut out.held));
    manifest_into(manifest, &mut out);
    out
}

/// `manifest` as [`MANIFEST`] into `out`'s files, when it has rows.
fn manifest_into(manifest: Manifest, out: &mut Tables) {
    let vehicles: Vec<serde_json::Value> = manifest.vehicles.into_iter().map(Into::into).collect();
    let lists: Vec<(&str, Vec<serde_json::Value>)> = [
        (VEHICLES, vehicles),
        ("parts", manifest.parts),
        ("diffs", manifest.diffs),
    ]
    .into_iter()
    .filter(|(_, l)| !l.is_empty())
    .collect();
    if lists.is_empty() {
        return;
    }
    let mut json = new_manifest();
    for (key, values) in lists {
        json.insert(key.to_owned(), values.into());
    }
    out.files.insert(
        format!("{DIR}/{MANIFEST}"),
        serde_json::Value::Object(json).to_string().into_bytes(),
    );
}

/// Table `table` into `manifest` with the cars' rows, or left to Autoport with why.
fn list(given: &Given, table: &Table, manifest: &mut Manifest, out: &mut Tables) {
    let items: &[Vec<u8>] = match table.takes {
        Takes::Names => &[],
        Takes::Items(kind) => given.items.get(&kind).map_or(&[][..], Vec::as_slice),
    };
    let count = match table.takes {
        Takes::Names => given.names.len(),
        Takes::Items(_) => items.len(),
    };
    if count == 0 {
        return;
    }
    let why = given
        .changed_otherwise(table)
        .or_else(|| match table.takes {
            Takes::Names if !given.names.iter().all(|name| car_name(name)) => Some(Why(
                "vise-vfs takes car names of 1 to 15 characters with no space",
            )),
            Takes::Names if count > MAX_ITEMS => Some(TOO_MANY),
            Takes::Items(_) if manifest.parts.len() + count > MAX_ITEMS => Some(TOO_MANY),
            Takes::Items(_) if items.iter().any(|item| item.len() > MAX_DATA) => Some(TOO_BIG),
            Takes::Names | Takes::Items(_) => None,
        });
    if let Some(why) = why {
        out.held.push((table.name().to_owned(), why));
        out.whole.push(table.key);
        return;
    }
    put_rows(given, table, manifest, out);
    out.keys.push(table.key);
    out.merged.push(table.name().to_owned());
}

/// The cars' rows of table `table` (`given`) into `manifest`, their data files into `out`.
fn put_rows(given: &Given, table: &Table, manifest: &mut Manifest, out: &mut Tables) {
    let items = match table.takes {
        Takes::Names => {
            manifest.vehicles.clone_from(&given.names);
            return;
        }
        Takes::Items(kind) => given.items.get(&kind).map_or(&[][..], Vec::as_slice),
    };
    for (i, item) in items.iter().enumerate() {
        let data = format!("parts/{}-{i}.bin", table.name());
        manifest
            .parts
            .push(serde_json::json!({ "table": table.name(), "data": data }));
        out.files.insert(format!("{DIR}/{data}"), item.clone());
    }
}

/// The entry `at` (file, nested archive, key) changed by `rows` into `manifest` as a diff,
/// or left to Autoport with why.
fn diff(
    given: &Given,
    at: &(String, u64, u64),
    rows: &RowSet,
    ext: &mut dyn FnMut(Located<'_>) -> Option<String>,
    manifest: &mut Manifest,
    out: &mut Tables,
) {
    let (file, archive, key) = (at.0.as_str(), at.1, at.2);
    let what = format!("{file}/0x{key:016x}");
    let RowSet::Diff { diff, virt: 0 } = rows else {
        let why = if matches!(rows, RowSet::Diff { .. }) {
            Why("its diff changes the entry's virtual size")
        } else {
            Why("replaced whole, and vise-vfs takes diffs only")
        };
        out.held.push((what, why));
        return;
    };
    let bytes = diff.encode();
    let why = if is_table(key) {
        Some(Why("a shared table's entry"))
    } else if given.paths.iter().any(|path| may_be(path, key, None)) {
        Some(PATCHED)
    } else if !archive_path(file) {
        Some(Why("a game file path vise-vfs does not take"))
    } else if manifest.diffs.len() >= MAX_ITEMS {
        Some(TOO_MANY)
    } else if bytes.len() > MAX_DATA {
        Some(TOO_BIG)
    } else {
        None
    };
    if let Some(why) = why {
        out.held.push((what, why));
        return;
    }
    let Some(ty) = ext(Located { file, archive, key }).filter(|ty| entry_type(ty)) else {
        out.held.push((what, Why("its type is not known")));
        return;
    };
    let chosen = Chosen {
        at: at.clone(),
        rows: rows.clone(),
        ty,
    };
    put_diff(&chosen, bytes, manifest, out);
    out.chosen.push(chosen);
    out.keys.push(key);
    out.merged.push(what);
}

/// The diff `c` (`bytes`, encoded) into `manifest`, its data file into `out`.
fn put_diff(c: &Chosen, bytes: Vec<u8>, manifest: &mut Manifest, out: &mut Tables) {
    let (file, archive, key) = (c.at.0.as_str(), c.at.1, c.at.2);
    let ty = c.ty.as_str();
    let data = format!("diffs/{}-{key:016x}.s21diff", manifest.diffs.len());
    let mut entry = serde_json::json!({
        "entry": format!("0x{key:016x}"),
        "ext": ty,
        "file": file,
        "data": data,
    });
    if archive != 0
        && let Some(object) = entry.as_object_mut()
    {
        object.insert(
            "archive".to_owned(),
            serde_json::json!(format!("0x{archive:016x}")),
        );
    }
    manifest.diffs.push(entry);
    out.files.insert(format!("{DIR}/{data}"), bytes);
}

/// The rows of `car` that vise-vfs's merge has no place for: vicerpf patches, entries replaced
/// whole, V metadata, labels, fields set over a donor's rows and rows cloned from it.
#[must_use]
pub fn unplaced(car: &Car) -> Vec<String> {
    let mut out = Vec::new();
    for t in &car.shared {
        let what = match t.rows {
            RowSet::XmlPatch(_) => "a vicerpf patch",
            RowSet::Whole { .. } => "a whole entry",
            RowSet::Xml(_) => "V metadata",
            RowSet::Labels(_) => "labels",
            _ => continue,
        };
        out.push(format!("{}: {what}", car.id));
    }
    for (what, n) in [
        ("handling", car.handling.fields.len()),
        ("catalogue", car.catalogue.fields.len()),
    ] {
        if n > 0 {
            out.push(format!("{}: {n} {what} fields set", car.id));
        }
    }
    if matches!(car.catalogue.base, Base::CloneDonor) {
        out.push(format!("{}: catalogue rows cloned from a donor", car.id));
    }
    out
}

/// Hex digits of a record type or a field's name hash in a handling path.
const HASH_DIGITS: usize = 8;

/// `fields` as what a handling clone sets, each by `0x<record type>/0x<name>.0x<name>`.
///
/// One finite number each. `None` when a field is not one a clone sets: a path with a list index
/// or a name that is no 8-digit hash, more or other than one number, or more fields than a clone
/// takes.
#[must_use]
pub fn handling_set(fields: &[HandlingField]) -> Option<Vec<(String, serde_json::Number)>> {
    if fields.len() > CLONE_SETS {
        return None;
    }
    let mut out: Vec<(String, serde_json::Number)> = Vec::with_capacity(fields.len());
    for f in fields {
        let [value] = f.values.as_slice() else {
            return None;
        };
        let mut path = Vec::new();
        for step in f.path.split('.') {
            let hash = step.len() == HASH_DIGITS && step.bytes().all(|b| b.is_ascii_hexdigit());
            if !hash {
                return None;
            }
            path.push(format!("0x{}", step.to_ascii_lowercase()));
        }
        let name = format!("0x{:08x}/{}", f.record, path.join("."));
        if name.len() > CLONE_SET_NAME || out.iter().any(|(n, _)| *n == name) {
            return None;
        }
        out.push((name, serde_json::Number::from_f64(f64::from(*value))?));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::parts::Merge;
    use crate::ir::s21::{Append, Change, Diff, Part, WalkEntry};
    use crate::ir::{Format, Kind, Origin};

    /// An `S21DIFF1` putting `n` at the start of a stock entry of one byte.
    pub(super) fn one_byte(n: u8) -> Diff {
        Diff {
            size: 1,
            fnv: 0,
            reserved: 0,
            changes: vec![Change {
                at: 0,
                bytes: vec![n],
            }],
        }
    }

    /// Where the tests' cars are read from: an s21 component.
    fn from() -> Origin {
        Origin {
            format: Some(Format::S21),
            path: "p".into(),
            label: "P".into(),
            pack: String::new(),
        }
    }

    /// A new car `name` of an s21 component, with no rows yet.
    pub(super) fn car(name: &str) -> Car {
        Car::new(name, Kind::AddOn { donor: None }, from())
    }

    /// Items of `kind` with `bytes` in them: an append of a part, or the bytes merged.
    pub(super) fn part(kind: PartKind, bytes: Vec<u8>) -> TableRows {
        kind.rows(match kind.how() {
            Merge::Psin => RowSet::PsinAppend(Append {
                parts: vec![Part { block: 0, bytes }],
                ..Append::default()
            }),
            Merge::Walk => RowSet::Walk(WalkEntry {
                key: u64::from(bytes[0]),
                value: u64::from(bytes[1]),
            }),
            Merge::Tints => RowSet::Tints(String::from_utf8(bytes).unwrap()),
            Merge::Rig => RowSet::RigItems(bytes),
        })
    }

    pub(super) fn rows(table: TableId, rows: RowSet) -> TableRows {
        TableRows { table, rows }
    }

    fn manifest(t: &Tables) -> serde_json::Value {
        serde_json::from_slice(&t.files[&format!("{DIR}/{MANIFEST}")]).unwrap()
    }

    fn no_type(_: Located<'_>) -> Option<String> {
        None
    }

    /// A car that appends rows to the car list's other lists (an OASIS independent car's startup
    /// records) keeps the list with Autoport: vise-vfs takes car names only. Its handling rows go.
    #[test]
    fn a_car_list_with_appended_rows_stays_with_autoport() {
        let mut a = car("one");
        a.shared = vec![rows(TableId::Content, RowSet::Names(vec!["one".into()]))];
        let mut b = car("wrx");
        b.shared = vec![
            rows(TableId::Content, RowSet::PsinAppend(Append::default())),
            part(PartKind::Handling, vec![1]),
        ];
        let t = tables(&[a, b], &mut no_type);
        assert!(!t.serves(CONTENT_FILE));
        assert!(t.merged.contains(&"handling".to_owned()), "{:?}", t.merged);
        assert!(
            t.left
                .iter()
                .any(|l| l.contains(VEHICLES) && l.contains(APPENDED.0)),
            "{:?}",
            t.left
        );
        assert!(manifest(&t).get(VEHICLES).is_none());
    }

    #[test]
    fn names_parts_and_diffs_go_to_vise_vfs() {
        let mut a = car("one");
        a.shared = vec![
            rows(TableId::Content, RowSet::Names(vec!["one".into()])),
            part(PartKind::Models, vec![1]),
            part(PartKind::Walk, vec![2; 16]),
            rows(
                TableId::Entry {
                    file: "levels.rpf".into(),
                    archive: 0xab,
                    key: 0xcd,
                },
                RowSet::Diff {
                    diff: one_byte(3),
                    virt: 0,
                },
            ),
        ];
        let mut b = car("two");
        b.shared = vec![
            rows(TableId::Content, RowSet::Names(vec!["two".into()])),
            // the same part from two cars goes in once
            part(PartKind::Models, vec![1]),
            part(PartKind::Models, vec![4]),
        ];
        let mut asked = Vec::new();
        let t = tables(&[a, b], &mut |at: Located<'_>| {
            asked.push((at.file.to_owned(), at.archive, at.key));
            Some("zmt".into())
        });
        assert_eq!(asked, [("levels.rpf".to_owned(), 0xab, 0xcd)]);
        assert!(t.left.is_empty(), "{:?}", t.left);
        assert_eq!(
            t.merged,
            [
                "vehicles",
                "models",
                "walk",
                "levels.rpf/0x00000000000000cd"
            ]
        );
        let m = manifest(&t);
        assert_eq!(m["schema"], "vise.table_merge.v1");
        assert_eq!(m["vehicles"], serde_json::json!(["one", "two"]));
        assert_eq!(
            m["parts"],
            serde_json::json!([
                { "table": "models", "data": "parts/models-0.bin" },
                { "table": "models", "data": "parts/models-1.bin" },
                { "table": "walk", "data": "parts/walk-0.bin" },
            ])
        );
        assert_eq!(
            m["diffs"],
            serde_json::json!([{
                "entry": "0x00000000000000cd",
                "ext": "zmt",
                "file": "levels.rpf",
                "archive": "0x00000000000000ab",
                "data": "diffs/0-00000000000000cd.s21diff",
            }])
        );
        assert!(m.get("register").is_none());
        let four = part(PartKind::Models, vec![4]);
        let RowSet::PsinAppend(four) = four.rows else {
            panic!("models are not appended")
        };
        assert_eq!(t.files["tables/parts/models-1.bin"], four.encode());
        assert_eq!(
            t.files["tables/diffs/0-00000000000000cd.s21diff"],
            one_byte(3).encode()
        );
        assert!(t.serves("vehiclecontent.zmt"));
        assert!(t.serves("0x92769C3150AB96C9.zmt"));
        assert!(t.serves("0x00000000000000cd.zmt"));
        assert!(!t.serves("vehiclehandling.zmt"));
        assert!(!t.serves("lights_and_vehicleinfo.zmt"));
    }

    #[test]
    fn tables_changed_otherwise_stay_with_autoport() {
        let mut a = car("one");
        a.catalogue.base = Base::Given(RowSet::Register(Fragment::default()));
        a.shared = vec![
            part(PartKind::Handling, vec![1]),
            rows(TableId::Handling, RowSet::XmlPatch("{}".into())),
            rows(
                TableId::Content,
                RowSet::Names(vec!["a name too long".into()]),
            ),
            rows(
                TableId::Entry {
                    file: "a.rpf".into(),
                    archive: 0,
                    key: 1,
                },
                RowSet::Whole {
                    bytes: vec![1].into(),
                    virt: 0,
                },
            ),
            rows(
                TableId::Entry {
                    file: "b.rpf".into(),
                    archive: 0,
                    key: 2,
                },
                RowSet::Diff {
                    diff: one_byte(1),
                    virt: 0,
                },
            ),
        ];
        let t = tables(&[a], &mut no_type);
        assert!(t.files.is_empty() && t.merged.is_empty());
        assert!(!t.serves("vehiclehandling.zmt"));
        let why: Vec<&str> = t
            .left
            .iter()
            .map(|l| l.split(" not merged").next().unwrap())
            .collect();
        assert_eq!(
            why,
            [
                "shared tables: vehicles",
                "shared tables: handling",
                "shared tables: a.rpf/0x0000000000000001",
                "shared tables: b.rpf/0x0000000000000002",
            ]
        );
        assert!(t.left[1].ends_with(PATCHED.0), "{}", t.left[1]);
        assert!(t.left[3].ends_with("its type is not known"));
        // nothing else changes the register: its fragments may go to vise-vfs
        assert_eq!(t.register, Some(vec![Fragment::default()]));
    }

    #[test]
    fn tint_items_go_to_vise_vfs_unless_a_graft_replaces_the_list() {
        let tints = 0x2479_39e0_c7e0_3c72;
        let mut a = car("one");
        a.shared = vec![part(PartKind::Tints, b"<Item />".to_vec())];
        let t = tables(std::slice::from_ref(&a), &mut no_type);
        assert!(t.left.is_empty(), "{:?}", t.left);
        assert_eq!(t.merged, ["tints"]);
        assert_eq!(
            manifest(&t)["parts"],
            serde_json::json!([{ "table": "tints", "data": "parts/tints-0.bin" }])
        );
        assert_eq!(t.files["tables/parts/tints-0.bin"], b"<Item />");
        assert!(t.serves("0x247939e0c7e03c72.zmt"));
        // a car's graft of the list itself: the tints stay with Autoport
        a.shared.push(rows(
            TableId::Entry {
                file: "common.rpf".into(),
                archive: 0,
                key: tints,
            },
            RowSet::Whole {
                bytes: vec![1].into(),
                virt: 0,
            },
        ));
        let t = tables(&[a], &mut no_type);
        assert_eq!(t.merged, Vec::<String>::new());
        assert_eq!(
            t.left,
            [
                left("tints", GRAFTED),
                left(
                    "common.rpf/0x247939e0c7e03c72",
                    Why("replaced whole, and vise-vfs takes diffs only")
                ),
            ]
        );
    }

    #[test]
    fn a_patch_by_a_name_of_no_table_keeps_the_lists_named_by_number() {
        let mut a = car("one");
        a.shared = vec![
            rows(TableId::Content, RowSet::Names(vec!["one".into()])),
            part(PartKind::Rims, vec![1]),
            part(PartKind::Handling, vec![2]),
            rows(
                TableId::Path("levels.rpf/levels/americas/vehicles/sheet.zmt".into()),
                RowSet::XmlPatch("{}".into()),
            ),
        ];
        let t = tables(&[a], &mut no_type);
        assert_eq!(t.merged, ["vehicles", "handling"]);
        assert_eq!(t.left, [left("rims", PATCHED)]);
        assert!(t.serves("vehiclehandling.zmt") && !t.serves("0xa95e3468b8ac9fca.zmt"));
    }

    #[test]
    fn tables_left_for_one_reason_are_one_line() {
        let held = ["vehicles", "models", "tints"]
            .into_iter()
            .zip([PATCHED, PATCHED, TOO_BIG])
            .map(|(what, why)| (what.to_owned(), why))
            .collect();
        assert_eq!(
            grouped(held),
            [left("vehicles, models", PATCHED), left("tints", TOO_BIG)]
        );
    }

    #[test]
    fn nothing_to_merge_writes_no_manifest() {
        let free = Tables {
            register: Some(Vec::new()),
            ..Tables::default()
        };
        assert_eq!(tables(&[], &mut no_type), free);
        assert_eq!(tables(&[car("one")], &mut no_type), free);
    }

    #[test]
    fn the_register_goes_to_vise_vfs_unless_patched() {
        let mut a = car("one");
        a.shared = vec![rows(TableId::Content, RowSet::Names(vec!["one".into()]))];
        let mut t = tables(std::slice::from_ref(&a), &mut no_type);
        t.hand_register(Some(&Fragment::default()));
        let m = manifest(&t);
        assert_eq!(m["register"], "register.s21reg");
        assert_eq!(m["vehicles"], serde_json::json!(["one"]));
        assert_eq!(
            t.files["tables/register.s21reg"],
            Fragment::default().encode()
        );
        assert!(t.register.is_none() && t.serves("lights_and_vehicleinfo.zmt"));
        // no manifest yet: one is made
        let mut t = tables(&[], &mut no_type);
        t.hand_register(Some(&Fragment::default()));
        assert_eq!(manifest(&t)["schema"], "vise.table_merge.v1");
        // no fragment: the stock register stays, Autoport's copy is not staged
        let mut t = tables(&[], &mut no_type);
        t.hand_register(None);
        assert!(t.files.is_empty() && t.serves("lights_and_vehicleinfo.zmt"));
        // a vicerpf patch of the register keeps it with Autoport
        a.shared.push(rows(
            TableId::Path(
                "packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/lights_and_vehicleinfo.zmt"
                    .into(),
            ),
            RowSet::XmlPatch("{}".into()),
        ));
        let t = tables(&[a], &mut no_type);
        assert!(t.register.is_none());
        assert_eq!(t.left, [left("register", PATCHED)]);
        assert_eq!(t.merged, ["vehicles"]);
    }

    #[test]
    fn rows_with_no_place_in_the_merge() {
        let donor = Some("donor1".into());
        let mut car = Car::new("car", Kind::AddOn { donor }, from());
        car.shared
            .push(rows(TableId::Handling, RowSet::XmlPatch("{}".into())));
        car.shared.push(part(PartKind::Rig, vec![1]));
        assert_eq!(
            unplaced(&car),
            [
                "car: a vicerpf patch",
                "car: catalogue rows cloned from a donor"
            ]
        );
    }

    /// A pack's register built whole: the manifest loses its `register`, and goes when nothing
    /// else is in it.
    #[test]
    fn the_register_taken_out_of_the_manifest() {
        let both =
            br#"{"schema":"vise.table_merge.v1","register":"register.s21reg","vehicles":["a"]}"#;
        let json: serde_json::Value =
            serde_json::from_slice(&without_register(both).0.unwrap()).unwrap();
        assert_eq!(json.get(REGISTER_KEY), None);
        assert_eq!(json["vehicles"], serde_json::json!(["a"]));
        let alone = br#"{"schema":"vise.table_merge.v1","register":"register.s21reg"}"#;
        assert_eq!(without_register(alone), (None, 0));
        assert_eq!(without_register(b"[]"), (None, 0));
        // a clone of the register goes with it, a clone of the walk list stays
        let cloned = br#"{"schema":"vise.table_merge.v1","register":"register.s21reg","clone":[
            {"table":"register","from":"akane","as":"a"},{"table":"walk","from":"akane","as":"a"}]}"#;
        let (rest, taken) = without_register(cloned);
        let json: serde_json::Value = serde_json::from_slice(&rest.unwrap()).unwrap();
        assert_eq!(taken, 1);
        assert_eq!(
            json["clone"],
            serde_json::json!([{"table":"walk","from":"akane","as":"a"}])
        );
        let register_only = br#"{"schema":"vise.table_merge.v1","clone":[
            {"table":"register","from":"akane","as":"a"}]}"#;
        assert_eq!(without_register(register_only), (None, 1));
    }

    /// Clone rows as VISE's README writes them; none leave the manifest without `clone`.
    #[test]
    fn clone_rows_in_the_manifest() {
        let row = CloneRow {
            from: "akane".into(),
            to: "mycar".into(),
            set: vec![
                ("vehicleClass".into(), CloneValue::Name("VC_SPORT".into())),
                ("paint".into(), CloneValue::Rgb([200, 30, 30])),
                ("year".into(), CloneValue::Number(-1)),
                (
                    "audioNameHash".into(),
                    CloneValue::Name("0x0000abcd".into()),
                ),
            ],
            sheets: vec!["vehicleinfostr", "handlinginfo"],
        };
        let (bytes, left) = with_clones(None, std::slice::from_ref(&row)).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(left, Vec::<String>::new());
        assert_eq!(json["schema"], SCHEMA);
        assert_eq!(
            json["clone"],
            serde_json::json!([{
                "table": "register", "from": "akane", "as": "mycar",
                "set": {
                    "vehicleClass": "VC_SPORT", "paint": [200, 30, 30], "year": -1,
                    "audioNameHash": "0x0000abcd"
                },
                "sheets": ["vehicleinfostr", "handlinginfo"]
            }])
        );
        let staged = br#"{"schema":"vise.table_merge.v1","vehicles":["a"],"clone":[]}"#;
        let json: serde_json::Value =
            serde_json::from_slice(&with_clones(Some(staged), &[]).unwrap().0).unwrap();
        assert_eq!(json.get(CLONE_KEY), None);
        assert_eq!(json["vehicles"], serde_json::json!(["a"]));
        assert_eq!(with_clones(Some(b"[]"), &[]), None);
        // a VISE package's clones carried: Autoport's add-on keeps its name
        let carried = br#"{"schema":"vise.table_merge.v1","clone":[
            {"table":"register","from":"akane","as":"mycar"},
            {"table":"walk","from":"akane","as":"mycar"},
            {"table":"register","from":"akane","as":"other"}]}"#;
        let (bytes, left) = with_clones(Some(carried), &[row]).unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let names: Vec<(&str, &str)> = (json["clone"].as_array().unwrap().iter())
            .map(|r| (r["table"].as_str().unwrap(), r["as"].as_str().unwrap()))
            .collect();
        assert_eq!(
            names,
            [
                ("register", "mycar"),
                ("walk", "mycar"),
                ("register", "other")
            ]
        );
        assert_eq!(json["clone"][0]["set"]["year"], -1);
        assert_eq!(left.len(), 1);
        assert!(left[0].starts_with("mycar: a VISE package's clone of the register left out"));
        assert!(clone_name("my_car2") && clone_name("a23456789012345"));
        assert!(!clone_name("") && !clone_name("a234567890123456") && !clone_name("MyCar"));
    }

    /// The clones of the VISE packages in the packs: into the manifest, but for a table Autoport
    /// stages whole.
    #[test]
    fn package_clones_carried_unless_their_table_is_staged_whole() {
        let walk = |to: &str| PackageClone::Walk {
            from: "akane".into(),
            to: to.into(),
        };
        let register = PackageClone::Register(CloneRow {
            from: "akane".into(),
            to: "vp".into(),
            set: Vec::new(),
            sheets: Vec::new(),
        });
        let mut t = tables(&[], &mut no_type);
        t.hand_register(None);
        t.carry_clones(vec![
            ("vp".into(), register.clone()),
            ("vp".into(), walk("vp")),
        ]);
        assert!(t.left.is_empty(), "{:?}", t.left);
        assert_eq!(t.merged, ["clone"]);
        assert_eq!(
            manifest(&t)["clone"],
            serde_json::json!([
                {"table": "register", "from": "akane", "as": "vp"},
                {"table": "walk", "from": "akane", "as": "vp"},
            ])
        );
        // the walk list and the register staged whole: nothing carried
        let mut a = car("one");
        a.shared = vec![
            part(PartKind::Walk, vec![2; 16]),
            rows(
                TableId::Path("navmeshes.rpf/0x9cb6b7b081fcd2d2.zmt".into()),
                RowSet::XmlPatch("{}".into()),
            ),
        ];
        let mut t = tables(&[a], &mut no_type);
        t.carry_clones(vec![("vp".into(), register), ("vp".into(), walk("vp"))]);
        assert!(!t.files.contains_key(&format!("{DIR}/{MANIFEST}")));
        assert_eq!(t.left.len(), 3, "{:?}", t.left);
        assert!(t.left[1].starts_with(
            "vp: clone of akane as vp left out; Autoport stages the register table whole"
        ));
        assert!(t.left[2].contains("the walk table whole"));
        assert_eq!(table_key("walk"), Some(WALK));
        assert_eq!(table_key("tints"), Some(TINTS));
        assert_eq!(table_key("register"), Some(REGISTER));
        assert_eq!(table_key("sheet"), None);
        assert!(is_table(WALK) && !is_table(1));
    }

    fn field(record: u32, path: &str, values: Vec<f32>) -> HandlingField {
        HandlingField {
            record,
            path: path.into(),
            values,
        }
    }

    #[test]
    fn plain_fields_are_set_by_record_and_path() {
        let set = handling_set(&[field(0xB4E0_F8B0, "23762435", vec![1450.0])]).unwrap();
        let n = serde_json::Number::from_f64(1450.0).unwrap();
        assert_eq!(set, [("0xb4e0f8b0/0x23762435".to_owned(), n.clone())]);
        // a list index, several numbers: no clone takes them
        assert_eq!(
            handling_set(&[field(0xC746_F5ED, "a7494918[0].72d22009", vec![0.1])]),
            None
        );
        assert_eq!(handling_set(&[field(1, "23762435", vec![1.0, 2.0])]), None);
        // carried after the register's, with its set
        let mut t = tables(&[], &mut no_type);
        t.hand_register(None);
        let handling = PackageClone::Handling {
            from: "a".into(),
            to: "b".into(),
            set: vec![("0xb4e0f8b0/0x23762435".into(), n)],
        };
        assert_eq!(t.carry_clones(vec![("p".into(), handling)]), 1);
        assert_eq!(
            manifest(&t)["clone"],
            serde_json::json!([{ "table": "handling", "from": "a", "as": "b",
                                 "set": { "0xb4e0f8b0/0x23762435": 1450.0 } }])
        );
    }
}
