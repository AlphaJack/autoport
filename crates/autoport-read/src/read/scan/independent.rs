//! PROJECT OASIS's independent install (`desktop/ProfileIndependent.cs`, `IndependentUpload.cs`):
//! its new cars in `mods/stream/vi-workshop-independent/`, with no donor.
//!
//! `addon/` holds each car's models (`<id>.zft`, `_hi`, `_mid`) and its startup records, named by
//! the 32-bit name of `<id>/<kind>` (`vm<name of id>.zmt`: the car's own `vehicleinfo` record;
//! `vg<...>.zmt` its geometry; the `vehicleinfostr`, `hullinfo` and `handlinginfo` under names
//! OASIS makes of theirs). Beside `addon/` are the game's tables the cars grow, shipped whole: the
//! content list (with the startup records' names), `vehiclehandling` and a class sheet
//! (`vehicles_cars_<class>.zmt`); `mods/platform/data/vehiclehandling.zmt` is the same handling
//! table again. The component is that folder; the tables are read as row changes of the game's
//! when the shared tables are made (`read/independent.rs`). FORMATS.md -> "OASIS independent
//! install".

use std::path::{Path, PathBuf};

use super::names::{ext, lower_name, model_stem};
use crate::model::{Component, LooseFile, Pack};
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir::Format;
use autoport_ir::vise;

/// The folder of `mods/stream/` OASIS installs its independent cars in.
pub const FOLDER: &str = "vi-workshop-independent";
/// The folder of the cars' own files, in [`FOLDER`].
pub const ADDON: &str = "addon";
/// What OASIS's badges are wired by (`mods/textures/VI-Workshop/<id>.vibadge`).
pub const BADGE_TABLE: &str = "vibadge";
/// The folder of `mods/` OASIS puts the badges in.
const BADGES: [&str; 2] = ["textures", "VI-Workshop"];
/// The game's audio metadata, as OASIS puts it below `mods/`.
const AUDIO: [&str; 3] = ["audio", "config", "game_common.dat581.rel"];
/// The menus OASIS writes its cars in (`mods/VIWorkshop/addons.tsv`, `id`, key, shown name).
const MENU: [&str; 2] = ["VIWorkshop", "addons.tsv"];
/// The plugins a pack may ship beside its cars that put the game's boot storage on them at
/// runtime (Real Garages VI's `rgvi-loadout`, cut down).
pub const BOOT_PLUGINS: [&str; 1] = ["subaru-boot.asi"];
/// The models of a car, by their suffix.
const MODELS: [&str; 3] = ["", "_hi", "_mid"];

/// The car `id`'s own `vehicleinfo` record in `addon/`: `vm` and the 32-bit name of `id`.
#[must_use]
pub fn record_name(id: &str) -> String {
    vise::changeset::startup_record(id)
}

