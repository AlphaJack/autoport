//! A pack's shared files staged for its own plugin to put in place at start: the V Cars packs'
//! (1.3) `mods/gta5cars/<NNNN-name>/files/<path>.bin`, `files/` standing for the pack's root.
//!
//! Each pack ships a copy (`plugins/gta5cars-<pack>.asi` copies it over at start); Autoport reads
//! the copy with the highest number of the kept packs ([`StagedCopy::chosen`]) in place of the
//! files it stands for. Its scripts and plugins are set aside as any pack's are. FORMATS.md ->
//! "vise-vfs files".

use std::path::{Path, PathBuf};

use super::names::{ext, lower_name};
use super::walk::{files_under, part_name};
use crate::files::Files;
use crate::model::{Pack, Skipped, StagedCopy};

/// The folder of the copies, and each copy's folder of files.
const COPIES: &str = "gta5cars";
const FILES: &str = "files";
/// What ends the name of each file of a copy.
const SUFFIX: &str = "bin";
/// What ends the number that starts a copy's folder name (`0010-supercars`).
const NUMBER_END: char = '-';
/// The handling table, below the `mods/` mount: its rows go in the shared tables
/// (`write/copies.rs`), not the file whole.
pub(crate) const HANDLING: [&str; 3] = ["platform", "data", "vehiclehandling.zmt"];

/// A copy found in a pack: its `files/` folder and its number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Found {
    files: PathBuf,
    order: u32,
}

fn named(p: &Path, name: &str) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
}

/// The number that starts a copy's folder name.
fn number(folder: &Path) -> Option<u32> {
    let (n, _) = folder.file_name()?.to_str()?.split_once(NUMBER_END)?;
    if !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok()
}

/// The copy the file `f` (below `root`) is in.
pub(super) fn copy_of(root: &Path, f: &Path) -> Option<Found> {
    f.ancestors()
        .skip(1)
        .take_while(|a| a.starts_with(root) && *a != root)
        .find_map(|a| {
            let folder = a.parent()?;
            let order = number(folder)?;
            let copies = folder.parent().is_some_and(|p| named(p, COPIES));
            (named(a, FILES) && copies).then(|| Found {
                files: a.to_path_buf(),
                order,
            })
        })
}

/// A file of a copy: its scripts and plugins set aside, as any pack's are; the rest is read through
/// the copy.
pub(super) fn set_aside(pack: &mut Pack, f: &Path) {
    let why = match ext(&f.with_extension("")).as_str() {
        "luau" => Skipped::Luau,
        "asi" | "dll" => Skipped::WindowsPlugin,
        _ => return,
    };
    super::skip(pack, f, why);
}

/// The copy the pack's plugin would put in place of those among `files` (below `root`): the
/// highest number.
pub(super) fn chosen(root: &Path, files: &[PathBuf]) -> Option<Found> {
    let mut best: Option<Found> = None;
    for c in files.iter().filter_map(|f| copy_of(root, f)) {
        if best.as_ref().is_none_or(|b| c.order > b.order) {
            best = Some(c);
        }
    }
    best
}

/// The copy `copy` for the component folder `dir` (below `root`), when the copy has that folder.
pub(super) fn mirror(fs: &dyn Files, root: &Path, copy: &Found, dir: &Path) -> Option<StagedCopy> {
    let staged = StagedCopy {
        order: copy.order,
        files: copy.files.clone(),
        at: dir.strip_prefix(root).ok()?.to_path_buf(),
    };
    fs.is_dir(&staged.dir()).then_some(staged)
}

/// Whether the copy's component folder holds a file named `name` (with the copy's suffix).
pub(super) fn holds(fs: &dyn Files, staged: &StagedCopy, name: &str) -> bool {
    let name = format!("{name}.{SUFFIX}");
    files_under(fs, &staged.dir())
        .iter()
        .any(|f| lower_name(f) == name)
}

/// The path of the copy's file `f` below its folder `from`, a component each, as the plugin puts
/// it in place: the suffix taken off. `None` for a file without it.
pub(crate) fn placed(from: &Path, f: &Path) -> Option<Vec<String>> {
    if ext(f) != SUFFIX {
        return None;
    }
    let rel = f.with_extension("");
    let rel = rel.strip_prefix(from).ok()?;
    Some(rel.components().map(part_name).collect())
}

/// The handling table of the copy `staged`, as the pack ships it.
#[must_use]
pub(crate) fn handling(staged: &StagedCopy) -> PathBuf {
    let [platform, data, table] = HANDLING;
    staged
        .mount()
        .join(platform)
        .join(data)
        .join(format!("{table}.{SUFFIX}"))
}
