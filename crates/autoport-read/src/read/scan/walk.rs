//! Walks a pack folder: its files, the parts of their paths, and the magic their bytes start with.

use std::path::{self, Path, PathBuf};

use autoport_ir::files::Files;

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
#[doc(hidden)]
#[must_use]
pub fn names_part(rel: &Path, part: &str) -> bool {
    rel.components()
        .any(|c| c.as_os_str().eq_ignore_ascii_case(part))
}

#[doc(hidden)]
#[must_use]
pub fn part_name(c: path::Component<'_>) -> String {
    c.as_os_str().to_string_lossy().into_owned()
}

/// The path `rel`, a component each.
pub(super) fn part_names(rel: &Path) -> Vec<String> {
    rel.components().map(part_name).collect()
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
#[doc(hidden)]
#[must_use]
pub fn is_resource(fs: &dyn Files, f: &Path) -> bool {
    sniff_magic(fs, f, b"RSC8")
}

/// Whether `f` is a V `RSC7` resource (`.yft`, `.ytd`, `.ydr`): not the game's.
#[doc(hidden)]
#[must_use]
pub fn is_v_resource(fs: &dyn Files, f: &Path) -> bool {
    sniff_magic(fs, f, b"RSC7")
}
