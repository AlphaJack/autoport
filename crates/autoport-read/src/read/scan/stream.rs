//! Loose game files: vise-vfs `stream` folders, Czft's `carloader` folders and `car.txt`, Vehicle
//! Forge's add-ons, and the files no other component took.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::names::{
    ext, folder_label, lower_name, model_stem, named_in, parent_label, stock_or_part,
};
use super::walk::{Below as _, is_resource, is_v_resource};
use super::{COPY, CarTxt};
use crate::model::{CarCopy, Component, CopySource, Pack, Refusal, StagedCopy, Support};
use crate::read::forge::workshop;
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir;
use autoport_ir::ir::{Aspect, Aspects, Format};
use autoport_ir::vise;
use autoport_ir::vise::model_len;

/// Why a `stream` folder's new cars wait: no catalogue rows of its own, and no stock car to copy.
pub(super) const NO_DONOR: &str =
    "new cars with no catalogue rows, and nothing names a stock car to copy them from";

pub(super) fn read_czft_car_txt(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Ok(text) = fs.read_string(f) else {
        return;
    };
    let get = |k: &str| CarTxt(&text).get(k);
    let Some(donor) = get("donor") else { return };
    let dir = f.parent().unwrap_or(f);
    let car = parent_label(f);
    let mut c = Component::new(
        Format::CzftAddon,
        dir.to_path_buf(),
        get("title").unwrap_or(&car).to_owned(),
    );
    c.adds.push(car.to_ascii_lowercase());
    c.notes.push(format!("cloned from {donor}"));
    c.copy = Some(CarCopy {
        name: car.to_ascii_lowercase(),
        shown: get("title").unwrap_or(&car).to_owned(),
        donor: Some(donor.to_ascii_lowercase()),
        source: CopySource::Models,
    });
    c.support = Support::Planned(COPY);
    pack.components.push(c);
}

/// What of the stock cars they replace files by name change: their models when each file is of a
/// model ([`model_len`]: models, their textures and sidecars); everything when one is of another
/// kind (a table, a sound bank) or there are none.
pub(super) fn changes_of(files: &[PathBuf]) -> Aspects {
    let models = files.iter().all(|f| {
        f.file_name()
            .is_some_and(|n| model_len(&n.to_string_lossy()).is_some())
    });
    if models && !files.is_empty() {
        Aspects::of(Aspect::Models)
    } else {
        Aspects::ALL
    }
}

/// The folder of the files Vehicle Workshop generates for all its cars (`package/install.rs`):
/// its whole catalogue, scripts and wrap textures, beside `vehicles/`.
const WORKSHOP_GENERATED: &str = "rvr_generated";

/// Files no other component took: `.dgtex` textures by folder, and folders of resources named after
/// stock models (an installer would copy them to vise-vfs' `stream`).
pub(super) fn read_loose(
    fs: &dyn Files,
    pack: &mut Pack,
    files: &[PathBuf],
    s21_dirs: &BTreeSet<PathBuf>,
) {
    let taken = |f: &Path, pack: &Pack| {
        s21_dirs.iter().any(|d| f.starts_with(d))
            || pack
                .components
                .iter()
                .any(|c| fs.is_dir(&c.path) && f.starts_with(&c.path))
    };
    let mut textures: BTreeMap<PathBuf, usize> = BTreeMap::new();
    let mut models: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for f in files {
        if taken(f, pack) {
            continue;
        }
        let Some(dir) = f.parent() else { continue };
        match ext(f).as_str() {
            "dgtex" if super::independent::is_badge(fs, f) => {}
            // a Vehicle Workshop package's wrap livery, left out with its car (`read/forge/workshop.rs`)
            "dgtex" if lower_name(dir) == WORKSHOP_GENERATED => {}
            "dgtex" => *textures.entry(dir.to_path_buf()).or_default() += 1,
            "zft" if is_resource(fs, f) => {
                if let Some(m) = model_stem(f).filter(|m| stock_or_part(m)) {
                    models.entry(dir.to_path_buf()).or_default().insert(m);
                }
            }
            _ => {}
        }
    }
    for (dir, names) in models {
        let mut c = Component::new(
            Format::LooseModels,
            dir.clone(),
            folder_label(pack, &dir.join("x")),
        );
        c.replaces = names.into_iter().collect();
        // only its models are staged (`plan::assets`)
        c.changes = Aspects::of(Aspect::Models);
        c.notes
            .push("handed to VISE as files by name (needs VISE)".into());
        pack.components.push(c);
    }
    for (dir, n) in textures {
        let mut c = Component::new(
            Format::ViseTextures,
            dir.clone(),
            folder_label(pack, &dir.join("x")),
        );
        c.notes.push(format!(
            "{n} .dgtex texture file(s), handed to vise-textures (needs VISE)"
        ));
        pack.components.push(c);
    }
}

