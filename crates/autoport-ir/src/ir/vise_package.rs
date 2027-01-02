//! A VISE package a pack ships (`packages/<id>/`, as Hazey Car Loader 2.0 copies it): its rows.
//!
//! Its rows of the shared tables (`tables/tables.json`, `vise.table_merge.v1`) and the stock
//! entries it has served under new keys (`entries/entries.json`, `vise.stock_entries.v1`), decoded
//! (`read/formats/vise_rows.rs`). FORMATS.md -> "VISE packages in a pack".
//!
//! VISE merges every package's rows (`plugins/vise-vfs/README.md`, "Shared tables",
//! "Clones", "Stock entries under new keys"). Autoport writes them into the `tables/` and
//! `entries/` of the package of the pack that ships them, as vise-vfs merges packages: the register
//! fragment, the content list's names and the parts go on a car of no name ([`Package::car`]),
//! merged with the other cars' rows (`ir/vise.rs`, `write/shared.rs`), after them. What two packages
//! give for one place is
//! settled here ([`settle`]), in VISE's package order `(load_order, id)` then the manifest's:
//! - diffs of one entry are applied in that order, the later winning where both change a byte;
//!   one that names another place for the entry than the first is left out, as vise-vfs skips it
//! - of two clones of one name into one table, the earlier package's is kept
//! - of two stock entries under one key, the earlier package's is kept

use std::collections::BTreeMap;

use super::s21::Diff;
use super::vise::{MAX_ITEMS, PackageClone};
use super::{Car, RowSet, TableId, TableRows};

/// The package folder vise-vfs reads stock entries from, its manifest and its schema.
pub const ENTRIES_DIR: &str = "entries";
pub const ENTRIES_MANIFEST: &str = "entries.json";
pub const ENTRIES_SCHEMA: &str = "vise.stock_entries.v1";

/// A diff of a stock entry that is no shared table: `S21DIFF1` changes of the entry `key` of
/// `file`'s nested archive `archive` (0: the file's own), of the type `ext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockDiff {
    pub file: String,
    pub archive: u64,
    pub key: u64,
    pub ext: String,
    pub diff: Diff,
    /// Its place in the manifest's `diffs`, for the log.
    pub index: usize,
}

impl StockDiff {
    /// Whether `other` names the same place for the entry: the same archive (names compared
    /// without case, as on Windows) and nested archive.
    fn same_place(&self, other: &Self) -> bool {
        self.file.eq_ignore_ascii_case(&other.file) && self.archive == other.archive
    }
}

/// A stock entry served under a new key or name.
///
/// The entry `from` of `file`'s nested archive `archive` (0: the file's own), of the type `ext`,
/// with the changes of `diff` when it has one (VISE 1.3.0), as the new asset `key`, or `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockEntry {
    /// The new key; with a `name`, the name's hash, which vise-vfs counts as its key.
    pub key: u64,
    /// The new name (`addon/<name>.<ext>`), in place of the key (VISE 1.3.0).
    pub name: Option<String>,
    pub ext: String,
    pub from: u64,
    pub file: String,
    pub archive: u64,
    pub diff: Option<Diff>,
}

/// The folder of the entries' diffs under [`ENTRIES_DIR`].
const DIFFS: &str = "diffs";

/// What a VISE package in a pack gives Autoport's package.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    /// Its `id` (else its folder's name), which orders it after [`Self::load_order`].
    pub id: String,
    /// Its manifest's `load_order` (0 when it gives none).
    pub load_order: i64,
    /// A car of no name with its register fragment, names and parts.
    pub car: Car,
    pub diffs: Vec<StockDiff>,
    pub clones: Vec<PackageClone>,
    pub entries: Vec<StockEntry>,
}

/// The VISE packages of the packs merged into one, for Autoport's package.
#[derive(Debug, Default, PartialEq)]
pub struct Settled {
    /// Each package's car, its diffs among its rows, in package order.
    pub cars: Vec<Car>,
    /// The clones, by package id.
    pub clones: Vec<(String, PackageClone)>,
    /// The stock entries, by package id.
    pub entries: Vec<(String, StockEntry)>,
    /// What was merged or left out when two packages give one place, for the log.
    pub notes: Vec<String>,
}

