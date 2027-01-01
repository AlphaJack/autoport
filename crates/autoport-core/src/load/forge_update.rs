//! Vehicle Forge package updates (the Lamborghini Revuelto's C69, `ir::forge_update`) paired with
//! the packages they update.
//!
//! An update's package (C41) is the one among the packs whose car has the update's model name
//! and whose files are those the update's manifest names by SHA-256 (`old`). The update's own car
//! is set aside; its models are read over the package's car (`copies/sources.rs`).
//!
//! The package's prepared install is checked too: its audio metadata (kept, served whole) and the
//! update's XOR patches of the variant Autoport reads, each result checked against the manifest's
//! `new`. What those patches change (the catalogue and handling rows of the car) is left out with
//! the rest of the prepared install: the car copy builds those rows. FORMATS.md -> "Vehicle Forge".

use std::fmt;
use std::path::{Path, PathBuf};

use crate::files::Files;
use crate::hash::sha256;
use crate::ir::forge_update::{Asset, ForgeUpdate, Sha, Variant};
use crate::model::{Component, Pack, Refusal, Support};
use crate::read::forge::update::{self, Zipped};

/// The folder of a package's models, beside its `rvr-package.ini`.
const ADDON: &str = "addon";
/// The package's own file, which lists the SHA-256 of its models.
const PACKAGE: &str = "rvr-package.ini";
/// The packages updates are known for, by car: what to put in cars/ for one.
const KNOWN: [(&str, &str); 1] = [(
    "lamborghini_revuelto_workshop_gta5",
    "the Lamborghini Revuelto add-on C41",
)];

/// Why a package is not the one an update is for.
#[derive(Debug)]
enum Mismatch {
    /// A file of it, by its path below the package, is missing or not the one the update names.
    File(String),
    /// It has no prepared install, or none of the update's variants.
    NoVariant,
    /// A patch of its prepared install fails.
    Patch { file: String, error: update::Error },
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(at) => write!(f, "{at}: missing, or not the file the update names"),
            Self::NoVariant => {
                f.write_str("no prepared install (registry/) with a variant the update patches")
            }
            Self::Patch { file, error } => write!(f, "{file}: {error}"),
        }
    }
}

/// `dir` and the path `at` below it.
fn under(dir: &Path, at: &[String]) -> PathBuf {
    at.iter().fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// The package's folder of the car `c`: its `addon/` folder's parent.
fn package_dir(c: &Component) -> &Path {
    match c.path.parent() {
        Some(p) if c.path.ends_with(ADDON) => p,
        _ => &c.path,
    }
}

/// The SHA-256 of the file `at` below `dir`, when it reads.
fn sha_of(fs: &dyn Files, dir: &Path, at: &[String]) -> Option<Sha> {
    fs.read(&under(dir, at)).ok().map(|b| sha256(&b))
}

/// Whether the package in `dir` has every file of `assets` as the update names it. A file the
/// update replaces that the package's `rvr-package.ini` lists (a model of `addon/`) is matched by
/// the SHA-256 listed, once that file is matched itself: its bytes are not read.
fn assets(fs: &dyn Files, dir: &Path, assets: &[Asset]) -> Result<(), Mismatch> {
    let ini = fs.read_string(&dir.join(PACKAGE)).unwrap_or_default();
    let listed = update::listed(&ini);
    let ini_checked = assets.iter().any(|a| a.at == [PACKAGE]);
    for a in assets {
        let by_list = match a.at.as_slice() {
            [folder, name] if folder.as_str() == ADDON && a.payload.is_some() && ini_checked => {
                listed.get(name).copied()
            }
            _ => None,
        };
        let sha = by_list.or_else(|| sha_of(fs, dir, &a.at));
        if sha != Some(a.old) {
            return Err(Mismatch::File(a.at.join("/")));
        }
    }
    Ok(())
}

/// The variant of `u` that the prepared install of `c` is read from, with its audio metadata and
/// its patched files checked.
fn variant<'u>(fs: &dyn Files, c: &Component, u: &'u ForgeUpdate) -> Result<&'u Variant, Mismatch> {
    let audio = c.loose.first().ok_or(Mismatch::NoVariant)?;
    let shown = || audio.at.join("/");
    let bytes = fs.read(&audio.path).map_err(|_| Mismatch::File(shown()))?;
    if sha256(&bytes) != u.audio {
        return Err(Mismatch::File(shown()));
    }
    // `<variant>/mods/<at>`
    let dir = (audio.path.ancestors().nth(audio.at.len() + 1)).ok_or(Mismatch::NoVariant)?;
    let name = dir.file_name().map(|n| n.to_string_lossy());
    let v = (u.variants.iter())
        .find(|v| name.as_deref() == Some(v.name.as_str()))
        .ok_or(Mismatch::NoVariant)?;
    for p in &v.files {
        let file = p.at.join("/");
        let old = fs
            .read(&under(dir, &p.at))
            .map_err(|_| Mismatch::File(file.clone()))?;
        let delta = fs
            .read(&under(&u.dir, &p.delta))
            .map_err(|_| Mismatch::File(p.delta.join("/")))?;
        update::patch(&old, Zipped(&delta), p).map_err(|error| Mismatch::Patch { file, error })?;
    }
    Ok(v)
}

