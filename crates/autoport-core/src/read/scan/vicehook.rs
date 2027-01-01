//! ViceHook's mod packages (`vicemod.json`, `read/formats/vicemod.rs`).
//!
//! The package is a frame around formats Autoport reads on their own: `asi/` plugins are set aside
//! as any Windows plugin, `scripts/<id>/` as Lua scripts, a `data/vicerpf-mod.json` folder is read
//! as a vicerpf mod, and loose `data/stream/` files as vise-vfs stream files. What is left is loose
//! files at game paths (`data/<mount>/<path>`), which vicerpf's loader serves in place of the game's
//! `<mount>:/<path>`: one component of whole game files ([`Format::MountedFiles`]), which vise-vfs
//! serves the same way from the package's `overrides/<mount>/<path>`. Those vise-vfs does not take
//! as a mount's files are set aside, each named in the report.

use std::path::{Path, PathBuf};

use super::ReadError;
use super::names::lower_name;
use super::vicerpf_mods::manifest_text;
use super::walk::part_name;
use crate::files::{Files, files_under};
use crate::ir::Format;
use crate::model::{Component, LooseFile, Pack, PackError, Skipped, SkippedFile};
use crate::read::formats::vicemod;

/// The package's manifest, on top of it.
pub(super) const MANIFEST: &str = "vicemod.json";
/// The package's game data folder.
const DATA: &str = "data";
/// The folder of `data/` with streamed files by name.
const STREAM: &str = "stream";
/// A vicerpf mod folder's manifest: `data/` is one when it has it.
const VICERPF: &str = "vicerpf-mod.json";
/// Top folders of vise-vfs's loose mount that are no mount (`vfs_index.hpp`,
/// `layer1_skip_directory`): streamed files, vise-textures' files and its own cache.
const NOT_MOUNTS: [&str; 3] = [STREAM, "textures", ".vise_cache"];
/// Folders vise-vfs skips at any depth of its loose mount (`layer1_skip_directory`).
const SKIPPED_ANYWHERE: [&str; 2] = ["patches", ".disabled"];

/// Reads the package's `vicemod.json` at `f`: an error for the pack when it does not read as the
/// installer requires.
pub(super) fn read_package(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    if let Err(e) = package(fs, f) {
        pack.errors.push(PackError::unread(f, e));
    }
}

/// The package's `vicemod.json` at `f`.
fn package(fs: &dyn Files, f: &Path) -> Result<vicemod::Manifest, ReadError> {
    manifest_text(fs, f).and_then(|t| vicemod::manifest(&t).map_err(ReadError::ViceMod))
}

/// The loose files at game paths of each package among `files` that no component took: one
/// [`Format::MountedFiles`] component per package for those vise-vfs serves at their path, the
/// rest set aside ([`Skipped::MountedFile`]). Run after every other reader.
pub(super) fn read_mounted(fs: &dyn Files, pack: &mut Pack, files: &[PathBuf]) {
    let manifests: Vec<&PathBuf> = files.iter().filter(|f| lower_name(f) == MANIFEST).collect();
    for manifest in manifests {
        let Some(dir) = manifest.parent() else {
            continue;
        };
        let data = dir.join(DATA);
        if fs.is_file(&data.join(VICERPF)) {
            continue;
        }
        let stream = data.join(STREAM);
        let left: Vec<PathBuf> = (files_under(fs, &data).into_iter())
            .filter(|f| !f.starts_with(&stream) && !taken(pack, f))
            .collect();
        let mut loose = Vec::new();
        for path in left {
            match mounted_at(&data, &path) {
                Some(at) => {
                    let len = fs.meta(&path).map_or(0, |m| m.len);
                    loose.push(LooseFile { path, at, len });
                }
                None => pack.skipped.push(SkippedFile {
                    path,
                    why: Skipped::MountedFile,
                }),
            }
        }
        if loose.is_empty() {
            continue;
        }
        let label = package(fs, manifest).map_or_else(|_| lower_name(dir), |m| m.name);
        let mut c = Component::new(Format::MountedFiles, data, label);
        c.notes.push(format!(
            "{} game file(s) handed to VISE whole in place of the game's, at their <mount>:/<path>",
            loose.len()
        ));
        c.loose = loose;
        pack.components.push(c);
    }
}

/// The path of `f`, a file below a package's `data` folder, under vise-vfs's loose mount (`<mount>`,
/// then each folder and the file's name): `None` for a file at the top of `data/`, in a folder that
/// is no mount, or in one vise-vfs skips.
fn mounted_at(data: &Path, f: &Path) -> Option<Vec<String>> {
    let at: Vec<String> = f
        .strip_prefix(data)
        .ok()?
        .components()
        .map(part_name)
        .collect();
    let (mount, below) = at.split_first()?;
    let (_, folders) = below.split_last()?;
    let is = |names: &[&str], part: &String| names.iter().any(|n| part.eq_ignore_ascii_case(n));
    let served = !is(&NOT_MOUNTS, mount)
        && !std::iter::once(mount)
            .chain(folders)
            .any(|p| is(&SKIPPED_ANYWHERE, p));
    served.then_some(at)
}

/// Whether a component of `pack` takes `f`, or it is set aside already.
fn taken(pack: &Pack, f: &Path) -> bool {
    pack.components.iter().any(|c| f.starts_with(&c.path))
        || pack.skipped.iter().any(|s| s.path == f)
}