/// vise-vfs `stream` folder: files replace the game's by name; `addon` folders add new ones. Its
/// pack's plugin may put files in it at start from a copy (`staged`, [`super::staged`]): read as
/// its own.
pub(super) fn read_stream(
    fs: &dyn Files,
    pack: &mut Pack,
    stream: &Path,
    staged: Option<StagedCopy>,
) {
    let mut replaces = BTreeSet::new();
    let mut adds = BTreeSet::new();
    let files = files_under(fs, stream);
    // Only RSC8 resources are the game's; a `stream` folder of V ones (a FiveM resource's
    // `.yft`/`.ytd`, RSC7) and none of the game's has nothing vise-vfs could serve.
    if !files.iter().any(|f| is_resource(fs, f)) && files.iter().any(|f| is_v_resource(fs, f)) {
        let label = folder_label(pack, stream);
        let mut c = Component::new(Format::ViseStream, stream.to_path_buf(), label);
        c.support = Support::Refused(Refusal::VResources);
        pack.components.push(c);
        return;
    }
    // a whole vehicle catalogue with the pack's cars in it (the V Cars packs)
    let register = ir::vise::REGISTER_FILE;
    let catalogue = files.iter().any(|f| lower_name(f) == register)
        || staged
            .as_ref()
            .is_some_and(|s| super::staged::holds(fs, s, register));
    for f in &files {
        if ext(f) != "zft" {
            continue;
        }
        let Some(m) = model_stem(f) else { continue };
        // A name the game does not have is a new car, wherever the file sits; `<stock model>_...`
        // is one of that car's parts (`granger_sign_mesh_police_body`), replaced by name.
        if f.has_part(stream, "addon") || !stock_or_part(&m) {
            adds.insert(m);
        } else {
            replaces.insert(m);
        }
    }
    if replaces.is_empty()
        && let Some(forged) = read_forge(fs, stream, &adds)
    {
        pack.components.extend(forged);
        return;
    }
    if replaces.is_empty()
        && !catalogue
        && let Some(sets) = read_sets(fs, &files, &adds)
    {
        pack.components.extend(sets);
        return;
    }
    let label = folder_label(pack, stream);
    let mut c = Component::new(Format::ViseStream, stream.to_path_buf(), label);
    c.replaces = replaces.into_iter().collect();
    c.adds = new_cars(&adds);
    // what its plugin puts in place at start is not told apart
    c.changes = if staged.is_some() {
        Aspects::ALL
    } else {
        changes_of(&files)
    };
    // Replacements by name need nothing but vise-vfs; new cars also need catalogue entries: from
    // the catalogue the pack ships (`package.rs`). Else nothing here names a stock car to copy
    // them from (no package file, no complete set with its `vehicleinfostr`: `read_forge`,
    // `read_sets`), so they wait.
    c.support = if c.adds.is_empty() || catalogue {
        Support::Ready
    } else {
        Support::Planned(NO_DONOR)
    };
    note_adds(fs, stream, &mut c, catalogue);
    if let Some(s) = &staged {
        c.notes.push(format!(
            "{}: its plugin's copy of the pack's shared files, read in their place (of the kept packs' copies, the highest numbered)",
            s.files.strip_prefix(&pack.root).unwrap_or(&s.files).display()
        ));
    }
    c.staged = staged;
    pack.components.push(c);
}

/// What the component `c` of the `stream` folder notes of its new cars: the startup declarations
/// they would take, and the rows of the vehicle catalogue the pack ships (`catalogue`).
fn note_adds(fs: &dyn Files, stream: &Path, c: &mut Component, catalogue: bool) {
    let register = ir::vise::REGISTER_FILE;
    if c.adds.is_empty() {
        c.notes
            .push("handed to VISE as files by name (needs VISE)".into());
    } else {
        // What the startup declarations would take of it (`changeset.rs`).
        let files: Vec<_> = files_under(fs, stream)
            .into_iter()
            .filter_map(|f| {
                let rel = f.strip_prefix(stream).ok()?.to_string_lossy().into_owned();
                Some(vise::Staged {
                    src: f,
                    rel,
                    pack: None,
                })
            })
            .collect();
        let d = vise::changeset::declare(&files, "");
        if !d.vehicles.is_empty() {
            c.notes.push(format!(
                "complete add-on sets, startup declarations ready: {}",
                d.vehicles.join(", ")
            ));
        }
        c.notes.extend(d.parts_line());
        c.notes.extend(d.refused);
        if catalogue {
            c.notes.push(format!(
                "new cars: their rows from the {register} it ships, merged by vise-vfs at its start"
            ));
        }
    }
}

