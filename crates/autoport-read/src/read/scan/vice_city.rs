//! Vice City Studio's mods (DVS-code/Vice-City-Studio; Torqsmith builds on it): a vicerpf mod
//! folder (`vicerpf-mod.json` and the game's files at their paths) and the studio's own folders,
//! `vcs/` first (its Lua scripts, buttons and `cars.txt`). Some downloads have no manifest: their
//! folder is found by the studio's own rule (`Library.cs`, `RootOf`) and its files are what the
//! studio's `mod init` lists. The studio's vicerpf (`third_party/vicerpf/VCS-CHANGES.md`) reads
//! more than vicerpf does: `.vcsadd` changes and tags at the end of a file (`VCSVIRT`, `VCSLIKE`,
//! `VCSDEP`). A mod with any of them is refused, as only that vicerpf applies them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::names::{folder_label, lower_name};
use super::vicerpf_mods::read_mod;
use super::walk::part_names;
use crate::model::{Pack, Refusal, Support};
use crate::read::formats::vicerpf::{self, Manifest, STUDIO_FOLDERS};
use autoport_ir::files::{Files, files_under};

/// The extension of the studio's changes of a game file.
const ADDITION: &str = "vcsadd";
/// The tags the studio's vicerpf reads at the end of a file, each 8 bytes and a u64.
const TAGS: [&[u8]; 3] = [b"VCSVIRT\0", b"VCSLIKE\0", b"VCSDEP\0\0"];
/// A tag's length with its u64.
const TAG: usize = 16;
/// The studio's own folder, which marks a mod's folder as `*.rpf` folders do.
const STUDIO: &str = STUDIO_FOLDERS[0];
/// The extension of a folder of the game's archives.
const ARCHIVE: &str = "rpf";
/// Files the system makes in any folder, which `mod init` leaves out.
const SYSTEM_FILES: [&str; 3] = ["thumbs.db", "desktop.ini", ".ds_store"];

/// The first of `files` of the mod folder `dir` made for the studio's own vicerpf, as a path in
/// the folder: a `.vcsadd`, or a file ending in one of its tags.
pub(super) fn addition(fs: &dyn Files, dir: &Path, files: &[PathBuf]) -> Option<String> {
    let tagged = |f: &Path| {
        let len = fs.meta(f).map_or(0, |m| m.len);
        let tag = u64::try_from(TAG).ok()?;
        let at = len.checked_sub(tag)?;
        let tail = fs.read_at(f, at, TAG).ok()?;
        Some(TAGS.iter().any(|t| tail.starts_with(t)))
    };
    files
        .iter()
        .find(|f| {
            f.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(ADDITION))
                || tagged(f.as_path()) == Some(true)
        })
        .map(|f| {
            f.strip_prefix(dir)
                .unwrap_or(f)
                .to_string_lossy()
                .replace('\\', "/")
        })
}

/// The folders below `root` of mods that have no `vicerpf-mod.json`, by the studio's rule: the
/// folder above the first part of a file's path that is a `*.rpf` folder or `vcs`. Files in
/// `read` (folders another reader takes) are left out.
pub(super) fn roots(root: &Path, files: &[PathBuf], read: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    files
        .iter()
        .filter(|f| !read.iter().any(|d| f.starts_with(d)))
        .filter_map(|f| {
            let parts = part_names(f.strip_prefix(root).ok()?);
            let (_, folders) = parts.split_last()?;
            let at = folders.iter().position(|p| {
                p.eq_ignore_ascii_case(STUDIO)
                    || Path::new(p)
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case(ARCHIVE))
            })?;
            Some(
                folders[..at]
                    .iter()
                    .fold(root.to_path_buf(), |d, p| d.join(p)),
            )
        })
        .collect()
}

/// Each of `roots` as a vicerpf mod, its manifest made as the studio's `mod init` makes one: every
/// file in a folder of it but the system's. A folder inside or around another is refused: which
/// files are whose can't be told.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, roots: &BTreeSet<PathBuf>) {
    for dir in roots {
        let files: Vec<String> = files_under(fs, dir)
            .iter()
            .filter_map(|f| {
                let parts = part_names(f.strip_prefix(dir).ok()?);
                let in_folder = parts.len() > 1;
                let system = SYSTEM_FILES.contains(&lower_name(f).as_str());
                (in_folder && !system).then(|| parts.join("/"))
            })
            .collect();
        let m = Manifest {
            name: folder_label(pack, &dir.join(vicerpf::MANIFEST)),
            build: String::new(),
            cars: Vec::new(),
            files,
        };
        let mut c = read_mod(fs, dir, &m);
        c.notes.push(format!(
            "no {}: its {} files found by Vice City Studio's rule",
            vicerpf::MANIFEST,
            m.files.len()
        ));
        let other = (roots.iter()).find(|r| {
            *r != dir && (r.starts_with(dir) || dir.ancestors().any(|a| a == r.as_path()))
        });
        if let Some(other) = other {
            let other = other.strip_prefix(&pack.root).unwrap_or(other);
            c.support = Support::Refused(Refusal::NestedMods(other.to_path_buf()));
        } else if m.files.iter().all(|f| vicerpf::studio_own(f)) {
            c.support = Support::Refused(Refusal::StudioOnly);
        }
        pack.components.push(c);
    }
}