/// The cars of `addon` among `files`: each `<id>.zft` with its `_hi`, `_mid` and its record.
fn cars(files: &[PathBuf], addon: &Path) -> Vec<String> {
    let names: Vec<String> = (files.iter())
        .filter(|f| f.parent() == Some(addon))
        .map(|f| lower_name(f))
        .collect();
    let mut out: Vec<String> = (files.iter())
        .filter(|f| f.parent() == Some(addon) && ext(f) == "zft")
        .filter_map(|f| model_stem(f))
        .filter(|id| {
            MODELS
                .iter()
                .all(|s| names.contains(&format!("{id}{s}.zft")))
                && names.contains(&record_name(id))
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The menu's shown name of `id`, when it lists it.
fn shown(fs: &dyn Files, mods: &Path, id: &str) -> Option<String> {
    let text = fs.read_string(&below(mods, &MENU)).ok()?;
    text.lines().find_map(|l| {
        let mut cells = l.split('\t');
        if cells.next()? != id {
            return None;
        }
        cells.nth(1).map(str::to_owned)
    })
}

/// `dir`'s path `rel`, one component each.
fn below(dir: &Path, rel: &[&str]) -> PathBuf {
    rel.iter().fold(dir.to_path_buf(), |p, c| p.join(c))
}

/// `mods`'s file at `rel` (one component each), when the pack has it.
fn file_at(fs: &dyn Files, mods: &Path, rel: &[&str]) -> Option<PathBuf> {
    let f = below(mods, rel);
    fs.is_file(&f).then_some(f)
}

/// A `stream` folder that holds OASIS's independent install, read as one component per car of
/// its `addon/`; whether it did, and then nothing else of that `stream` folder is read.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, stream: &Path) -> bool {
    let dir = stream.join(FOLDER);
    if !fs.is_dir(&dir) {
        return false;
    }
    let files = files_under(fs, &dir);
    let cars = cars(&files, &dir.join(ADDON));
    if cars.is_empty() {
        return false;
    }
    let mods = stream.parent().unwrap_or(stream);
    let audio = file_at(fs, mods, &AUDIO);
    for (i, id) in cars.iter().enumerate() {
        let label = shown(fs, mods, id).unwrap_or_else(|| id.clone());
        let mut c = Component::new(Format::OasisIndependent, dir.clone(), label);
        c.adds.push(id.clone());
        c.notes.push(format!(
            "PROJECT OASIS independent car, no donor: its models and startup records as add-on files, its rows of the game's tables it ships whole read as row changes of the game's ({})",
            record_name(id)
        ));
        // the audio metadata is the pack's, once
        if i == 0
            && let Some(f) = &audio
        {
            c.loose.push(LooseFile {
                path: f.clone(),
                at: Vec::from(AUDIO.map(str::to_owned)),
                len: fs.meta(f).map_or(0, |m| m.len),
            });
        }
        pack.components.push(c);
    }
    true
}

/// Whether `f` is one of OASIS's badges: a `.dgtex` in a folder with a `.vibadge` table, a new
/// texture that only OASIS's own plugin asks the game for (`load/independent.rs` logs them).
pub(super) fn is_badge(fs: &dyn Files, f: &Path) -> bool {
    ext(f) == "dgtex"
        && f.parent().is_some_and(|d| {
            fs.list(d)
                .is_ok_and(|all| all.iter().any(|g| ext(g) == BADGE_TABLE))
        })
}

/// The badge table of OASIS's independent car `c` (`mods/textures/VI-Workshop/<id>.vibadge`), and
/// the `.dgtex` beside it, when the pack ships them.
#[doc(hidden)]
#[must_use]
pub fn badges(fs: &dyn Files, c: &Component) -> Option<(PathBuf, usize)> {
    let id = c.adds.first()?;
    let mods = c.path.ancestors().nth(MODS_UP - 1)?;
    let table = below(mods, &BADGES).join(format!("{id}.{BADGE_TABLE}"));
    if c.format != Format::OasisIndependent || !fs.is_file(&table) {
        return None;
    }
    let dir = table.parent()?;
    let textures = fs
        .list(dir)
        .map_or(0, |all| all.iter().filter(|f| ext(f) == "dgtex").count());
    Some((table, textures))
}

/// The plugin of the pack of OASIS's independent car `c` that puts the game's boot storage on
/// it ([`BOOT_PLUGINS`]), when the pack ships one: in `plugins/` beside its `mods/`.
#[doc(hidden)]
#[must_use]
pub fn boot_plugin(fs: &dyn Files, c: &Component) -> Option<PathBuf> {
    if c.format != Format::OasisIndependent {
        return None;
    }
    // `<root>/mods/stream/vi-workshop-independent`
    let root = c.path.ancestors().nth(MODS_UP)?;
    let plugins = root.join("plugins");
    BOOT_PLUGINS
        .iter()
        .map(|p| plugins.join(p))
        .find(|p| fs.is_file(p))
}

/// How far the folder holding `mods/` is above the component's folder.
const MODS_UP: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Skipped;
    use autoport_ir::files::Memory;

    /// The files of an independent install of `car` below `root`, as OASIS lays it out.
    fn install(host: &Memory, root: &Path, car: &str) {
        let mods = root.join("mods");
        let addon = mods.join("stream").join(FOLDER).join(ADDON);
        for s in MODELS {
            host.put(&addon.join(format!("{car}{s}.zft")), b"RSC8....".as_slice());
        }
        for f in [record_name(car), "vsfswk0n1.zmt".to_owned()] {
            host.put(&addon.join(f), b"RSC8....".as_slice());
        }
        let tables = mods.join("stream").join(FOLDER);
        for t in [
            "vehiclecontent.zmt",
            "vehiclehandling.zmt",
            "vehicles_cars_coupe.zmt",
        ] {
            host.put(&tables.join(t), b"PSIN....".as_slice());
        }
        host.put(&below(&mods, &AUDIO), b"rel".as_slice());
        host.put(
            &below(&mods, &MENU),
            format!("{car}\t977cf7f786198579\tMy Car 2005\n").into_bytes(),
        );
        let badges = below(&mods, &BADGES);
        host.put(
            &badges.join(format!("{car}.{BADGE_TABLE}")),
            b"t".as_slice(),
        );
        host.put(&badges.join("ffffdb3db88137b9.dgtex"), [0u8; 8].as_slice());
        host.put(&badges.join("ffffef0ab7c5d4f5.dgtex"), [0u8; 8].as_slice());
        host.put(
            &root.join("plugins").join(BOOT_PLUGINS[0]),
            b"MZ".as_slice(),
        );
        host.put(
            &root.join("scripts").join("mycar.luau"),
            b"local x = 1".as_slice(),
        );
    }

    /// One component per car, no donor, named as the menu shows it, with the pack's audio metadata
    /// as a whole file; the badges are no textures of their own, the script is the pack's.
    #[test]
    fn an_independent_install_is_one_new_car_with_no_donor() {
        let host = Memory::new();
        let root = Path::new("wrx").join("files");
        install(&host, &root, "vi_mycar");
        let pack = super::super::scan(&host, "wrx", Path::new("wrx"));
        let cars: Vec<&Component> = (pack.components.iter())
            .filter(|c| c.format == Format::OasisIndependent)
            .collect();
        assert_eq!(cars.len(), 1, "{:?}", pack.components);
        let c = cars[0];
        assert_eq!(c.adds, ["vi_mycar"]);
        assert_eq!(c.label, "My Car 2005");
        assert!(c.copy.is_none());
        assert!(c.path.ends_with(FOLDER));
        assert_eq!(c.loose.len(), 1);
        assert_eq!(c.loose[0].at, AUDIO);
        assert!(
            pack.components
                .iter()
                .all(|c| !matches!(c.format, Format::ViseTextures | Format::ViseStream)),
            "{:?}",
            pack.components
        );
        assert!(
            (pack.skipped.iter()).any(|s| s.why == Skipped::PackScript),
            "{:?}",
            pack.skipped
        );
        let (table, n) = badges(&host, c).unwrap();
        assert!(table.ends_with(format!("vi_mycar.{BADGE_TABLE}")));
        assert_eq!(n, 2);
        assert!(boot_plugin(&host, c).is_some());
        assert_eq!(record_name("vi_subaru_wrx_sti_custom"), "vm62600516.zmt");
    }

    /// A car without its record is no independent car: the `stream` folder reads as before.
    #[test]
    fn a_car_without_its_record_is_not_one() {
        let host = Memory::new();
        let addon = Path::new("p").join("stream").join(FOLDER).join(ADDON);
        for s in MODELS {
            host.put(&addon.join(format!("other{s}.zft")), b"RSC8....".as_slice());
        }
        let pack = super::super::scan(&host, "p", Path::new("p"));
        assert!(
            (pack.components.iter()).all(|c| c.format != Format::OasisIndependent),
            "{:?}",
            pack.components
        );
    }
}