/// The new models `adds` that are cars: `<new car>_...` is one of that car's parts (the V Cars
/// packs' tuning parts, `entityxf_gta5_ent_spoil`), streamed with it but no car of its own.
fn new_cars(adds: &BTreeSet<String>) -> Vec<String> {
    adds.iter()
        .filter(|m| {
            !adds.iter().any(|car| {
                m.strip_prefix(car.as_str())
                    .is_some_and(|rest| rest.starts_with('_'))
            })
        })
        .cloned()
        .collect()
}

/// Vehicle Forge's package file, next to a car's `addon/` folder.
pub(super) const FORGE_PACKAGE: &str = "rvr-package.ini";

/// A `stream` folder whose new cars `adds` are all Vehicle Forge add-ons with a `template`: one car
/// copy of the template per car, with the car's own models over it.
fn read_forge(fs: &dyn Files, stream: &Path, adds: &BTreeSet<String>) -> Option<Vec<Component>> {
    let mut out = Vec::new();
    for f in files_under(fs, stream) {
        if lower_name(&f) != FORGE_PACKAGE {
            continue;
        }
        let text = fs.read_string(&f).ok()?;
        let (name, template) = forge_package(&text)?;
        let dir = f.parent()?;
        let addon = dir.join("addon");
        let at = if fs.is_dir(&addon) {
            addon
        } else {
            dir.to_path_buf()
        };
        let mut c = Component::new(Format::ViseStream, at, name.clone());
        c.adds.push(name.clone());
        if workshop::is_workshop(&text) {
            let read = workshop::read(fs, dir, &name, workshop::Ini(&text));
            c.notes.push(format!(
                "Vehicle Workshop package, cloned from its template {template}: its own models, wheels and handling values over the copy"
            ));
            c.notes.extend(read.notes);
            c.forge = Some(read.edits);
            c.workshop = Some(read.workshop);
        } else {
            c.notes.push(format!(
                "Vehicle Forge add-on, cloned from its template {template}: its own models and data files over the copy"
            ));
        }
        c.copy = Some(CarCopy {
            shown: name.clone(),
            name,
            donor: Some(template),
            source: CopySource::Models,
        });
        c.support = Support::Planned(COPY);
        out.push(c);
    }
    let covered: BTreeSet<&str> = out.iter().flat_map(Component::add_names).collect();
    (!out.is_empty() && covered.into_iter().eq(adds.iter().map(String::as_str))).then_some(out)
}

/// What ends a loose add-on set's own `vehicleinfostr`, by which its donor is found at build
/// (`write/oasis.rs` `nearest`).
pub const SET_SHEET: &str = "_vehicleinfostr.zmt";
/// The models of a complete add-on set, by their suffix.
const SET_MODELS: [&str; 3] = ["", "_hi", "_mid"];

/// A `stream` folder (its `files`) whose new cars `adds` are each a complete add-on set and that
/// nothing declares (Vehicle Forge's layout without its package file: the Mercedes A45 S, the Ford
/// Mustang GT3): `<car>.zft`, `_hi`, `_mid` and `<car>_vehicleinfostr.zmt` in one folder. One car
/// copy per car, its donor found at build from that file.
fn read_sets(fs: &dyn Files, files: &[PathBuf], adds: &BTreeSet<String>) -> Option<Vec<Component>> {
    let in_dir = |dir: &Path, name: &str| files.iter().any(|f| named_in(f, (dir, name)));
    let cars = new_cars(adds);
    cars.iter()
        .map(|car| {
            let sheet = format!("{car}{SET_SHEET}");
            let dir = files
                .iter()
                .find(|f| lower_name(f) == sheet && is_resource(fs, f))?
                .parent()?;
            if !SET_MODELS.iter().all(|s| in_dir(dir, &format!("{car}{s}.zft"))) {
                return None;
            }
            let mut c = Component::new(Format::ViseStream, dir.to_path_buf(), car.clone());
            c.adds.push(car.clone());
            c.notes.push(format!(
                "add-on set with no declaration: its models and {sheet} over a car copy of the stock car that file was made from"
            ));
            let others = files
                .iter()
                .filter(|f| f.parent() == Some(dir))
                .filter(|f| !cars.iter().any(|other| SetOf(other).has(&lower_name(f))))
                .count();
            if others > 0 {
                c.notes.push(format!(
                    "{others} other file(s) beside the set, no part of a car: its props (a .ztyp and the .zdr files beside it) go in the VISE package with the pack's own scripts, the rest is left out"
                ));
            }
            c.copy = Some(CarCopy {
                name: car.clone(),
                shown: car.clone(),
                donor: None,
                source: CopySource::Models,
            });
            c.support = Support::Planned(COPY);
            Some(c)
        })
        .collect::<Option<Vec<_>>>()
        .filter(|sets| !sets.is_empty())
}

/// The set of a car: its name, lowercase.
#[derive(Clone, Copy)]
struct SetOf<'a>(&'a str);

