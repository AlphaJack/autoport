//! Finds what a pack folder holds: walks it once, then recognises each layout by its files.

use std::collections::{BTreeMap, BTreeSet};

use std::io;
use std::path::{Path, PathBuf};

mod deltas;
mod generators;
mod hazey_sound;
pub mod independent;
mod keystone;
mod lncar;
mod loader_ext;
mod names;
mod opensix_packs;
pub mod recipe;
mod registry;
pub mod scripts;
pub mod staged;
mod stream;
mod update;
mod vice_city;
mod vicehook;
mod vicerpf_mods;
mod vise_package;
pub mod walk;

use crate::model::{
    CarCopy, Component, CopySource, LooseFile, Pack, PackError, Refusal, Skipped, SkippedFile,
    Support,
};
use crate::read::formats::opensix_pack::Place;
use crate::read::formats::{
    car_json, dfx2, opensix, patches_txt, ranges, s21, vicemod, vicerpf, vrv1,
};
use crate::read::unpack::Kind::OneFile;
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir::Format;
use autoport_ir::ir::lncar::FILE as LNCAR_FILE;
use autoport_ir::ir::opensix::LIST;
use autoport_ir::ir::s21car::Car;
use autoport_ir::ir::s21car::MODEL_TYPE;
use autoport_ir::names::BikePackKey;
use autoport_ir::text;
use deltas::{read_before_after, read_dat, read_patches, read_xor_delta};
use names::{ext, folder_label, lower_name, model_stem, stock_or_part};
#[doc(hidden)]
pub use recipe::{car_recipe, is_car_recipe, recipe_root, rel_path};
use recipe::{read_car_recipe, recipe_files};
pub use stream::{SET_SHEET, carloader_serves};
use stream::{read_carloader, read_czft_car_txt, read_loose, read_stream};
use vicerpf_mods::{read_build_recipe, read_vicerpf, read_vicerpf_installer};
pub(crate) use walk::Below;
use walk::{ancestor_named, sniff_magic};
pub use walk::{is_resource, is_v_resource, names_part, part_name};

