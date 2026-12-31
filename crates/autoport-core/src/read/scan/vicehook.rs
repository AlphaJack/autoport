//! ViceHook's mod packages (`vicemod.json`, `read/formats/vicemod.rs`).
//!
//! The package is a frame around formats Autoport reads on their own: `asi/` plugins are set aside
//! as any Windows plugin, `scripts/<id>/` as Lua scripts, a `data/vicerpf-mod.json` folder is read
//! as a vicerpf mod, and loose `data/stream/` files as vise-vfs stream files. What is left is loose
//! files at game paths (`data/<mount>/<path>`), which only vicerpf's loader serves: set aside, each
//! named in the report.

use std::path::{Path, PathBuf};

use super::ReadError;
use super::names::lower_name;
use super::vicerpf_mods::manifest_text;
use super::walk::files_under;
use crate::files::Files;
use crate::model::{Pack, PackError, Skipped, SkippedFile};
use crate::read::formats::vicemod;

/// The package's manifest, on top of it.
pub(super) const MANIFEST: &str = "vicemod.json";
/// The package's game data folder.
const DATA: &str = "data";
/// The folder of `data/` with streamed files by name.
const STREAM: &str = "stream";
/// A vicerpf mod folder's manifest: `data/` is one when it has it.
const VICERPF: &str = "vicerpf-mod.json";

/// Reads the package's `vicemod.json` at `f`: an error for the pack when it does not read as the
/// installer requires.
pub(super) fn read_package(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let read = manifest_text(fs, f).and_then(|t| vicemod::manifest(&t).map_err(ReadError::ViceMod));
    if let Err(e) = read {
        pack.errors.push(PackError::unread(f, e));
    }
}

/// The loose files at game paths of each package among `files` that no component took: set aside
/// ([`Skipped::MountedFile`]). Run after every other reader.
pub(super) fn set_aside_mounted(fs: &dyn Files, pack: &mut Pack, files: &[PathBuf]) {
    let packages = files
        .iter()
        .filter(|f| lower_name(f) == MANIFEST)
        .filter_map(|f| f.parent());
    let mut left = Vec::new();
    for dir in packages {
        let data = dir.join(DATA);
        if fs.is_file(&data.join(VICERPF)) {
            continue;
        }
        let stream = data.join(STREAM);
        left.extend(
            files_under(fs, &data)
                .into_iter()
                .filter(|f| !f.starts_with(&stream) && !taken(pack, f)),
        );
    }
    pack.skipped
        .extend(left.into_iter().map(|path| SkippedFile {
            path,
            why: Skipped::MountedFile,
        }));
}

/// Whether a component of `pack` takes `f`, or it is set aside already.
fn taken(pack: &Pack, f: &Path) -> bool {
    pack.components.iter().any(|c| f.starts_with(&c.path))
        || pack.skipped.iter().any(|s| s.path == f)
}
