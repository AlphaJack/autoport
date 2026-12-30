//! Walks a pack folder: its files, the parts of their paths, and the magic their bytes start with.

use std::path::{self, Path, PathBuf};

use crate::files::Files;

/// Deepest folder level looked at inside a pack.
const MAX_DEPTH: usize = 12;

pub(crate) fn files_under(fs: &dyn Files, root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs.list(&dir) else { continue };
        for e in entries {
            let Ok(m) = fs.meta(&e) else { continue };
            // Autoport's own cache, when a pack folder holds one, is no part of the pack
            if m.dir && depth < MAX_DEPTH && e.file_name() != Some(crate::CACHE_DIR.as_ref()) {
                stack.push((e, depth + 1));
            } else if !m.dir {
                out.push(e);
            }
        }
    }
    out.sort();
    out
}

/// A path below a pack's root.
pub(crate) trait Below {
    /// Whether a folder or file of it below `root` is named `part`, in any case.
    fn has_part(&self, root: &Path, part: &str) -> bool;

    /// The Czft folder it lies in, below `root`: `carloader/`, or `CarsVIMod/cars/` (Czft's
    /// layout under the name `CarsVIMod` moved it to, `src/cars/mod.rs`).
    fn carloader_dir(&self, root: &Path) -> Option<PathBuf>;
}

impl Below for Path {
    fn has_part(&self, root: &Path, part: &str) -> bool {
        self.strip_prefix(root).is_ok_and(|r| names_part(r, part))
    }

    fn carloader_dir(&self, root: &Path) -> Option<PathBuf> {
        let named = |a: &Self, n: &str| a.file_name().is_some_and(|x| x.eq_ignore_ascii_case(n));
        self.ancestors()
            .skip(1)
            .take_while(|a| a.starts_with(root) && *a != root)
            .find(|a| {
                named(a, "carloader")
                    || (named(a, "cars") && a.parent().is_some_and(|p| named(p, "carsvimod")))
            })
            .map(Self::to_path_buf)
    }
}

/// Whether a folder or file of `rel` is named `part`, in any case.
pub(crate) fn names_part(rel: &Path, part: &str) -> bool {
    rel.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case(part))
}

pub(crate) fn part_name(c: path::Component<'_>) -> String {
    c.as_os_str().to_string_lossy().into_owned()
}

/// The folder in `p`'s path named `part` (the nearest one).
pub(super) fn ancestor_named(p: &Path, part: &str) -> Option<PathBuf> {
    p.ancestors()
        .skip(1)
        .find(|a| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part)))
        .map(Path::to_path_buf)
}

pub(super) fn sniff_magic(fs: &dyn Files, f: &Path, magic: &[u8]) -> bool {
    fs.read_at(f, 0, magic.len()).is_ok_and(|b| b == magic)
}

/// Whether `f` is an `RSC8` resource (what vise-vfs streams).
pub(crate) fn is_resource(fs: &dyn Files, f: &Path) -> bool {
    sniff_magic(fs, f, b"RSC8")
}

/// Whether `f` is a V `RSC7` resource (`.yft`, `.ytd`, `.ydr`): not the game's.
pub(crate) fn is_v_resource(fs: &dyn Files, f: &Path) -> bool {
    sniff_magic(fs, f, b"RSC7")
}