/// `packages` merged in VISE's package order: see the module's doc.
#[must_use]
pub fn settle(mut packages: Vec<Package>) -> Settled {
    packages.sort_by(|a, b| (a.load_order, &a.id).cmp(&(b.load_order, &b.id)));
    let mut out = Settled::default();
    // the diffs kept: (package, id, diff)
    let mut diffs: Vec<(usize, String, StockDiff)> = Vec::new();
    for (i, p) in packages.into_iter().enumerate() {
        let Package {
            id,
            car,
            diffs: own,
            clones,
            entries,
            ..
        } = p;
        for d in own {
            settle_diff(Given { at: i, id: &id }, d, &mut diffs, &mut out.notes);
        }
        for c in clones {
            let first = (out.clones.iter())
                .find(|(_, k)| k.table() == c.table() && k.to() == c.to())
                .map(|(first, _)| first.clone());
            match first {
                Some(first) => out.notes.push(format!(
                    "{id}: clone of the {} as {} left out; {first} clones that name already, and vise-vfs keeps the earlier package's",
                    c.table(),
                    c.to()
                )),
                None => out.clones.push((id.clone(), c)),
            }
        }
        for e in entries {
            if out.entries.iter().any(|(_, k)| k.key == e.key) {
                out.notes.push(format!(
                    "{id}: stock entry 0x{:016x} left out; an earlier package gives that key, and vise-vfs keeps the earlier package's",
                    e.key
                ));
            } else if out.entries.len() >= MAX_ITEMS {
                out.notes.push(format!(
                    "{id}: stock entry 0x{:016x} left out; past vise-vfs's {MAX_ITEMS} entries in one manifest",
                    e.key
                ));
            } else {
                out.entries.push((id.clone(), e));
            }
        }
        out.cars.push(car);
    }
    for (i, _, d) in diffs {
        if let Some(car) = out.cars.get_mut(i) {
            car.shared.push(TableRows {
                table: TableId::Entry {
                    file: d.file,
                    archive: d.archive,
                    key: d.key,
                },
                rows: RowSet::Diff {
                    diff: d.diff,
                    virt: 0,
                },
            });
        }
    }
    out
}

/// The package a diff comes from: its place in the order, and its id.
#[derive(Clone, Copy)]
struct Given<'a> {
    at: usize,
    id: &'a str,
}

/// Diff `d` of package `by` into `kept`: joined to the first of its entry, after it, or left out.
fn settle_diff(
    by: Given<'_>,
    d: StockDiff,
    kept: &mut Vec<(usize, String, StockDiff)>,
    notes: &mut Vec<String>,
) {
    let id = by.id;
    let what = format!("{id}: diffs[{}] 0x{:016x}", d.index, d.key);
    let Some((_, first, f)) = kept.iter_mut().find(|(_, _, f)| f.key == d.key) else {
        kept.push((by.at, id.to_owned(), d));
        return;
    };
    if !f.same_place(&d) {
        notes.push(format!(
            "{what}: left out; in {}, not {} as {first} gives it, and vise-vfs skips it",
            d.file, f.file
        ));
    } else if (f.diff.size, f.diff.fnv) == (d.diff.size, d.diff.fnv) {
        f.diff.changes.extend(d.diff.changes);
        notes.push(format!(
            "{what}: applied after {first}'s diff of it, as vise-vfs applies them; where both change a byte, this one's is kept"
        ));
    } else {
        notes.push(format!(
            "{what}: left out; made for other stock bytes than {first}'s diff of it"
        ));
    }
}