/// The package `c` updated by `u`, checked: the variant read.
fn check<'u>(fs: &dyn Files, c: &Component, u: &'u ForgeUpdate) -> Result<&'u Variant, Mismatch> {
    assets(fs, package_dir(c), &u.assets)?;
    variant(fs, c, u)
}

/// Whether `c` is a package an update may be for: a waiting car of that name, no update itself.
fn candidate(c: &Component, model: &str) -> bool {
    let named = c.copy.as_ref().is_some_and(|copy| copy.name == model);
    named && c.update.is_none() && c.updated.is_none() && matches!(c.support, Support::Planned(_))
}

/// The package of `packs` that `u` updates (its pack and component), and the variant read.
fn base_of<'u>(
    fs: &dyn Files,
    packs: &[Pack],
    u: &'u ForgeUpdate,
) -> Option<((usize, usize), &'u Variant)> {
    for (p, pack) in packs.iter().enumerate() {
        for (i, c) in pack.components.iter().enumerate() {
            if !candidate(c, &u.model) {
                continue;
            }
            match check(fs, c, u) {
                Ok(v) => return Some(((p, i), v)),
                Err(e) => tracing::warn!(
                    car = u.model.as_str(),
                    reason = %e,
                    "{} / {}: not the package the update is for",
                    pack.id,
                    c.label
                ),
            }
        }
    }
    None
}

/// What to put in cars/ for an update of `model`.
fn needed(model: &str) -> String {
    KNOWN.iter().find(|(m, _)| *m == model).map_or_else(
        || format!("the package of {model} it updates"),
        |(_, base)| (*base).to_owned(),
    )
}

/// What the update `u` changes that the car copy leaves out, in the variant `v`.
fn left_out(u: &ForgeUpdate, v: &Variant) {
    let lamps = if v.lamps_added.is_empty() {
        String::new()
    } else {
        format!(" (lamps added: {})", v.lamps_added.join(", "))
    };
    tracing::warn!(
        car = u.model.as_str(),
        reason = "the car copy builds the car's catalogue and handling rows, so of the update's lamp edits only those in its models load; to carry them, the patched catalogue's and handling's rows of the car would be read as row changes and set in the copy's rows",
        "{}: the update's patched catalogue and handling{lamps} left out",
        v.name
    );
}

/// Pairs each waiting update of `packs` with the package it updates: the update is set aside and
/// its models go over that package's car. An update with none is refused.
pub fn pair(fs: &dyn Files, packs: &mut [Pack]) {
    let updates: Vec<(usize, usize)> = (packs.iter().enumerate())
        .flat_map(|(p, pack)| {
            (pack.components.iter().enumerate())
                .filter(|(_, c)| c.update.is_some() && matches!(c.support, Support::Planned(_)))
                .map(move |(i, _)| (p, i))
        })
        .collect();
    for (p, i) in updates {
        let Some(u) = packs[p].components[i].update.clone() else {
            continue;
        };
        let _pack = crate::log::pack(&packs[p].id).entered();
        let Some(((bp, bi), v)) = base_of(fs, packs, &u) else {
            let why = Refusal::NoUpdateBase(needed(&u.model));
            tracing::warn!(car = u.model.as_str(), reason = %why, "not built");
            packs[p].components[i].support = Support::Refused(why);
            continue;
        };
        let by = format!("{} / {}", packs[bp].id, packs[bp].components[bi].label);
        let models = packs[p].components[i].path.clone();
        packs[p].components[i].support = Support::Refused(Refusal::Updates(by.clone()));
        let note = format!(
            "updated by {} / {}: its models read over this car's",
            packs[p].id, packs[p].components[i].label
        );
        let base = &mut packs[bp].components[bi];
        base.notes.push(note);
        base.updated = Some(models);
        tracing::info!(
            car = u.model.as_str(),
            "an update of {by}: its models load over that car's"
        );
        left_out(&u, v);
    }
}

#[cfg(test)]
mod tests;
