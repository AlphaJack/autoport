//! A Vehicle Forge package read against the manifest of an update of it (`ir::forge_update`).
//!
//! Its files, by the SHA-256 the manifest names (`old`), and its prepared install, the update's
//! XOR patches of the variant Autoport reads applied and checked against the manifest's `new`.
//! `load/forge_update.rs` pairs the update with the package that passes. FORMATS.md -> "Vehicle
//! Forge".

use std::fmt;
use std::path::{Path, PathBuf};

use crate::model::Component;
use crate::read::forge::update::{self, Zipped};
use autoport_ir::files::Files;
use autoport_ir::hash::sha256;
use autoport_ir::ir::forge_update::{Asset, ForgeUpdate, Sha, Variant};

/// The folder of a package's models, beside its `rvr-package.ini`.
const ADDON: &str = "addon";
/// The package's own file, which lists the SHA-256 of its models.
const PACKAGE: &str = "rvr-package.ini";
/// Why a package is not the one an update is for.
#[derive(Debug)]
pub enum Mismatch {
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
///
/// # Errors
/// A file of it is missing or not the one the update names, it has no variant the update patches,
/// or a patch fails.
#[doc(hidden)]
pub fn check<'u>(
    fs: &dyn Files,
    c: &Component,
    u: &'u ForgeUpdate,
) -> Result<&'u Variant, Mismatch> {
    assets(fs, package_dir(c), &u.assets)?;
    variant(fs, c, u)
}
