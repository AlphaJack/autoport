//! VISE packages a car pack ships (`packages/<id>/` with its `vise.mod.json`), which Hazey Car
//! Loader 2.0 copies into VISE's `packages/` but for their `scripts/` and `plugins/`.
//!
//! Their `stream/` folders are read as vise-vfs stream files and their `textures/` as vise-textures'
//! `.dgtex` files, as anywhere in a pack; their `scripts/` and `plugins/` are set aside as any
//! package's Luau scripts and Windows plugins (`scripts.rs`), and `assets/`, which only those load,
//! with them. What this reads is the rest vise-vfs takes from a package, one component a package
//! ([`Format::VisePackage`]): `ranges/ranges.json` as byte ranges, `overrides/` as whole game files
//! at their path in the mount, `patches/` as its patches, served from Autoport's package as from
//! the pack's own. `tables/` and `entries/` are set aside ([`Skipped::PackageRows`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::names::lower_name;
use super::scripts::MANIFEST;
use super::vicerpf_mods::manifest_text;
use super::walk::part_names;
use crate::files::{Files, files_under};
use crate::ir::Format;
use crate::model::{Component, LooseFile, Pack, Skipped, SkippedFile};
use crate::names::ViseModKey;
use crate::read::formats::byte_ranges;
use crate::vise::{OVERRIDES, PATCHES};
use crate::write::ranges::{DIR as RANGES, MANIFEST as RANGES_MANIFEST};

/// The folders of rows vise-vfs merges into the shared tables (`tables/tables.json`) and of stock
/// entries it serves under new keys (`entries/entries.json`).
const ROWS: [&str; 2] = [crate::ir::vise::DIR, "entries"];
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

/// Reads each of `packages`: a [`Format::VisePackage`] component with its ranges, whole game files
/// and patches, when it has any or the log has something to say of them; its rows and its scripts'
/// assets set aside.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, packages: &BTreeSet<PathBuf>) {
    for dir in packages {
        let under = |name: &str| folder(fs, dir, name).map(|d| files_under(fs, &d));
        let mut c = Component::new(Format::VisePackage, dir.clone(), label(fs, dir));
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
        let set_aside = (ROWS.iter().filter_map(|&d| under(d)).flatten())
            .map(|path| (path, Skipped::PackageRows))
            .chain((under(ASSETS).into_iter().flatten()).map(|p| (p, Skipped::PackageAssets)));
        pack.skipped
            .extend(set_aside.map(|(path, why)| SkippedFile { path, why }));
        let served: Vec<String> = [
            (c.ranges.len(), "byte range(s) of game files"),
            (c.loose.len(), "whole game file(s) at their <mount>:/<path>"),
            (patches, "file(s) of its patches"),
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
        if !c.notes.is_empty() {
            pack.components.push(c);
        }
    }
}

/// The folder `name` of the package `dir`, in any case, when it has one.
fn folder(fs: &dyn Files, dir: &Path, name: &str) -> Option<PathBuf> {
    (fs.list(dir).ok()?.into_iter())
        .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) && fs.is_dir(p))
}

/// The package's name for the log: its manifest's `name`, else its `id`, else its folder's.
fn label(fs: &dyn Files, dir: &Path) -> String {
    let json = manifest_text(fs, &dir.join(MANIFEST))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let key = |k: ViseModKey| {
        json.as_ref()?
            .get(k.as_str())?
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    key(ViseModKey::Name)
        .or_else(|| key(ViseModKey::Id))
        .unwrap_or_else(|| lower_name(dir))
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
    let left_out = |e: &dyn std::fmt::Display| {
        format!(
            "{}: {e}; left out whole, as vise-vfs rejects it",
            f.display()
        )
    };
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
