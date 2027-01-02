//! Keystone's mods (dazacode/keystone, `docs/spec/mod-json.md`): `mods/<id>/mod.json` with `"spec":
//! 1`. Only a data mod for vicerpf (`"kind": "data"`, `"framework": {"id": "vicerpf"}`) holds car
//! files: its `entry` names a vicerpf mod, a folder with `vicerpf-mod.json` (read as any vicerpf
//! mod is) or a `.zip` of one (read as a pack of its own, as Keystone's tool hands it to `vicerpf mod
//! install`). Mods the player turned off lie in `mods/.disabled/<id>/`. Scripts, plugins and
//! frameworks are other readers' files.

use std::path::{Path, PathBuf};

use super::generators::json_of;
use super::names::{ext, lower_name};
use crate::model::{Component, Pack, PackError, Refusal, Skipped, SkippedFile, Support};
use crate::read::formats::vicerpf;
use autoport_ir::files::Files;
use autoport_ir::ir::Format;
use autoport_ir::names::KeystoneKey;

/// Keystone's manifest; mod-loader-ext names its own so too.
pub(super) const MANIFEST: &str = "mod.json";
/// The only `spec` Keystone writes.
const SPEC: u64 = 1;
/// The `kind` of a mod of files a framework serves.
const DATA: &str = "data";
/// The framework of a vicerpf data mod.
const VICERPF: &str = "vicerpf";
/// The folder of the mods the player turned off.
pub(super) const DISABLED: &str = ".disabled";

/// Why a Keystone data mod for vicerpf does not read.
#[derive(Debug, thiserror::Error)]
pub(super) enum Error {
    /// Its `entry` is missing, or leaves the mod's folder.
    #[error("mod.json: entry {0:?} is no path in the mod's folder")]
    Entry(String),
    /// Its `entry` is neither a folder with `vicerpf-mod.json` nor a `.zip`.
    #[error("mod.json: entry {0} is no vicerpf package (a folder or .zip with vicerpf-mod.json)")]
    NoPackage(String),
}

/// `f`'s JSON when it is Keystone's (`spec` 1).
pub(super) fn manifest(fs: &dyn Files, f: &Path) -> Option<serde_json::Value> {
    json_of(fs, f, None).filter(|doc| {
        doc.get(KeystoneKey::Spec.as_str())
            .and_then(serde_json::Value::as_u64)
            == Some(SPEC)
    })
}

/// A Keystone `mod.json` at `f`: for a vicerpf data mod, its zipped entry is set aside to be read
/// as a pack of its own, a folder entry is left to the vicerpf reader; an entry that is neither is
/// an error for the pack. One turned off is refused.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let (Some(doc), Some(dir)) = (manifest(fs, f), f.parent()) else {
        return;
    };
    let framework = doc.get(KeystoneKey::Framework.as_str());
    if text(doc.get(KeystoneKey::Kind.as_str())) != Some(DATA)
        || text(framework.and_then(|f| f.get(KeystoneKey::Id.as_str()))) != Some(VICERPF)
    {
        return;
    }
    let entry = text(doc.get(KeystoneKey::Entry.as_str())).unwrap_or_default();
    let Some(at) = inside(dir, entry) else {
        return pack
            .errors
            .push(PackError::unread(f, Error::Entry(entry.to_owned())));
    };
    let zipped = fs.is_file(&at) && ext(&at) == "zip";
    if !zipped && !fs.is_file(&at.join(vicerpf::MANIFEST)) {
        return pack
            .errors
            .push(PackError::unread(f, Error::NoPackage(entry.to_owned())));
    }
    match (zipped, turned_off(dir)) {
        (true, false) => pack.skipped.push(SkippedFile {
            path: at,
            why: Skipped::Wrapped,
        }),
        (true, true) => {
            let id = text(doc.get(KeystoneKey::Id.as_str()))
                .map_or_else(|| lower_name(dir), str::to_owned);
            let mut c = Component::new(Format::Vicerpf, at, id);
            c.support = Support::Refused(Refusal::KeystoneOff);
            pack.components.push(c);
        }
        (false, _) => {}
    }
}

/// `v`'s text, when it is text.
fn text(v: Option<&serde_json::Value>) -> Option<&str> {
    v.and_then(serde_json::Value::as_str)
}

/// `entry` in the mod folder `dir`: `None` when it is empty or leaves the folder (a root, a drive
/// or `..`, with either slash).
fn inside(dir: &Path, entry: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = (entry.split(['/', '\\']))
        .filter(|p| !matches!(*p, "" | "."))
        .collect();
    let plain = !entry.starts_with(['/', '\\'])
        && !parts.is_empty()
        && parts.iter().all(|p| *p != ".." && !p.contains(':'));
    plain.then(|| parts.iter().fold(dir.to_path_buf(), |d, p| d.join(p)))
}

/// Whether the mod folder `dir` lies in Keystone's [`DISABLED`] folder.
fn turned_off(dir: &Path) -> bool {
    dir.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.eq_ignore_ascii_case(DISABLED))
}

/// Refuses each of `pack`'s vicerpf mods whose folder lies in a Keystone mod that is turned off.
pub(super) fn switch_off(fs: &dyn Files, pack: &mut Pack) {
    for c in &mut pack.components {
        let off = (c.path.ancestors())
            .any(|d| turned_off(d) && manifest(fs, &d.join(MANIFEST)).is_some());
        if off && matches!(c.format, Format::Vicerpf | Format::ViseStream) {
            c.support = Support::Refused(Refusal::KeystoneOff);
        }
    }
}
