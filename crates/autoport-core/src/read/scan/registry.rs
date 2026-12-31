//! A Vehicle Forge package's prepared install (the Lamborghini Revuelto add-on C41): beside the
//! package (`package/rvr-package.ini` and its `addon/`), `registry/<variant>/mods/` holds what its
//! installer copies into the game's `mods/` folder, one variant per set of the author's cars
//! installed with it (`revuelto-only`, `with-g9`).
//!
//! The car is read from its package ([`super::stream`]); of the registry, the audio metadata
//! (`audio/config/<name>.dat<n>.rel`, whole) of the first variant by name is served as it is: it
//! gives the car its engine sound by its model's name. The rest (the catalogue and handling with the
//! car's rows, which the car copy builds itself, and the other variants) is set aside. FORMATS.md ->
//! "Vehicle Forge".

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::names::{ext, lower_name};
use super::walk::{Below as _, part_name};
use crate::model::{Component, LooseFile};

/// The folder of the prepared install, beside the package's folder.
const REGISTRY: &str = "registry";
/// Each variant's folder standing for the game's `mods/` (vise-vfs's loose mount).
const MOUNT: &str = "mods";
/// The audio metadata's folders below the mount, and its files' extension.
const AUDIO: [&str; 2] = ["audio", "config"];
const AUDIO_EXT: &str = "rel";
/// The folder of a package's models, beside its `rvr-package.ini`.
const ADDON: &str = "addon";

/// The folders of the Vehicle Forge packages among `files` that lie outside any `stream` folder
/// (below `root`), with their models in `addon/`: read as `stream` folders of their own.
pub(super) fn packages(root: &Path, files: &[PathBuf]) -> BTreeSet<PathBuf> {
    let has_addon = |dir: &Path| {
        let addon = dir.join(ADDON);
        files.iter().any(|f| f.starts_with(&addon))
    };
    files
        .iter()
        .filter(|f| lower_name(f) == super::stream::FORGE_PACKAGE)
        .filter(|f| !f.has_part(root, "stream"))
        .filter_map(|f| f.parent())
        .filter(|d| has_addon(d))
        .map(Path::to_path_buf)
        .collect()
}

/// The prepared install beside one of the `packages`: its folder and the variant read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Registry {
    dir: PathBuf,
    variant: String,
    /// How many variants it has.
    pub(super) variants: usize,
}

/// Where a file of the registry goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Place {
    /// Served whole, by its path below the mount.
    Loose(Vec<String>),
    /// Set aside.
    Prepared,
}

/// A file's path below `dir`, a component each.
fn parts(f: &Path, dir: &Path) -> Option<Vec<String>> {
    let rel = f.strip_prefix(dir).ok()?;
    Some(rel.components().map(part_name).collect())
}

impl Registry {
    /// The registry beside one of `packages`, among `files`: the variant read is the first by name
    /// of those with a `mods/` folder.
    pub(super) fn of(files: &[PathBuf], packages: &BTreeSet<PathBuf>) -> Option<Self> {
        let dirs: BTreeSet<PathBuf> = (packages.iter())
            .filter_map(|p| Some(p.parent()?.join(REGISTRY)))
            .collect();
        let (dir, variants) = dirs.into_iter().find_map(|dir| {
            let variants: BTreeSet<String> = (files.iter())
                .filter_map(|f| parts(f, &dir))
                .filter(|p| p.len() > 2 && p[1].eq_ignore_ascii_case(MOUNT))
                .map(|p| p[0].clone())
                .collect();
            (!variants.is_empty()).then_some((dir, variants))
        })?;
        Some(Self {
            dir,
            variant: variants.first()?.clone(),
            variants: variants.len(),
        })
    }

    /// Where the file `f` goes, when it is in the registry.
    pub(super) fn place(&self, f: &Path) -> Option<Place> {
        let p = parts(f, &self.dir)?;
        let at = match p.as_slice() {
            [variant, mount, at @ ..]
                if *variant == self.variant && mount.eq_ignore_ascii_case(MOUNT) =>
            {
                at
            }
            _ => return Some(Place::Prepared),
        };
        let audio = at.len() == AUDIO.len() + 1
            && at.iter().zip(AUDIO).all(|(a, b)| a.eq_ignore_ascii_case(b))
            && ext(f) == AUDIO_EXT;
        Some(if audio {
            Place::Loose(at.to_vec())
        } else {
            Place::Prepared
        })
    }

    /// Gives the files `loose` to the first car read from one of `packages` among `components`,
    /// with a note.
    pub(super) fn attach(
        &self,
        components: &mut [Component],
        packages: &BTreeSet<PathBuf>,
        loose: Vec<LooseFile>,
    ) {
        if loose.is_empty() {
            return;
        }
        let Some(c) = (components.iter_mut())
            .find(|c| c.copy.is_some() && packages.iter().any(|p| c.path.starts_with(p)))
        else {
            return;
        };
        let names: Vec<String> = loose.iter().map(|l| l.at.join("/")).collect();
        let others = self.variants.saturating_sub(1);
        c.notes.push(format!(
            "{}: its installer's {}, served whole (the car's engine sound by its model's name); its prepared catalogue and handling and {others} other variant(s) left out",
            self.variant,
            names.join(", ")
        ));
        c.loose = loose;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|n| Path::new("r").join(n)).collect()
    }

    #[test]
    fn a_package_outside_stream_with_its_registry() {
        let fs = files(&[
            "package/rvr-package.ini",
            "package/addon/car.zft",
            "registry/with-g9/mods/audio/config/game_common.dat581.rel",
            "registry/only/mods/audio/config/game_common.dat581.rel",
            "registry/only/mods/platform/data/vehiclehandling.zmt",
            "registry/only/mods/stream/gen/lights_and_vehicleinfo.zmt",
            "registry/notes.txt",
            "stream/other/rvr-package.ini",
            "stream/other/addon/x.zft",
        ]);
        let found = packages(Path::new("r"), &fs);
        assert_eq!(
            found.iter().collect::<Vec<_>>(),
            [&Path::new("r").join("package")]
        );
        let reg = Registry::of(&fs, &found).unwrap();
        assert_eq!((reg.variant.as_str(), reg.variants), ("only", 2));
        let place = |n: &str| reg.place(&Path::new("r").join(n));
        assert_eq!(
            place("registry/only/mods/audio/config/game_common.dat581.rel"),
            Some(Place::Loose(vec![
                "audio".into(),
                "config".into(),
                "game_common.dat581.rel".into()
            ]))
        );
        for prepared in [
            "registry/with-g9/mods/audio/config/game_common.dat581.rel",
            "registry/only/mods/platform/data/vehiclehandling.zmt",
            "registry/only/mods/stream/gen/lights_and_vehicleinfo.zmt",
            "registry/notes.txt",
        ] {
            assert_eq!(place(prepared), Some(Place::Prepared), "{prepared}");
        }
        assert_eq!(place("package/addon/car.zft"), None);
    }

    #[test]
    fn no_package_no_registry() {
        let fs = files(&[
            "package/rvr-package.ini",
            "registry/only/mods/audio/config/game_common.dat581.rel",
        ]);
        let found = packages(Path::new("r"), &fs);
        assert!(found.is_empty());
        assert_eq!(Registry::of(&fs, &found), None);
    }
}