/// Why a pack file that looks like a known layout does not read.
#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("{0}")]
    Unpack(#[from] crate::read::unpack::Error),
    #[error("{0}")]
    Io(#[source] io::Error),
    #[error("no pack.json")]
    NoPackJson,
    #[error("{0}")]
    Json(#[source] serde_json::Error),
    #[error("too big")]
    TooBig,
    #[error("{0}")]
    Vicerpf(#[source] vicerpf::Error),
    /// A ViceHook package's `vicemod.json`.
    #[error("{0}")]
    ViceMod(#[source] vicemod::Error),
    /// An installer's `modifs.zip` has no `liste.txt`.
    #[error("no liste.txt in modifs.zip")]
    NoListe,
    #[error("{0}")]
    CarRecipe(#[source] car_json::Error),
}

/// s21 on/off switches are empty DLLs of about 14 KiB; real plugins are bigger.
const SWITCH_MAX: u64 = 32 << 10;
/// Scripts and readmes bigger than this are not read for the model a pack replaces.
const MAX_SCRIPT: u64 = 1 << 20;
/// The Windows car loaders whose packs Autoport also reads, by file name (lowercase).
pub const VODKA_LOADER: &str = "vodka-carpacks.dll";
pub const S21_LOADER: &str = "s21carloader.dll";
pub const CZFT_LOADER: &str = "carloader.dll";
/// The s21carloader Linux port's loader and builder (PengVIn's `s21carloader/` folder): its cars
/// are s21 cars (`s21carloader/cars/<car>/s21car.json`).
const S21_PORT_LOADER: &str = "libs21carloader.so";
const S21_PORT_BUILDER: &str = "s21build";
/// Loaders packs bundle: never loaded. VISE's own files too, which some packs ship (the Golf R's
/// `ZoomStream`): the player's VISE loads Autoport's package.
const LOADERS: [&str; 13] = [
    VODKA_LOADER,
    "lncarloader.dll",
    "hazeyloader.dll",
    "opensix_lite.dll",
    S21_LOADER,
    CZFT_LOADER,
    "xinput1_4.dll",
    loader_ext::LOADER,
    "vise_core.dll",
    "vise-vfs.asi",
    "vise-textures.asi",
    S21_PORT_LOADER,
    S21_PORT_BUILDER,
];
/// VISE's settings file: a folder holding it is a VISE the pack bundles, whatever its core is named.
const VISE_INI: &str = "vise.ini";

/// Whether `f` is a loader the pack bundles: one of [`LOADERS`], or a plugin in the folder of a
/// bundled VISE (its core renamed, as the Golf R's `ZoomStream.dll`).
fn bundled_loader(fs: &dyn Files, f: &Path) -> bool {
    LOADERS.contains(&lower_name(f).as_str())
        || f.parent().is_some_and(|d| fs.exists(&d.join(VISE_INI)))
}

#[must_use]
pub fn scan(fs: &dyn Files, id: &str, root: &Path) -> Pack {
    scan_with(fs, id, root, &mut crate::read::memo::Verified::default())
}

/// [`scan`], skipping the integrity hashes of files `memo` knows passed before (and noting
/// those that pass now).
#[expect(
    clippy::too_many_lines,
    reason = "one pass over the files, one arm per kind"
)]
pub fn scan_with(
    fs: &dyn Files,
    id: &str,
    root: &Path,
    memo: &mut crate::read::memo::Verified,
) -> Pack {
    let files = files_under(fs, root);
    let mut pack = Pack {
        id: id.to_owned(),
        root: root.to_path_buf(),
        components: Vec::new(),
        skipped: Vec::new(),
        errors: Vec::new(),
    };
    let s21_dirs: BTreeSet<PathBuf> = files
        .iter()
        .filter(|f| lower_name(f) == s21::FILE)
        .filter_map(|f| f.parent())
        .map(Path::to_path_buf)
        .collect();
    // folders a mod reader takes whole
    let mut vicerpf_dirs: BTreeSet<PathBuf> = files
        .iter()
        .filter(|f| lower_name(f) == vicerpf::MANIFEST)
        .filter_map(|f| f.parent())
        .map(Path::to_path_buf)
        .collect();
    let packages = vise_package::dirs(&files);
    let (studio, loader_mods) =
        own_roots(fs, (root, &files), [&s21_dirs, &vicerpf_dirs, &packages]);
    vicerpf_dirs.extend(studio.iter().chain(&loader_mods).cloned());
    // The `patches.txt` of a car recipe list files it builds: read once they are built.
    let recipe_lists: BTreeSet<PathBuf> = files
        .iter()
        .filter(|f| is_car_recipe(f))
        .filter_map(|f| Some(recipe_files(f, &car_recipe(fs, f).ok()?)))
        .flatten()
        .filter(|f| lower_name(f) == patches_txt::LIST)
        .collect();
    let scripts: String = files
        .iter()
        .filter(|f| {
            (matches!(ext(f).as_str(), "ps1" | "py") || lower_name(f) == "readme.txt")
                && fs.meta(f).is_ok_and(|m| m.len < MAX_SCRIPT)
        })
        .filter_map(|f| fs.read_string(f).ok())
        .collect();
    let script_model = ranges::model_from_script(&scripts);
    let switches = lncar::switches(fs, &files);
    let copy = staged::chosen(root, &files);
    let forge = registry::packages(root, &files);
    let prepared = registry::Registry::of(&files, &forge);
    let mut loose = Vec::new();

    for dir in &s21_dirs {
        read_s21(fs, &mut pack, dir);
    }
    // a VISE package's data files are its own, whatever their names
    let unowned: Vec<PathBuf> = (files.iter())
        .filter(|f| !vise_package::owns(&packages, f))
        .cloned()
        .collect();
    read_s21_shared(&mut pack, &unowned, &s21_dirs);

    let mut stream_roots = forge.clone();
    let mut carloaders = BTreeSet::new();
    for f in &files {
        if vise_package::owns(&packages, f) {
            continue;
        }
        match prepared.as_ref().and_then(|r| r.place(f)) {
            Some(registry::Place::Loose(at)) => {
                let len = fs.meta(f).map_or(0, |m| m.len);
                loose.push(LooseFile {
                    path: f.clone(),
                    at,
                    len,
                });
                continue;
            }
            Some(registry::Place::Prepared) => {
                skip(&mut pack, f, Skipped::Prepared);
                continue;
            }
            None => {}
        }
        if f.strip_prefix(root)
            .ok()
            .and_then(staged::copy_of)
            .is_some()
        {
            staged::set_aside(&mut pack, f);
            continue;
        }
        let name = lower_name(f);
        let e = ext(f);
        let in_s21 = s21_dirs.iter().any(|d| f.starts_with(d))
            || vicerpf_dirs.iter().any(|d| f.starts_with(d));
        match (name.as_str(), e.as_str()) {
            (s21::SHARED_JSON, _) if is_shared_grafts(f) => read_s21_grafts(fs, &mut pack, f),
            (patches_txt::LIST, _) if recipe_lists.contains(f) => {}
            (patches_txt::LIST, _) => read_patches(fs, &mut pack, f),
            (car_json::FILE, _) if is_car_recipe(f) => read_car_recipe(fs, &mut pack, f),
            (LIST, _) => read_opensix(fs, &mut pack, f),
            (opensix::LINES, _) if opensix::is_lines(fs, f) => read_opensix(fs, &mut pack, f),
            (_, "dat") if sniff_magic(fs, f, b"MVP1") => read_build_recipe(fs, &mut pack, f),
            (_, "dat") => read_dat(fs, &mut pack, f, script_model.as_deref(), &scripts, memo),
            ("recipe.bin", _) if sniff_magic(fs, f, b"VRV1") => read_recipe(fs, &mut pack, f),
            (vicerpf::MANIFEST, _) => read_vicerpf(fs, &mut pack, f),
            (keystone::MANIFEST, _) => keystone::read(fs, &mut pack, f),
            (generators::SHOWROOM, _) => generators::read_showroom(fs, &mut pack, f),
            (vicehook::MANIFEST, _) => vicehook::read_package(fs, &mut pack, f),
            ("modifs.zip", _) => read_vicerpf_installer(fs, &mut pack, f, &scripts),
            ("car.txt", _) => read_czft_car_txt(fs, &mut pack, f),
            (LNCAR_FILE, _) => lncar::read_lncar(fs, &mut pack, f, switches.as_ref()),
            ("workshop.json", _) => generators::read_oasis(fs, &mut pack, f),
            (generators::FORGE_INSTALLED, _) => generators::read_forge_installed(fs, &mut pack, f),
            (_, "vmpatch") => generators::read_vmpatch(fs, &mut pack, f),
            (generators::OASIS_PROJECT, _) | (_, "oasis") => {
                generators::read_oasis_project(fs, &mut pack, f);
            }
            (generators::FORGE_PROJECT, _) | (_, "vehicle" | "vadd") => {
                generators::read_forge_project(fs, &mut pack, f);
            }
            (_, "ps1" | "py" | "cmd" | "bat" | "exe" | "sh") => {
                skip(&mut pack, f, Skipped::Installer);
            }
            (_, "luau") if scripts::is_pack_script(fs, f, &pack) => {
                skip(&mut pack, f, Skipped::PackScript);
            }
            (_, "luau") => skip(&mut pack, f, Skipped::Luau),
            (_, "lua") => skip(&mut pack, f, Skipped::Lua),
            (_, "bikepack") => read_bikepack(fs, &mut pack, f),
            (_, "o6mod") => opensix_packs::read_package(fs, &mut pack, f),
            (_, "o6veh") => opensix_packs::read_vehicle(fs, &mut pack, Place::file(f)),
            (_, "delta" | "pmdelta") => read_xor_delta(fs, &mut pack, f, &scripts),
            (_, "dll" | "so") if crate::read::unpack::sniff(fs, f) == Some(OneFile) => {
                skip(&mut pack, f, Skipped::Wrapped);
            }
            (_, "dll") if !bundled_loader(fs, f) && read_s21_dll(fs, &mut pack, f) => {}
            (_, "dll" | "asi") => {
                let why = if bundled_loader(fs, f) {
                    Skipped::BundledLoader
                } else if is_switch(fs, f, &s21_dirs) {
                    Skipped::Switch
                } else {
                    Skipped::WindowsPlugin
                };
                skip(&mut pack, f, why);
            }
            (_, "so") | (S21_PORT_BUILDER, "") => {
                let why = if bundled_loader(fs, f) {
                    Skipped::BundledLoader
                } else {
                    Skipped::LinuxPlugin
                };
                skip(&mut pack, f, why);
            }
            _ if !in_s21 && f.has_part(root, "stream") => {
                if let Some(s) = ancestor_named(f, "stream") {
                    stream_roots.insert(s);
                }
            }
            _ if !in_s21 && f.carloader_dir(root).is_some() => {
                carloaders.extend(f.carloader_dir(root));
            }
            _ => {}
        }
    }
    vice_city::read(fs, &mut pack, &studio);
    loader_ext::read(fs, &mut pack, &loader_mods);
    for s in stream_roots {
        if independent::read(fs, &mut pack, &s) {
            continue;
        }
        let staged = copy.as_ref().and_then(|c| staged::mirror(fs, root, c, &s));
        read_stream(fs, &mut pack, &s, staged);
    }
    if let Some(r) = &prepared {
        r.attach(&mut pack.components, &forge, loose);
    }
    update::mark(fs, &mut pack.components, &forge);
    refuse_alternatives(fs, &mut pack);
    for c in carloaders {
        read_carloader(fs, &mut pack, &c);
    }
    read_loose(fs, &mut pack, &unowned, &s21_dirs);
    vise_package::read(fs, &mut pack, &packages);
    vise_package::adopt_streams(&mut pack);
    read_before_after(fs, &mut pack, &files, &scripts);
    vicehook::read_mounted(fs, &mut pack, &files);
    prefer_raw(&mut pack);
    hazey_sound::attach(fs, &mut pack, &files);
    keystone::switch_off(fs, &mut pack);
    if pack.components.is_empty() && pack.errors.is_empty() {
        pack.errors.push(PackError::NoLayout);
    }
    pack
}

/// Folders read whole as mods of a layout with no file the scan finds them by: Vice City Studio
/// mods with no `vicerpf-mod.json` ([`vice_city::roots`], leaving out the folders of `taken`) and
/// mod-loader-ext mods ([`loader_ext::roots`]), in that order.
fn own_roots(
    fs: &dyn Files,
    (root, files): (&Path, &[PathBuf]),
    taken: [&BTreeSet<PathBuf>; 3],
) -> (BTreeSet<PathBuf>, BTreeSet<PathBuf>) {
    let loader_mods = loader_ext::roots(fs, files);
    let mut read: BTreeSet<PathBuf> = taken.into_iter().flatten().cloned().collect();
    read.extend(loader_mods.iter().cloned());
    (vice_city::roots(root, files, &read), loader_mods)
}

/// `stream` folders of one pack that hold the same files (one car for two editions, side by
/// side): the package has one folder per pack, so they would overwrite each other. The first is
/// used, the others refused.
fn refuse_alternatives(fs: &dyn Files, pack: &mut Pack) {
    let mut kept: Vec<(PathBuf, BTreeSet<PathBuf>)> = Vec::new();
    for c in &mut pack.components {
        // a car copy per car of one folder takes only its own files
        if c.format != Format::ViseStream
            || c.copy.is_some()
            || matches!(c.support, Support::Refused(_))
        {
            continue;
        }
        let rels: BTreeSet<PathBuf> = files_under(fs, &c.path)
            .iter()
            .filter_map(|f| f.strip_prefix(&c.path).ok().map(Path::to_path_buf))
            .collect();
        if let Some((first, _)) = kept.iter().find(|(_, k)| !k.is_disjoint(&rels)) {
            let first = first.strip_prefix(&pack.root).unwrap_or(first);
            c.support = Support::Refused(Refusal::SameFiles(first.to_path_buf()));
        } else {
            kept.push((c.path.clone(), rels));
        }
    }
}

fn skip(pack: &mut Pack, f: &Path, why: Skipped) {
    pack.skipped.push(SkippedFile {
        path: f.to_path_buf(),
        why,
    });
}

/// `mods/<car>.dll` next to `mods/<car>/s21car.json`, and small.
fn is_switch(fs: &dyn Files, f: &Path, s21_dirs: &BTreeSet<PathBuf>) -> bool {
    let stem = f.with_extension("");
    let small = fs.meta(f).is_ok_and(|m| m.len <= SWITCH_MAX);
    small && (s21_dirs.contains(&stem) || fs.is_dir(&stem))
}

fn read_s21(fs: &dyn Files, pack: &mut Pack, dir: &Path) {
    let text = match fs.read_string(&dir.join(s21::FILE)) {
        Ok(t) => t,
        Err(e) => return pack.errors.push(PackError::unread(dir, e)),
    };
    let car = match s21::read(&text) {
        Ok(c) => c,
        Err(e) => return pack.errors.push(PackError::unread(dir, e)),
    };
    let names = fs.list(dir).into_iter().flatten();
    let names = names.filter_map(|e| Some(e.file_name()?.to_string_lossy().to_lowercase()));
    let mut c = s21_component(Format::S21, dir, &car, names);
    if switched_off(fs, dir) {
        c.support = Support::Refused(Refusal::SwitchedOff);
    }
    pack.components.push(c);
}

/// A car folder whose launcher switch `<folder>.dll` is renamed `<folder>.disabled` (s21build
/// `main.rs`: a car is on while its `.dll` is there). A folder with neither is taken as on.
fn switched_off(fs: &dyn Files, dir: &Path) -> bool {
    let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) else {
        return false;
    };
    let with = |ext: &str| {
        let mut n = name.to_os_string();
        n.push(ext);
        fs.is_file(&parent.join(n))
    };
    with(".disabled") && !with(".dll")
}

/// An s21 car, from its `s21car.json` and its file names (which say its parts of the shared lists).
fn s21_component(
    format: Format,
    at: &Path,
    car: &Car,
    file_names: impl Iterator<Item = String>,
) -> Component {
    let mut c = Component::new(format, at.to_path_buf(), car.name.clone());
    c.adds.push(car.name.to_ascii_lowercase());
    c.sound.clone_from(&car.sound);
    c.like = car.like_donor();
    let file_names: Vec<String> = file_names.collect();
    let mut tables: BTreeSet<String> = (car.parts.iter())
        .map(|p| p.kind.as_str().to_owned())
        .chain(car.unknown_parts.iter().cloned())
        .collect();
    tables.extend(file_names.iter().filter_map(|n| s21::table_of(n)));
    c.notes.extend(s21::unnamed(car, &file_names));
    c.tables = tables.into_iter().collect();
    let models = car
        .grafts
        .iter()
        .filter(|g| g.ty == Some(MODEL_TYPE))
        .count();
    c.notes.push(format!(
        "{} grafts ({models} models), donor entries cloned from the stock game",
        car.grafts.len()
    ));
    c.support = Support::Planned(S21);
    c
}

/// Largest `pack.json` read from a `.bikepack`.
const MAX_MANIFEST: u64 = 1 << 20;

/// Holovatts' `.bikepack`: `pack.json` says the spawn name, game and donor (`base`).
fn read_bikepack(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let manifest = (|| -> Result<serde_json::Value, ReadError> {
        let mut text = None;
        crate::read::unpack::zip_entries(fs, f, |name, is_dir, r| {
            if is_dir || name != "pack.json" {
                return Ok(true);
            }
            let mut t = String::new();
            io::Read::read_to_string(&mut io::Read::take(r, MAX_MANIFEST), &mut t)
                .map_err(ReadError::Io)?;
            text = Some(t);
            Ok::<_, ReadError>(false)
        })?;
        let text = text.ok_or(ReadError::NoPackJson)?;
        serde_json::from_str(&text).map_err(ReadError::Json)
    })();
    let j = match manifest {
        Ok(j) => j,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let get = |k: BikePackKey| {
        j.get(k.as_str())
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
    };
    let name = get(BikePackKey::Name).to_ascii_lowercase();
    if name.is_empty() {
        return pack.errors.push(PackError::Unnamed(f.to_path_buf()));
    }
    let shown = if get(BikePackKey::Shown).is_empty() {
        name.clone()
    } else {
        get(BikePackKey::Shown).to_owned()
    };
    let mut c = Component::new(Format::BikePack, f.to_path_buf(), shown.clone());
    c.adds.push(name.clone());
    let base = get(BikePackKey::Base).to_ascii_lowercase();
    if let Some(l) = j
        .get(BikePackKey::Credit.as_str())
        .and_then(|c| c.get(BikePackKey::License.as_str()))
        .and_then(serde_json::Value::as_str)
    {
        c.notes.push(format!("model licence: {l}"));
    }
    c.support = if base.is_empty() {
        Support::Refused(Refusal::NoBikePackDonor)
    } else {
        c.notes.push(format!(
            "cloned from {base}: its own models, records, `handling`, `lamps` and `box` over the copy"
        ));
        c.copy = Some(CarCopy {
            name,
            shown,
            donor: Some(base),
            source: CopySource::ZipModels,
        });
        Support::Planned(COPY)
    };
    pack.components.push(c);
}

/// Largest DLL searched for an embedded s21 car.
const MAX_CAR_DLL: u64 = 512 << 20;

/// An s21 car packed inside its own DLL ([`s21::dll_files`]). `true` when one was found (the DLL is
/// then not listed as a Windows plugin).
fn read_s21_dll(fs: &dyn Files, pack: &mut Pack, f: &Path) -> bool {
    if fs
        .meta(f)
        .map_or(true, |m| m.len <= SWITCH_MAX || m.len > MAX_CAR_DLL)
    {
        return false;
    }
    let Ok(bytes) = fs.read(f) else { return false };
    let Ok(files) = s21::dll_files(&bytes) else {
        return false;
    };
    let Some(car) = files
        .iter()
        .find(|(n, _)| n == "s21car.json")
        .and_then(|(_, r)| std::str::from_utf8(&bytes[r.clone()]).ok())
        .and_then(|t| s21::read(t).ok())
    else {
        return false;
    };
    let names = files.iter().map(|(n, _)| n.to_ascii_lowercase());
    let mut c = s21_component(Format::S21Dll, f, &car, names);
    c.notes
        .push(format!("{} files read from the DLL's data", files.len()));
    pack.components.push(c);
    true
}

/// `.s21diff` files in a car folder that has no `s21car.json` (the Mustang ships dials for the
/// author's other cars): changes to that car's shared lists.
fn read_s21_shared(pack: &mut Pack, files: &[PathBuf], s21_dirs: &BTreeSet<PathBuf>) {
    let mut by_dir: BTreeMap<PathBuf, BTreeSet<String>> = BTreeMap::new();
    for f in files {
        let Some(dir) = f.parent() else { continue };
        if s21_dirs.contains(dir) {
            continue;
        }
        if let Some(t) = s21::table_of(&lower_name(f)) {
            by_dir.entry(dir.to_path_buf()).or_default().insert(t);
        }
    }
    for (dir, tables) in by_dir {
        let target = dir
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let mut c = Component::new(Format::S21Shared, dir, format!("{target} (shared lists)"));
        c.tables = tables.into_iter().collect();
        c.notes.push(format!(
            "changes lists of the s21 car `{target}`; merged by key, not copied over"
        ));
        c.support = Support::Planned(S21);
        pack.components.push(c);
    }
}

/// `<loader>/shared/shared.json`, `<loader>` s21carloader's or `LNcarLoader`'s own folder.
fn is_shared_grafts(f: &Path) -> bool {
    let dir = f.parent();
    let named = |d: Option<&Path>, names: &[&str]| {
        d.and_then(Path::file_name)
            .is_some_and(|n| names.iter().any(|x| n.eq_ignore_ascii_case(x)))
    };
    named(dir, &[s21::SHARED_DIR]) && named(dir.and_then(Path::parent), &s21::LOADER_DIRS)
}

/// The grafts of a loader's `shared/shared.json` (s21build `main.rs`: given whatever cars are
/// on): stock entries replaced whole by the files beside it.
fn read_s21_grafts(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(dir) = f.parent() else { return };
    let text = match fs.read_string(f) {
        Ok(t) => t,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let grafts = match s21::read_grafts(&text) {
        Ok(g) => g,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let mut c = Component::new(Format::S21Grafts, dir.to_path_buf(), pack.id.clone());
    let replaced: BTreeSet<String> = grafts
        .iter()
        .filter(|g| g.like.is_none())
        .filter_map(|g| model_stem(Path::new(&g.path)))
        .filter(|m| stock_or_part(m))
        .collect();
    c.replaces = replaced.into_iter().collect();
    c.notes.push(format!(
        "{} grafts over stock entries, built from the game's own at start",
        grafts.len()
    ));
    c.support = Support::Planned(S21);
    pack.components.push(c);
}

/// Valoria's `recipe.bin`: its table is read now; the chunks are built from the game at start.
fn read_recipe(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    match vrv1::read(fs, f) {
        Ok(r) => {
            let mut c = Component::new(Format::Recipe, f.to_path_buf(), folder_label(pack, f));
            c.notes.push(format!(
                "{} chunks of {}, built at start from the game's own ({} MB of stock data read)",
                r.blocks.len(),
                r.archive,
                r.total() >> text::MIB_SHIFT
            ));
            c.support = Support::Planned("rebuilt from the game's levels.rpf at start");
            pack.components.push(c);
        }
        Err(e) => pack.errors.push(PackError::unread(f, e)),
    }
}

/// One component per `# pack` section of an `OpenSix` Lite list, so each loads and can be turned
/// off on its own.
fn read_opensix(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(dir) = f.parent() else { return };
    // the data may lie beside the archive this one came from: looked for again when built
    let lite = match opensix::read(fs, dir, &[]).or_else(|e| match e {
        opensix::Error::NoData(_) => opensix::read_list(fs, dir),
        e => Err(e),
    }) {
        Ok(l) => l,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    // a car fix: its edits change the data of the pack it fixes, which it is built over
    let edits = dfx2::files(fs, dir);
    let format = if edits.is_empty() {
        Format::OpenSixLite
    } else {
        Format::OpenSixFix
    };
    let edited: Vec<String> = (edits.iter())
        .map(|(stem, parts)| format!("{stem}.o6tail ({} files)", parts.len()))
        .collect();
    for s in &lite.sections {
        let label = s.name.clone().unwrap_or_else(|| folder_label(pack, dir));
        let mut c = Component::new(format, dir.to_path_buf(), label);
        c.notes
            .push(format!("{} archive entries redirected", s.redirects.len()));
        if !edited.is_empty() {
            c.notes.push(format!(
                "DFX2 edits of {}: built over the OpenSix Lite pack whose data they change",
                edited.join(", ")
            ));
        }
        if !s.adds.is_empty() {
            c.notes.push(format!(
                "{} new entries (`add` lines), staged by key as `addon/0x<key>`",
                s.adds.len()
            ));
        }
        c.support = Support::Planned("rebuilt from the game's archives at start");
        pack.components.push(c);
    }
}

/// Why an s21 car or its shared lists wait: built from the game's files at start (`s21cars.rs`).
const S21: &str = "built from the game's files at start (s21build)";

/// Why a new car made with vicerpf's `car copy` waits: it is built from the game at start.
const COPY: &str = "built from the game's files at start (vicerpf's car copy)";

/// A Czft `car.txt`'s text.
pub(crate) struct CarTxt<'a>(pub(crate) &'a str);

impl<'a> CarTxt<'a> {
    /// The value of `key=`.
    pub(crate) fn get(&self, key: &str) -> Option<&'a str> {
        self.0
            .lines()
            .find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=').map(str::trim))
    }
}

/// hazey's packs ship the same car twice: as raw ranges (`car.dat`) and as `patches.txt`.
/// Whether `c` serves raw ranges of the game's files.
const fn serves_raw(c: &Component) -> bool {
    matches!(c.format, Format::AutoPak | Format::RangeDat)
}

/// The raw ranges can be served now, so the copy is set aside.
fn prefer_raw(pack: &mut Pack) {
    let raw: BTreeSet<String> = pack
        .components
        .iter()
        .filter(|c| serves_raw(c))
        .flat_map(|c| c.replaces.iter().cloned())
        .collect();
    let any_raw = pack.components.iter().any(serves_raw);
    for c in &mut pack.components {
        let same = c.replaces.iter().any(|m| raw.contains(m)) || (c.replaces.is_empty() && any_raw);
        if c.format == Format::PatchesTxt && any_raw && same {
            c.support = Support::Refused(Refusal::InstallerUsed);
        }
    }
}

#[cfg(test)]
mod tests;
