//! mod-loader-ext's data mods (mexht/mod-loader-ext, its README and `src/mod_loader_ext.cpp`):
//! `mods/<mod>/` beside `mod_loader_ext.dll`, with an optional `mod.json` (`name`, `version`,
//! `requires`), `rpf/<path>.rpf` (a whole archive, served in place of the game's `<path>.rpf`),
//! `files/<path>` (a loose file, served in place of the game's `<path>`) and `.disabled` (the mod
//! is skipped). Each is a whole file of the game folder: Autoport's package serves it at
//! `overrides/g/<path>`, where vise-vfs's loose mount serves it in place of the game's, as a
//! ViceHook package's loose files are ([`super::vicehook`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::generators::json_of;
use super::keystone;
use super::names::{ext, lower_name};
use super::vicehook::mounted_at;
use crate::model::{Component, LooseFile, Pack, Refusal, Skipped, SkippedFile, Support};
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir::Format;
use autoport_ir::names::LoaderExtKey;

/// The loader, at the top of the mods folder.
pub(super) const LOADER: &str = "mod_loader_ext.dll";
/// A mod's folder of whole archives.
const ARCHIVES: &str = "rpf";
/// A mod's folder of loose files.
const LOOSE: &str = "files";
/// The file that turns a mod off.
const OFF: &str = ".disabled";
/// vise-vfs's mount of the game folder.
const GAME: &str = "g";

/// The mod folders among `files`' folders: those holding `rpf/` or `files/` with a `mod.json` that
/// is not Keystone's, or beside the loader.
pub(super) fn roots(fs: &dyn Files, files: &[PathBuf]) -> BTreeSet<PathBuf> {
    let loaders: BTreeSet<&Path> = (files.iter())
        .filter(|f| lower_name(f) == LOADER)
        .filter_map(|f| f.parent())
        .collect();
    let is_mod = |m: &Path| {
        let manifest = m.join(keystone::MANIFEST);
        let own = fs.is_file(&manifest) && keystone::manifest(fs, &manifest).is_none();
        own || m.parent().is_some_and(|p| loaders.contains(p))
    };
    files
        .iter()
        .filter_map(|f| {
            f.ancestors()
                .skip(1)
                .filter(|a| [ARCHIVES, LOOSE].contains(&lower_name(a).as_str()))
                .filter_map(Path::parent)
                .find(|m| is_mod(m))
                .map(Path::to_path_buf)
        })
        .collect()
}

/// Each mod of `roots`: one [`Format::LoaderExt`] component of its archives and loose files, at
/// the game folder's paths; a file vise-vfs serves at no path is set aside
/// ([`Skipped::MountedFile`]). A mod turned off is refused.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, roots: &BTreeSet<PathBuf>) {
    for dir in roots {
        let mut loose = Vec::new();
        for path in files_under(fs, dir) {
            let Some((top, below)) = path.strip_prefix(dir).ok().and_then(split_top) else {
                continue;
            };
            let archive = top == ARCHIVES && ext(&path) == "rpf";
            if !archive && top != LOOSE {
                continue;
            }
            match mounted_at(&Path::new(GAME).join(below)) {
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
        let mut c = Component::new(Format::LoaderExt, dir.clone(), label(fs, dir));
        c.notes.push(format!(
            "{} whole game file(s) handed to VISE in place of the game's, at their path in the game folder",
            loose.len()
        ));
        if fs.is_file(&dir.join(OFF)) {
            c.support = Support::Refused(Refusal::MarkedOff);
        }
        c.loose = loose;
        pack.components.push(c);
    }
}

/// The first folder of `rel`, a path in a mod's folder, in lowercase, and the rest of it.
fn split_top(rel: &Path) -> Option<(String, PathBuf)> {
    let mut parts = rel.components();
    let top = parts
        .next()?
        .as_os_str()
        .to_string_lossy()
        .to_ascii_lowercase();
    let below = parts.as_path().to_path_buf();
    (!below.as_os_str().is_empty()).then_some((top, below))
}

/// The mod's name in its `mod.json`, else its folder's.
fn label(fs: &dyn Files, dir: &Path) -> String {
    json_of(fs, &dir.join(keystone::MANIFEST), None)
        .and_then(|j| {
            j.get(LoaderExtKey::Name.as_str())?
                .as_str()
                .map(str::to_owned)
        })
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| lower_name(dir))
}
