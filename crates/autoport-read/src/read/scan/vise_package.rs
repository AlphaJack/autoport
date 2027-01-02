//! VISE packages a car pack ships (`packages/<id>/` with its `vise.mod.json`), which Hazey Car
//! Loader 2.0 copies into VISE's `packages/` but for their `scripts/` and `plugins/`.
//!
//! Their `stream/` folders are read as vise-vfs stream files and their `textures/` as vise-textures'
//! `.dgtex` files, as anywhere in a pack; their `scripts/` and `plugins/` are set aside as any
//! package's Luau scripts and Windows plugins (`scripts.rs`), and `assets/`, which only those load,
//! with them. What this reads is the rest vise-vfs takes from a package, one component a package
//! ([`Format::VisePackage`]): `ranges/ranges.json` as byte ranges, `overrides/` as whole game files
//! at their path in the mount, `patches/` as its patches, served from Autoport's package as from
//! the pack's own; `tables/tables.json` and `entries/entries.json` with their data files as its
//! rows of the shared tables and its stock entries under new keys ([`Package`]), merged into
//! Autoport's own when the game folder is known (`ir/vise_package.rs`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::names::lower_name;
use super::scripts::MANIFEST;
use super::vicerpf_mods::manifest_text;
use super::walk::part_names;
use crate::model::{Component, LooseFile, Pack, Skipped, SkippedFile, Support};
use crate::read::cars::OriginOf;
use crate::read::formats::vise_rows::{self, DiffItem};
use crate::read::formats::{byte_ranges, s21};
use crate::read::rows::part;
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir;
use autoport_ir::ir::vise::{DIR as TABLES, MANIFEST as TABLES_MANIFEST, MAX_DATA, PackageClone};
use autoport_ir::ir::vise_package::{
    ENTRIES_DIR, ENTRIES_MANIFEST, Package, StockDiff, StockEntry,
};
use autoport_ir::ir::{Base, Car, Format, Kind, Origin, RowSet, Rows, TableId, TableRows};
use autoport_ir::names::ViseModKey;
use autoport_ir::text::len_u64;
use autoport_ir::vise::ranges::{DIR as RANGES, MANIFEST as RANGES_MANIFEST};
use autoport_ir::vise::{OVERRIDES, PATCHES};

/// The folders of rows vise-vfs merges into the shared tables (`tables/tables.json`) and of stock
/// entries it serves under new keys (`entries/entries.json`).
const ROWS: [&str; 2] = [TABLES, ENTRIES_DIR];
/// The folder of the files the package's own scripts load.
const ASSETS: &str = "assets";

/// The VISE packages among `files`: the folders holding a `vise.mod.json`.
pub(super) fn dirs(files: &[PathBuf]) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter(|f| lower_name(f) == MANIFEST)
        .filter_map(|f| f.parent())
        .map(Path::to_path_buf)
        .collect()
}

/// Whether `f` lies in a folder of one of `packages` that [`read`] reads or sets aside, which no
/// other reader takes.
pub(super) fn owns(packages: &BTreeSet<PathBuf>, f: &Path) -> bool {
    packages.iter().any(|p| {
        f.strip_prefix(p)
            .ok()
            .and_then(|rel| rel.components().next())
            .is_some_and(|top| {
                let top = top.as_os_str();
                [RANGES, OVERRIDES, PATCHES, ASSETS]
                    .iter()
                    .chain(&ROWS)
                    .any(|d| top.eq_ignore_ascii_case(d))
            })
    })
}

