//! A path's file name and extension, lowercased, as the layouts are recognised by, and the names
//! of the models and folders the components are labelled with.

use std::path::Path;

use super::walk::part_name;
use crate::model::Pack;
use autoport_ir::game;

pub(super) fn lower_name(p: &Path) -> String {
    p.file_name()
        .map_or_default(|n| n.to_string_lossy().to_lowercase())
}

/// Whether `f` is the file `name` (lowercase) in the folder `dir`.
pub(super) fn named_in(f: &Path, (dir, name): (&Path, &str)) -> bool {
    f.parent() == Some(dir) && lower_name(f) == name
}

pub(super) fn ext(p: &Path) -> String {
    p.extension()
        .map_or_default(|e| e.to_string_lossy().to_lowercase())
}

/// `akane_hi.zft` -> `akane`.
pub(super) fn model_stem(p: &Path) -> Option<String> {
    let stem = p.file_stem()?.to_str()?.to_ascii_lowercase();
    let base = stem
        .strip_suffix("_hi")
        .or_else(|| stem.strip_suffix("_mid"))
        .unwrap_or(&stem);
    Some(base.to_owned())
}

pub(super) fn parent_label(f: &Path) -> String {
    f.parent()
        .and_then(Path::file_name)
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

/// A stock model, or a part named after one (`<model>_...`).
pub(super) fn stock_or_part(name: &str) -> bool {
    game::stock::is_stock(name)
        || name
            .match_indices('_')
            .any(|(at, _)| game::stock::is_stock(&name[..at]))
}

/// Folder names that say nothing about the car: loaders' own and generic ones.
const GENERIC_FOLDERS: [&str; 8] = [
    "mods", "stream", "vodka", "files", "fichiers", "pack", "mod", "data",
];

/// The innermost folder inside the pack above `dir` with a telling name (not in
/// [`GENERIC_FOLDERS`]), or the pack's name when there is none (never a folder outside the pack, such as
/// the cache).
pub(super) fn folder_label(pack: &Pack, dir: &Path) -> String {
    dir.strip_prefix(&pack.root)
        .ok()
        .and_then(|rel| {
            rel.components()
                .rev()
                .skip(1)
                .map(part_name)
                .find(|n| !GENERIC_FOLDERS.iter().any(|g| n.eq_ignore_ascii_case(g)))
        })
        .unwrap_or_else(|| pack.id.clone())
}