impl SetOf<'_> {
    /// Whether `name` (lowercase) is a file car copy takes of the set: a model of it
    /// ([`SET_MODELS`]), its texture dictionary or one of its `.zmt` data files.
    fn has(self, name: &str) -> bool {
        let Some(rest) = name.strip_prefix(self.0) else {
            return false;
        };
        let zmt = Path::new(rest)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("zmt"));
        SET_MODELS.iter().any(|s| rest == format!("{s}.zft"))
            || rest == ".ztd"
            || (rest.starts_with('_') && zmt)
    }
}

/// `name` and `template` of an `rvr-package.ini`'s `[package]`, in lower case.
pub(super) fn forge_package(text: &str) -> Option<(String, String)> {
    let mut section = "";
    let (mut name, mut template) = (None, None);
    for l in text.lines().map(str::trim) {
        if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s;
        } else if section == "package"
            && let Some((k, v)) = l.split_once('=')
        {
            let v = Some(v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty());
            match k.trim() {
                "name" => name = v,
                "template" => template = v,
                _ => {}
            }
        }
    }
    name.zip(template)
}

/// The kinds of file Czft's loader serves from `mods/carloader/` in place of the game's entry of
/// the same name and kind (`loader/src/lib.rs`, `EXTENSIONS`), but whole archives (`.rpf`): models,
/// texture dictionaries and data tables (the Impala 1967's `vehicles_cars_muscle.zmt`, a class
/// sheet). vise-vfs takes each from a `stream` folder the same way.
const CARLOADER_KINDS: [&str; 18] = [
    "zmf", "zdr", "zft", "zdd", "ztd", "zbn", "zbd", "zpd", "zbs", "zsd", "zmt", "zsc", "zcs",
    "zdatb", "zbdr", "zbdd", "zbft", "zvert",
];

/// What starts the name of the tables Czft made on the player's machine, merged with another mod's
/// (`with-<table>.zmt`): its own bookkeeping, no game entry.
const CARLOADER_MERGED: &str = "with-";

/// Whether Czft's loader serves the file `f` of a `carloader` folder by name (`CARLOADER_KINDS`),
/// as a game entry (not its bookkeeping, `CARLOADER_MERGED`).
#[must_use]
pub fn carloader_serves(f: &Path) -> bool {
    let e = ext(f);
    CARLOADER_KINDS.contains(&e.as_str()) && !lower_name(f).starts_with(CARLOADER_MERGED)
}

pub(super) fn read_carloader(fs: &dyn Files, pack: &mut Pack, dir: &Path) {
    let mut replaces = BTreeSet::new();
    let mut others = BTreeSet::new();
    let mut textures = false;
    for f in files_under(fs, dir) {
        if f.has_part(dir, "new") {
            continue;
        }
        match ext(&f).as_str() {
            "zft" => replaces.extend(model_stem(&f)),
            "ctex" => textures = true,
            _ if carloader_serves(&f) => {
                others.insert(lower_name(&f));
            }
            _ => {}
        }
    }
    let others_note = (!others.is_empty()).then(|| {
        format!(
            "{} other game file(s) Czft serves by name, handed to VISE whole in place of the game's: {} (another pack's copy of the same entry loads instead when it comes first)",
            others.len(),
            others.into_iter().collect::<Vec<_>>().join(", ")
        )
    });
    if replaces.is_empty() {
        // `.ctex` alone (the Bugatti's s21 car draws with a Czft carrier texture): converted once
        // that car is built (`from_game::build_car_textures`), not on its own, where it would
        // only change the stock livery it takes over
        if textures {
            let mut c =
                Component::new(Format::CzftReplace, dir.to_path_buf(), "carloader textures");
            c.notes
                .push("Czft .ctex textures with no model of their own".into());
            c.notes.extend(others_note);
            c.support = Support::Planned("textures for the pack's new car: converted with it");
            pack.components.push(c);
        } else if let Some(note) = others_note {
            let mut c = Component::new(Format::CzftReplace, dir.to_path_buf(), "carloader");
            c.notes.push(note);
            c.support = Support::Ready;
            pack.components.push(c);
        }
        return;
    }
    let mut c = Component::new(Format::CzftReplace, dir.to_path_buf(), "carloader");
    c.replaces = replaces.into_iter().collect();
    if others_note.is_none() {
        c.changes = Aspects::of(Aspect::Models);
    }
    c.notes.extend(others_note);
    // The models are loose files by name, as vise-vfs takes them. A `.ctex` holds texture pieces by
    // their place in the game's texture pools; vise-textures wants the pool's path and record, which
    // only the pool itself gives.
    c.support = if textures {
        Support::Planned("its .ctex textures need the game's texture pools to convert")
    } else {
        c.notes
            .push("handed to VISE as files by name (needs VISE)".into());
        Support::Ready
    };
    pack.components.push(c);
}