/// Reads each of `packages`: a [`Format::VisePackage`] component with its ranges, whole game files,
/// patches, rows and stock entries, when it has any or the log has something to say of them; its
/// scripts' assets set aside.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, packages: &BTreeSet<PathBuf>) {
    for dir in packages {
        let under = |name: &str| folder(fs, dir, name).map(|d| files_under(fs, &d));
        let json = mod_manifest(fs, dir);
        let mut c = Component::new(Format::VisePackage, dir.clone(), label(json.as_ref(), dir));
        if let Some(ranges) = folder(fs, dir, RANGES) {
            read_ranges(fs, &mut c, &ranges.join(RANGES_MANIFEST));
        }
        if let Some(over) = folder(fs, dir, OVERRIDES) {
            c.loose = (files_under(fs, &over).into_iter())
                .filter_map(|path| {
                    let at = part_names(path.strip_prefix(&over).ok()?);
                    let len = fs.meta(&path).map_or(0, |m| m.len);
                    Some(LooseFile { path, at, len })
                })
                .collect();
        }
        let patches = under(PATCHES).as_ref().map_or(0, Vec::len);
        let set_aside = (under(ASSETS).into_iter().flatten()).map(|path| SkippedFile {
            path,
            why: Skipped::PackageAssets,
        });
        pack.skipped.extend(set_aside);
        let rows = package(fs, &mut c, json.as_ref());
        let (tables, entries) = rows.as_ref().map_or((0, 0), |p| {
            let cars =
                usize::from(matches!(p.car.catalogue.base, Base::Given(_))) + p.car.shared.len();
            (cars + p.diffs.len() + p.clones.len(), p.entries.len())
        });
        c.vise = rows.map(Arc::new);
        let served: Vec<String> = [
            (c.ranges.len(), "byte range(s) of game files"),
            (c.loose.len(), "whole game file(s) at their <mount>:/<path>"),
            (patches, "file(s) of its patches"),
            (tables, "list(s) of rows of the shared tables"),
            (entries, "stock entry(ies) under new keys"),
        ]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect();
        if !served.is_empty() {
            c.notes.push(format!(
                "its VISE package's {}, handed to VISE in Autoport's package",
                served.join(", ")
            ));
        }
        if !c.notes.is_empty() || c.vise.is_some() {
            pack.components.push(c);
        }
    }
}

/// New cars of a `stream` folder in a VISE package that the package's register clones name
/// (`as`, as `autoport convert` writes them): vise-vfs builds their catalogue rows from their
/// donors', so the folder is ready.
pub(super) fn adopt_streams(pack: &mut Pack) {
    let cloned: Vec<(PathBuf, Vec<(String, String)>)> = (pack.components.iter())
        .filter(|c| c.format == Format::VisePackage)
        .filter_map(|c| {
            let rows = c.vise.as_ref()?;
            let names = (rows.clones.iter())
                .filter_map(|k| match k {
                    PackageClone::Register(r) => Some((r.to.clone(), r.from.clone())),
                    PackageClone::Walk { .. } | PackageClone::Handling { .. } => None,
                })
                .collect();
            Some((c.path.clone(), names))
        })
        .collect();
    for c in &mut pack.components {
        if c.format != Format::ViseStream
            || c.adds.is_empty()
            || c.support != Support::Planned(super::stream::NO_DONOR)
        {
            continue;
        }
        let Some((_, names)) = cloned.iter().find(|(dir, _)| c.path.starts_with(dir)) else {
            continue;
        };
        let donors: Option<Vec<&str>> = (c.adds.iter())
            .map(|car| {
                (names.iter())
                    .find(|(to, _)| to == car)
                    .map(|(_, from)| from.as_str())
            })
            .collect();
        if let Some(donors) = donors {
            c.support = Support::Ready;
            c.notes.push(format!(
                "catalogue rows: its VISE package's register clones of {}",
                donors.join(", ")
            ));
        }
    }
}

/// The folder `name` of the package `dir`, in any case, when it has one.
fn folder(fs: &dyn Files, dir: &Path, name: &str) -> Option<PathBuf> {
    (fs.list(dir).ok()?.into_iter())
        .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) && fs.is_dir(p))
}

/// The package's `vise.mod.json`, when it reads.
fn mod_manifest(fs: &dyn Files, dir: &Path) -> Option<serde_json::Value> {
    let text = manifest_text(fs, &dir.join(MANIFEST)).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// The text of `json`'s key `k`, when it is some.
fn text_of(json: Option<&serde_json::Value>, k: ViseModKey) -> Option<String> {
    json?
        .get(k.as_str())?
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// The package's name for the log: its manifest's `name`, else its `id`, else its folder's.
fn label(json: Option<&serde_json::Value>, dir: &Path) -> String {
    text_of(json, ViseModKey::Name)
        .or_else(|| text_of(json, ViseModKey::Id))
        .unwrap_or_else(|| lower_name(dir))
}

/// The file `name` in `dir`, in any case, when it has one.
fn file_in(fs: &dyn Files, dir: &Path, name: &str) -> Option<PathBuf> {
    (fs.list(dir).ok()?.into_iter())
        .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) && fs.is_file(p))
}