/// The files of `entries` under [`ENTRIES_DIR`], by their path in the package: the manifest,
/// described as `description`, and each entry's diff; none when there are no entries (vise-vfs
/// rejects an empty list).
#[must_use]
pub fn entries_files(entries: &[StockEntry], description: &str) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    if entries.is_empty() {
        return out;
    }
    let mut list: Vec<serde_json::Value> = Vec::with_capacity(entries.len());
    for (n, e) in entries.iter().enumerate() {
        let mut row = serde_json::Map::new();
        match &e.name {
            Some(name) => row.insert("name".to_owned(), name.clone().into()),
            None => row.insert("key".to_owned(), format!("0x{:016x}", e.key).into()),
        };
        row.insert("ext".to_owned(), e.ext.clone().into());
        row.insert("from".to_owned(), format!("0x{:016x}", e.from).into());
        row.insert("file".to_owned(), e.file.clone().into());
        if e.archive != 0 {
            row.insert("archive".to_owned(), format!("0x{:016x}", e.archive).into());
        }
        if let Some(d) = &e.diff {
            let rel = format!("{DIFFS}/{n}-{:016x}.s21diff", e.key);
            out.insert(format!("{ENTRIES_DIR}/{rel}"), d.encode());
            row.insert("diff".to_owned(), rel.into());
        }
        list.push(serde_json::Value::Object(row));
    }
    let mut json = serde_json::Map::new();
    json.insert("schema".to_owned(), ENTRIES_SCHEMA.into());
    json.insert("description".to_owned(), description.into());
    json.insert("entries".to_owned(), list.into());
    out.insert(
        format!("{ENTRIES_DIR}/{ENTRIES_MANIFEST}"),
        serde_json::Value::Object(json).to_string().into_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::s21::Change;
    use crate::ir::vise::CloneRow;
    use crate::ir::{Kind, Origin};

    /// A diff of the entry `key` of `file` over stock bytes of `size`, putting `byte` at `at`.
    fn diff(file: &str, key: u64, size: u64, change: (u32, u8)) -> StockDiff {
        StockDiff {
            file: file.into(),
            archive: 0,
            key,
            ext: "zmt".into(),
            diff: Diff {
                size,
                fnv: 0,
                reserved: 0,
                changes: vec![Change {
                    at: change.0,
                    bytes: vec![change.1],
                }],
            },
            index: 0,
        }
    }

    fn entry(key: u64) -> StockEntry {
        StockEntry {
            key,
            name: None,
            ext: "zmt".into(),
            from: 1,
            file: "levels.rpf".into(),
            archive: 0,
            diff: None,
        }
    }

    fn package(id: &str, load_order: i64) -> Package {
        let from = Origin {
            format: None,
            path: id.into(),
            label: id.into(),
            pack: String::new(),
        };
        Package {
            id: id.into(),
            load_order,
            car: Car::new(id, Kind::Unnamed, from),
            diffs: Vec::new(),
            clones: Vec::new(),
            entries: Vec::new(),
        }
    }

    fn walk(to: &str) -> PackageClone {
        PackageClone::Walk {
            from: "akane".into(),
            to: to.into(),
        }
    }

    /// Two packages giving one place: in `(load_order, id)` order, diffs joined, the earlier's
    /// clone and entry kept.
    #[test]
    fn two_packages_settled_as_vise_vfs_merges_them() {
        let mut late = package("aaa", 1);
        late.diffs = vec![
            diff("levels.rpf", 7, 4, (0, 2)),
            diff("data.rpf", 8, 4, (0, 2)),
            diff("levels.rpf", 9, 5, (0, 2)),
        ];
        late.clones = vec![walk("one"), walk("two")];
        late.entries = vec![entry(1), entry(3)];
        let mut early = package("zzz", 0);
        early.diffs = vec![
            diff("LEVELS.rpf", 7, 4, (0, 1)),
            diff("levels.rpf", 8, 4, (0, 1)),
            diff("levels.rpf", 9, 4, (0, 1)),
        ];
        early.clones = vec![walk("one")];
        early.entries = vec![entry(1), entry(2)];
        let out = settle(vec![late, early]);
        let ids: Vec<&str> = out.cars.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["zzz", "aaa"]);
        // all three entries are the first package's: one joined, two left out
        assert_eq!(out.cars[1].shared, Vec::<TableRows>::new());
        let RowSet::Diff { diff: joined, .. } = &out.cars[0].shared[0].rows else {
            panic!("no diff")
        };
        let bytes: Vec<u8> = joined.changes.iter().map(|c| c.bytes[0]).collect();
        assert_eq!(bytes, [1, 2]);
        assert_eq!(out.cars[0].shared.len(), 3);
        let clones: Vec<(&str, &str)> = (out.clones.iter())
            .map(|(id, c)| (id.as_str(), c.to()))
            .collect();
        assert_eq!(clones, [("zzz", "one"), ("aaa", "two")]);
        let keys: Vec<u64> = out.entries.iter().map(|(_, e)| e.key).collect();
        assert_eq!(keys, [1, 2, 3]);
        assert_eq!(out.notes.len(), 5, "{:?}", out.notes);
        assert!(out.notes[0].contains("applied after zzz's diff"));
        assert!(out.notes[1].contains("in data.rpf, not levels.rpf as zzz gives it"));
        assert!(out.notes[2].contains("other stock bytes"));
        assert!(out.notes[3].starts_with("aaa: clone of the walk as one left out; zzz"));
        assert!(out.notes[4].starts_with("aaa: stock entry 0x0000000000000001 left out"));
        // a register clone of one name is no clash with a walk clone of it
        let mut p = package("p", 0);
        p.clones = vec![
            walk("one"),
            PackageClone::Register(CloneRow {
                from: "akane".into(),
                to: "one".into(),
                set: Vec::new(),
                sheets: Vec::new(),
            }),
        ];
        assert_eq!(settle(vec![p]).clones.len(), 2);
    }

    #[test]
    fn stock_entries_manifest() {
        assert!(entries_files(&[], "d").is_empty());
        let mut nested = entry(0xab);
        nested.archive = 0xcd;
        let mut named = entry(0xef);
        named.name = Some("mine_vehicleinfostr".into());
        named.diff = Some(diff("packs.rpf", 1, 8, (0, 1)).diff);
        let files = entries_files(&[entry(2), nested, named], "d");
        let json: serde_json::Value =
            serde_json::from_slice(&files["entries/entries.json"]).unwrap();
        assert_eq!(json["schema"], ENTRIES_SCHEMA);
        assert_eq!(json["description"], "d");
        assert_eq!(
            json["entries"],
            serde_json::json!([
                {"key": "0x0000000000000002", "ext": "zmt", "from": "0x0000000000000001", "file": "levels.rpf"},
                {"key": "0x00000000000000ab", "ext": "zmt", "from": "0x0000000000000001", "file": "levels.rpf",
                 "archive": "0x00000000000000cd"},
                {"name": "mine_vehicleinfostr", "ext": "zmt", "from": "0x0000000000000001", "file": "levels.rpf",
                 "diff": "diffs/2-00000000000000ef.s21diff"},
            ])
        );
        assert!(files["entries/diffs/2-00000000000000ef.s21diff"].starts_with(b"S21DIFF1"));
    }
}