/// The package's rows of the shared tables and its stock entries (`c`'s folder's `tables/` and
/// `entries/`), when it has either manifest; what vise-vfs rejects or skips of them and what
/// Autoport does not carry, noted on `c`. `json` is its `vise.mod.json`: its `id` and `load_order`
/// order it among the packages.
fn package(fs: &dyn Files, c: &mut Component, json: Option<&serde_json::Value>) -> Option<Package> {
    let dir = c.path.clone();
    let tables = folder(fs, &dir, TABLES);
    let entries = folder(fs, &dir, ENTRIES_DIR);
    let manifest = |d: Option<&PathBuf>, name: &str| d.and_then(|d| file_in(fs, d, name));
    let (tables_json, entries_json) = (
        manifest(tables.as_ref(), TABLES_MANIFEST),
        manifest(entries.as_ref(), ENTRIES_MANIFEST),
    );
    for (d, m, name) in [
        (&tables, &tables_json, TABLES_MANIFEST),
        (&entries, &entries_json, ENTRIES_MANIFEST),
    ] {
        if let (Some(d), None) = (d, m) {
            c.notes.push(format!(
                "{}: no {name}, so vise-vfs reads none of it; left out",
                d.display()
            ));
        }
    }
    if tables_json.is_none() && entries_json.is_none() {
        return None;
    }
    let order = json
        .and_then(|j| j.get(ViseModKey::LoadOrder.as_str()))
        .and_then(serde_json::Value::as_i64);
    let mut p = Package {
        id: text_of(json, ViseModKey::Id).unwrap_or_else(|| lower_name(&dir)),
        load_order: order.unwrap_or_default(),
        car: Car::new(&c.label, Kind::Unnamed, Origin::of(c)),
        diffs: Vec::new(),
        clones: Vec::new(),
        entries: Vec::new(),
    };
    if let (Some(d), Some(f)) = (&tables, &tables_json) {
        table_rows(fs, c, &mut p, (d, f));
    }
    if let (Some(d), Some(f)) = (&entries, &entries_json) {
        match manifest_text(fs, f)
            .map_err(|e| e.to_string())
            .and_then(|t| vise_rows::entries(&t).map_err(|e| e.to_string()))
        {
            Ok(items) => p.entries = stock_entries(fs, c, (d, f), items),
            Err(e) => c.notes.push(rejected(f, &e)),
        }
    }
    Some(p)
}

/// The entries of the package's `entries.json` (`at`: its folder and the manifest), each with its
/// diff read; one whose diff is missing, past 64 MiB or no `S21DIFF1` noted on `c` and left out,
/// as vise-vfs skips it.
fn stock_entries(
    fs: &dyn Files,
    c: &mut Component,
    at: (&Path, &Path),
    items: Vec<vise_rows::EntryItem>,
) -> Vec<StockEntry> {
    let (dir, file) = at;
    let mut out = Vec::with_capacity(items.len());
    for (mut entry, diff) in items {
        if let Some(rel) = diff {
            match diff_file(fs, dir, &rel) {
                Ok(d) => entry.diff = Some(d),
                Err(e) => {
                    c.notes.push(format!(
                        "{}: entry 0x{:016x}: {e}; left out, as vise-vfs skips it",
                        file.display(),
                        entry.key
                    ));
                    continue;
                }
            }
        }
        out.push(entry);
    }
    out
}

/// Why vise-vfs skips what names a data file of a package.
#[derive(Debug, thiserror::Error)]
enum DataFile {
    #[error("{0} is missing")]
    Missing(String),
    #[error("{0} is past 64 MiB")]
    Large(String),
    #[error("{0}")]
    Read(#[source] std::io::Error),
    #[error("{0}")]
    Decode(#[source] s21::Error),
}

/// The data file `rel` below `dir`, or why vise-vfs skips what names it.
fn data_file(fs: &dyn Files, dir: &Path, rel: &str) -> Result<Vec<u8>, DataFile> {
    let path = rel
        .split('/')
        .fold(dir.to_path_buf(), |path, part| path.join(part));
    match fs.meta(&path) {
        Ok(meta) if meta.len <= len_u64(MAX_DATA) && fs.is_file(&path) => fs
            .read(&path)
            .map(|bytes| bytes.to_vec())
            .map_err(DataFile::Read),
        Ok(_) => Err(DataFile::Large(rel.to_owned())),
        Err(_) => Err(DataFile::Missing(rel.to_owned())),
    }
}

/// The `S21DIFF1` file `rel` below `dir`, decoded, or why vise-vfs skips what names it.
fn diff_file(fs: &dyn Files, dir: &Path, rel: &str) -> Result<ir::s21::Diff, DataFile> {
    let bytes = data_file(fs, dir, rel)?;
    s21::diff(&bytes).map_err(DataFile::Decode)
}

/// The line of a manifest vise-vfs rejects whole.
fn rejected(f: &Path, e: &str) -> String {
    format!(
        "{}: {e}; left out whole, as vise-vfs rejects it",
        f.display()
    )
}

/// The rows of the package's `tables.json` (`at`: its folder and the manifest) onto `p`.
fn table_rows(fs: &dyn Files, c: &mut Component, p: &mut Package, at: (&Path, &Path)) {
    let (dir, file) = at;
    let read = manifest_text(fs, file)
        .map_err(|e| e.to_string())
        .and_then(|text| vise_rows::tables(&text).map_err(|e| e.to_string()));
    let manifest = match read {
        Ok(rows) => rows,
        Err(e) => return c.notes.push(rejected(file, &e)),
    };
    let show = file.display().to_string();
    c.notes
        .extend(manifest.left.iter().map(|line| format!("{show}: {line}")));
    // a data file, or why vise-vfs skips what names it
    let data = |rel: &str| data_file(fs, dir, rel).map_err(|e| e.to_string());
    let skip =
        |what: &str, why: &str| format!("{show}: {what}: {why}; left out, as vise-vfs skips it");
    if !manifest.vehicles.is_empty() {
        p.car.shared.push(TableRows {
            table: TableId::Content,
            rows: RowSet::Names(manifest.vehicles.clone()),
        });
    }
    if let Some(register) = &manifest.register {
        match data(register).and_then(|bytes| s21::fragment(&bytes).map_err(|e| e.to_string())) {
            Ok(fragment) => p.car.catalogue = Rows::from(Base::Given(RowSet::Register(fragment))),
            Err(e) => c.notes.push(skip("register", &e)),
        }
    }
    for (index, (kind, rel)) in manifest.parts.iter().enumerate() {
        match data(rel).and_then(|bytes| part(kind.how(), bytes).map_err(|e| e.to_string())) {
            Ok(rows) => p.car.shared.push(kind.rows(rows)),
            Err(e) => c.notes.push(skip(&format!("parts[{index}] {kind}"), &e)),
        }
    }
    for item in &manifest.diffs {
        let what = format!("diffs[{}] 0x{:016x}", item.index, item.key);
        let Some((archive_file, archive)) = item.place.clone() else {
            c.notes.push(format!(
                "{show}: {what}: a diff of a shared table left out; Autoport merges the shared tables' rows, and carries no diff of one"
            ));
            continue;
        };
        match diff_file(fs, dir, &item.data) {
            Ok(diff) => p.diffs.push(stock_diff(item, archive_file, archive, diff)),
            Err(e) => c.notes.push(skip(&what, &e.to_string())),
        }
    }
    p.clones.clone_from(&manifest.clones);
}

/// Diff `d` of the entry in `file`'s nested archive `archive`, decoded.
fn stock_diff(d: &DiffItem, file: String, archive: u64, diff: ir::s21::Diff) -> StockDiff {
    StockDiff {
        file,
        archive,
        key: d.key,
        ext: d.ext.clone(),
        diff,
        index: d.index,
    }
}

/// The ranges of the package's `ranges.json` at `f` into `c`; those vise-vfs skips, or all of them
/// when it rejects the manifest, noted.
fn read_ranges(fs: &dyn Files, c: &mut Component, f: &Path) {
    if !fs.is_file(f) {
        return;
    }
    let Some(dir) = f.parent() else {
        return;
    };
    let left_out = |e: &dyn std::fmt::Display| rejected(f, &e.to_string());
    let text = match manifest_text(fs, f) {
        Ok(t) => t,
        Err(e) => return c.notes.push(left_out(&e)),
    };
    match byte_ranges::read(&text, dir, |p| fs.meta(p).ok().map(|m| m.len)) {
        Ok(r) => {
            c.ranges = r.ranges;
            c.notes.extend(
                (r.skipped.iter())
                    .map(|s| format!("{}: {s}, left out as vise-vfs skips it", f.display())),
            );
        }
        Err(e) => c.notes.push(left_out(&e)),
    }
}
