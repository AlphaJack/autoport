//! Finds what a pack folder holds: walks it once, then recognises each layout by its files.

use std::collections::{BTreeMap, BTreeSet};

use sha2::Digest;
use std::path::{self, Path, PathBuf};
use std::{fmt, io};

mod generators;
mod names;

use crate::files::{Files, Located as _};
use crate::model::{
    CarCopy, Component, CopySource, Format, Pack, PackError, Range, Refusal, Skipped, SkippedFile,
    Support,
};
use crate::names::BikePackKey;
use crate::read::formats::ranges::Hashes;
use crate::read::formats::{car_json, opensix, patches_txt, ranges, s21, vicerpf, vrv1, xor_delta};
use names::{ext, lower_name};

/// Why a pack file that looks like a known layout does not read.
#[derive(Debug)]
pub enum ReadError {
    Unpack(crate::read::unpack::Error),
    Io(io::Error),
    NoPackJson,
    Json(serde_json::Error),
    TooBig,
    Vicerpf(vicerpf::Error),
    /// An installer's `modifs.zip` has no `liste.txt`.
    NoListe,
    CarRecipe(car_json::Error),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unpack(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::NoPackJson => f.write_str("no pack.json"),
            Self::Json(e) => write!(f, "{e}"),
            Self::TooBig => f.write_str("too big"),
            Self::Vicerpf(e) => write!(f, "{e}"),
            Self::NoListe => f.write_str("no liste.txt in modifs.zip"),
            Self::CarRecipe(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ReadError {}

impl From<crate::read::unpack::Error> for ReadError {
    fn from(e: crate::read::unpack::Error) -> Self {
        Self::Unpack(e)
    }
}

/// Deepest folder level looked at inside a pack.
const MAX_DEPTH: usize = 12;
/// Files bigger than this are never read whole to sniff them.
const MAX_SNIFF: u64 = 512 << 20;
/// s21 on/off switches are empty DLLs of about 14 KiB; real plugins are bigger.
const SWITCH_MAX: u64 = 32 << 10;
/// Scripts and readmes bigger than this are not read for the model a pack replaces.
const MAX_SCRIPT: u64 = 1 << 20;
/// JSON files bigger than this beside a delta are not read as its manifest.
const MAX_DELTA_MANIFEST: u64 = 1 << 20;
/// The Windows car loaders whose packs Autoport also reads, by file name (lowercase).
pub const VODKA_LOADER: &str = "vodka-carpacks.dll";
pub const S21_LOADER: &str = "s21carloader.dll";
pub const CZFT_LOADER: &str = "carloader.dll";
/// Loaders packs bundle: never loaded. VISE's own files too, which some packs ship (the Golf R's
/// `ZoomStream`): the player's VISE loads Autoport's package.
const LOADERS: [&str; 9] = [
    VODKA_LOADER,
    "lncarloader.dll",
    "opensix_lite.dll",
    S21_LOADER,
    CZFT_LOADER,
    "xinput1_4.dll",
    "vise_core.dll",
    "vise-vfs.asi",
    "vise-textures.asi",
];
/// VISE's settings file: a folder holding it is a VISE the pack bundles, whatever its core is named.
const VISE_INI: &str = "vise.ini";

/// Whether `f` is a loader the pack bundles: one of [`LOADERS`], or a plugin in the folder of a
/// bundled VISE (its core renamed, as the Golf R's `ZoomStream.dll`).
fn bundled_loader(fs: &dyn Files, f: &Path) -> bool {
    LOADERS.contains(&lower_name(f).as_str())
        || f.parent().is_some_and(|d| fs.exists(&d.join(VISE_INI)))
}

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

/// `akane_hi.zft` -> `akane`.
fn model_stem(p: &Path) -> Option<String> {
    let stem = p.file_stem()?.to_str()?.to_ascii_lowercase();
    let base = stem
        .strip_suffix("_hi")
        .or_else(|| stem.strip_suffix("_mid"))
        .unwrap_or(&stem);
    Some(base.to_owned())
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
fn ancestor_named(p: &Path, part: &str) -> Option<PathBuf> {
    p.ancestors()
        .skip(1)
        .find(|a| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case(part)))
        .map(Path::to_path_buf)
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
        .filter(|f| lower_name(f) == "s21car.json")
        .filter_map(|f| f.parent())
        .map(Path::to_path_buf)
        .collect();
    let vicerpf_dirs: BTreeSet<PathBuf> = files
        .iter()
        .filter(|f| matches!(lower_name(f).as_str(), "vicerpf-mod.json" | "vicemod.json"))
        .filter_map(|f| f.parent())
        .map(Path::to_path_buf)
        .collect();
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

    for dir in &s21_dirs {
        read_s21(fs, &mut pack, dir);
    }
    read_s21_shared(&mut pack, &files, &s21_dirs);

    let mut stream_roots = BTreeSet::new();
    let mut carloaders = BTreeSet::new();
    for f in &files {
        let name = lower_name(f);
        let e = ext(f);
        let in_s21 = s21_dirs.iter().any(|d| f.starts_with(d))
            || vicerpf_dirs.iter().any(|d| f.starts_with(d));
        match (name.as_str(), e.as_str()) {
            (s21::SHARED_JSON, _) if is_shared_grafts(f) => read_s21_grafts(fs, &mut pack, f),
            (patches_txt::LIST, _) if recipe_lists.contains(f) => {}
            (patches_txt::LIST, _) => read_patches(fs, &mut pack, f),
            (car_json::FILE, _) if is_car_recipe(f) => read_car_recipe(fs, &mut pack, f),
            (opensix::LIST, _) => read_opensix(fs, &mut pack, f),
            (_, "dat") if sniff_magic(fs, f, b"MVP1") => read_build_recipe(fs, &mut pack, f),
            (_, "dat") => read_dat(fs, &mut pack, f, script_model.as_deref(), &scripts, memo),
            ("recipe.bin", _) if sniff_magic(fs, f, b"VRV1") => read_recipe(fs, &mut pack, f),
            ("vicerpf-mod.json" | "vicemod.json", _) => read_vicerpf(fs, &mut pack, f),
            ("modifs.zip", _) => read_vicerpf_installer(fs, &mut pack, f, &scripts),
            ("car.txt", _) => read_czft_car_txt(fs, &mut pack, f),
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
            (_, "luau") => skip(&mut pack, f, Skipped::Luau),
            (_, "lua") => skip(&mut pack, f, Skipped::Lua),
            (_, "bikepack") => read_bikepack(fs, &mut pack, f),
            (_, "delta" | "pmdelta") => read_xor_delta(fs, &mut pack, f, &scripts),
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
    for s in stream_roots {
        read_stream(fs, &mut pack, &s);
    }
    refuse_alternatives(fs, &mut pack);
    for c in carloaders {
        read_carloader(fs, &mut pack, &c);
    }
    read_loose(fs, &mut pack, &files, &s21_dirs);
    read_before_after(fs, &mut pack, &files, &scripts);
    prefer_raw(&mut pack);
    if pack.components.is_empty() && pack.errors.is_empty() {
        pack.errors.push(PackError::NoLayout);
    }
    pack
}

/// `stream` folders of one pack that hold the same files (one car for two editions, side by
/// side): the package has one folder per pack, so they would overwrite each other. The first is
/// used, the others refused.
fn refuse_alternatives(fs: &dyn Files, pack: &mut Pack) {
    let mut kept: Vec<(PathBuf, BTreeSet<PathBuf>)> = Vec::new();
    for c in &mut pack.components {
        if c.format != Format::ViseStream || matches!(c.support, Support::Refused(_)) {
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

fn parent_label(f: &Path) -> String {
    f.parent()
        .and_then(Path::file_name)
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

fn skip(pack: &mut Pack, f: &Path, why: Skipped) {
    pack.skipped.push(SkippedFile {
        path: f.to_path_buf(),
        why,
    });
}

fn sniff_magic(fs: &dyn Files, f: &Path, magic: &[u8]) -> bool {
    fs.read_at(f, 0, magic.len()).is_ok_and(|b| b == magic)
}

/// `mods/<car>.dll` next to `mods/<car>/s21car.json`, and small.
fn is_switch(fs: &dyn Files, f: &Path, s21_dirs: &BTreeSet<PathBuf>) -> bool {
    let stem = f.with_extension("");
    let small = fs.meta(f).is_ok_and(|m| m.len <= SWITCH_MAX);
    small && (s21_dirs.contains(&stem) || fs.is_dir(&stem))
}

fn read_s21(fs: &dyn Files, pack: &mut Pack, dir: &Path) {
    let text = match fs.read_string(&dir.join("s21car.json")) {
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
    car: &s21::Car,
    file_names: impl Iterator<Item = String>,
) -> Component {
    let mut c = Component::new(format, at.to_path_buf(), car.name.clone());
    c.adds.push(car.name.to_ascii_lowercase());
    let mut tables: BTreeSet<String> = (car.parts.iter())
        .map(|p| p.kind.as_str().to_owned())
        .chain(car.unknown_parts.iter().cloned())
        .collect();
    tables.extend(file_names.filter_map(|n| s21::table_of(&n)));
    c.tables = tables.into_iter().collect();
    let models = car
        .grafts
        .iter()
        .filter(|g| g.ty == Some(s21::MODEL_TYPE))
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
                r.total() >> crate::text::MIB_SHIFT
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
    let lite = match opensix::read(fs, dir, None).or_else(|e| match e {
        opensix::Error::NoData(_) => opensix::read_list(fs, dir),
        e => Err(e),
    }) {
        Ok(l) => l,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    for s in &lite.sections {
        let label = s.name.clone().unwrap_or_else(|| folder_label(pack, dir));
        let mut c = Component::new(Format::OpenSixLite, dir.to_path_buf(), label);
        c.notes
            .push(format!("{} archive entries redirected", s.redirects.len()));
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

/// Largest file read whole to sniff a build recipe.
const MAX_BUILD_RECIPE: u64 = 64 << 20;

/// The Multivia's `MVP1`: an add-on built over vicerpf's `car copy` output of stock bikes.
fn read_build_recipe(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    if fs.meta(f).map_or(true, |m| m.len > MAX_BUILD_RECIPE) {
        return pack.errors.push(PackError::TooBig(f.to_path_buf()));
    }
    let read = fs
        .read(f)
        .map_err(ReadError::Io)
        .and_then(|b| vicerpf::build_recipe(&b).map_err(ReadError::Vicerpf));
    let r = match read {
        Ok(r) => r,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let mut c = Component::new(Format::BuildRecipe, f.to_path_buf(), folder_label(pack, f));
    c.adds.extend(r.car());
    c.notes.push(format!(
        "{} files of a vicerpf mod, built from vicerpf's `car copy` of {} and the recipe",
        r.files,
        r.donors.join(" and ")
    ));
    let shown = f.parent().and_then(|d| installer_shown(fs, d));
    c.support = match (r.car(), r.donors.first()) {
        (Some(car), Some(donor)) => {
            c.copy = Some(CarCopy {
                shown: shown.unwrap_or_else(|| car.clone()),
                name: car,
                donor: Some(donor.clone()),
                source: CopySource::Recipe,
            });
            Support::Planned(COPY)
        }
        _ => Support::Refused(Refusal::NoRecipeCar),
    };
    pack.components.push(c);
}

/// Largest `installer/car.json` read; the M2's is 84 KB.
const MAX_CAR_RECIPE: u64 = 16 << 20;
/// What a car recipe's component waits for.
pub(crate) const CAR_RECIPE: &str = "built from the game's files at start (the pack's car recipe)";

/// Whether `f` is a car recipe: `car.json` in an `installer` folder.
pub(crate) fn is_car_recipe(f: &Path) -> bool {
    lower_name(f) == car_json::FILE
        && f.parent()
            .and_then(Path::file_name)
            .is_some_and(|d| d.eq_ignore_ascii_case(car_json::DIR))
}

/// Reads the car recipe `f`.
pub(crate) fn car_recipe(fs: &dyn Files, f: &Path) -> Result<car_json::Recipe, ReadError> {
    if fs.meta(f).map_err(ReadError::Io)?.len > MAX_CAR_RECIPE {
        return Err(ReadError::TooBig);
    }
    let text = fs.read_string(f).map_err(ReadError::Io)?;
    car_json::read(&text).map_err(ReadError::CarRecipe)
}

/// The folder a car recipe's files are relative to: `files` beside its `installer` folder.
pub(crate) fn recipe_root(f: &Path) -> PathBuf {
    let pack = f.parent().and_then(Path::parent).unwrap_or(f);
    pack.join(car_json::FILES)
}

/// `rel` (`cars/M2/patches.txt`, `/` between its folders) below `root`, a component at a time.
pub(crate) fn rel_path(root: &Path, rel: &str) -> PathBuf {
    rel.split(['/', '\\'])
        .filter(|c| !c.is_empty() && *c != "." && *c != "..")
        .fold(root.to_path_buf(), |p, c| p.join(c))
}

/// The pack's files a car recipe `f` lists, and the tables it builds, as paths.
fn recipe_files(f: &Path, r: &car_json::Recipe) -> Vec<PathBuf> {
    let root = recipe_root(f);
    (r.files.iter())
        .chain(r.tables.iter().map(|t| &t.file))
        .map(|rel| rel_path(&root, rel))
        .collect()
}

/// A car recipe: its tables and stream parts are built from the game at start (`from_game`).
fn read_car_recipe(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let r = match car_recipe(fs, f) {
        Ok(r) => r,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let mut c = Component::new(Format::CarRecipe, f.to_path_buf(), r.name.clone());
    c.notes.push(format!(
        "{} table(s) and {} stream part(s) built from the game's files over the {}",
        r.tables.len(),
        r.parts.len(),
        r.donor
    ));
    c.support = Support::Planned(CAR_RECIPE);
    pack.components.push(c);
}

/// What an installer script in `dir` passes to `car copy` as `--shown` (the Multivia's
/// `install.ps1`: `'--shown', 'Principe Multivia 1200'`): the copies' shown name, which the recipe's
/// checksums include.
fn installer_shown(fs: &dyn Files, dir: &Path) -> Option<String> {
    const FLAG: &str = "--shown";
    fs.list(dir)
        .ok()?
        .into_iter()
        .filter(|p| ext(p) == "ps1")
        .flat_map(|p| fs.read_string(&p))
        .find_map(|t| {
            let rest = &t[t.find(FLAG)? + FLAG.len()..];
            let rest = rest.trim_start_matches(['\'', '"', ',', ' ']);
            let end = rest.find(['\'', '"'])?;
            Some(rest[..end].to_owned()).filter(|s| !s.is_empty())
        })
}

/// Largest manifest or list read from a vicerpf mod.
const MAX_LIST: u64 = 1 << 20;

/// A vicerpf mod's `vicerpf-mod.json`, read within [`MAX_LIST`].
fn vicerpf_manifest(fs: &dyn Files, f: &Path) -> Result<vicerpf::Manifest, ReadError> {
    let text = match fs.meta(f) {
        Ok(m) if m.len <= MAX_LIST => fs.read_string(f).map_err(ReadError::Io),
        Ok(_) => Err(ReadError::TooBig),
        Err(e) => Err(ReadError::Io(e)),
    };
    text.and_then(|t| vicerpf::manifest(&t).map_err(ReadError::Vicerpf))
}

/// A vicerpf mod folder (`vicerpf-mod.json`). Only `stream/` replacements by stock name are vise-vfs
/// files as they are; a mod with new cars or entries of the game's archives is put in the game's
/// tables at start, as a car copy is (`copies.rs`).
fn read_vicerpf(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(dir) = f.parent() else { return };
    let m = match vicerpf_manifest(fs, f) {
        Ok(m) => m,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let stream = files_under(fs, dir)
        .into_iter()
        .find_map(|x| ancestor_named(&x, "stream").filter(|s| s.directly_in(dir)));
    let entries: Vec<String> = files_under(fs, dir)
        .iter()
        .filter(|x| x.as_path() != f && stream.as_ref().is_none_or(|s| !x.starts_with(s)))
        .filter_map(|x| {
            Some(
                x.strip_prefix(dir)
                    .ok()?
                    .to_string_lossy()
                    .replace('\\', "/"),
            )
        })
        .collect();
    let mut replaces = BTreeSet::new();
    let mut adds: BTreeSet<String> = m.cars.iter().map(|c| c.name.clone()).collect();
    for x in stream
        .as_deref()
        .map_or_else(Vec::new, |s| files_under(fs, s))
    {
        if let Some(model) = model_stem(&x).filter(|_| ext(&x) == "zft") {
            if stock_or_part(&model) {
                replaces.insert(model);
            } else {
                adds.insert(model);
            }
        }
    }
    let label = vicerpf_label(&m);
    // only stock models by name: vise-vfs takes them as they are
    if let (Some(s), true, true) = (&stream, adds.is_empty(), entries.is_empty()) {
        let mut c = Component::new(Format::ViseStream, s.clone(), label);
        c.replaces = replaces.into_iter().collect();
        c.notes.push(format!(
            "vicerpf mod `{}`: its stream/ files handed to VISE by name (needs VISE)",
            m.name
        ));
        return pack.components.push(c);
    }
    let mut c = Component::new(Format::Vicerpf, dir.to_path_buf(), label);
    c.replaces = replaces.into_iter().collect();
    c.adds = adds.into_iter().collect();
    c.tables = tables_of(&entries);
    c.notes.push(format!(
        "vicerpf mod `{}` for {}: {} entries of the game's archives{}",
        m.name,
        if m.build.is_empty() {
            "an unnamed build"
        } else {
            &m.build
        },
        entries.len(),
        if stream.is_some() {
            ", plus stream/ files"
        } else {
            ""
        }
    ));
    c.support = if let Some(car) = m.cars.first() {
        c.copy = Some(CarCopy {
            name: car.name.clone(),
            shown: car.shown.clone(),
            donor: None,
            source: CopySource::ModFolder,
        });
        Support::Planned(COPY)
    } else {
        Support::Planned(GAME_ENTRIES)
    };
    pack.components.push(c);
}

/// A vicerpf mod's label: its first car's shown name, else the mod's name.
fn vicerpf_label(m: &vicerpf::Manifest) -> String {
    m.cars.first().map_or_else(
        || m.name.clone(),
        |c| {
            if c.shown.is_empty() {
                &c.name
            } else {
                &c.shown
            }
            .clone()
        },
    )
}

/// Why an s21 car or its shared lists wait: built from the game's files at start (`s21cars.rs`).
const S21: &str = "built from the game's files at start (s21build)";

/// Why a vicerpf mod with no new car but entries of the game's archives waits.
const GAME_ENTRIES: &str = "its entries put in the game's tables at start";

/// Why a new car made with vicerpf's `car copy` waits: it is built from the game at start.
const COPY: &str = "built from the game's files at start (vicerpf's car copy)";

/// Shared tables a vicerpf mod changes, by the names of its `*.patch.json` and entry files.
fn tables_of(entries: &[String]) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for e in entries {
        let name = e.rsplit('/').next().unwrap_or(e);
        if let Some(t) = name.strip_suffix(".zmt.patch.json") {
            out.insert(t.to_owned());
        }
    }
    out.into_iter().collect()
}

/// An installer's `modifs.zip` + `liste.txt` (Seat Leon): a vicerpf mod made at install time from
/// vicerpf's `car copy` of a stock car, the pack's diffs and stock entries of the game.
fn read_vicerpf_installer(fs: &dyn Files, pack: &mut Pack, f: &Path, scripts: &str) {
    let mut small: BTreeMap<String, String> = BTreeMap::new();
    let read = crate::read::unpack::zip_entries(fs, f, |name, is_dir, r| {
        if !is_dir
            && (name == "liste.txt"
                || Path::new(name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("neuf")))
        {
            let mut t = String::new();
            // binary or big entries are not lists; skipped
            if io::Read::read_to_string(&mut io::Read::take(r, MAX_LIST), &mut t).is_ok() {
                small.insert(name.to_owned(), t);
            }
        }
        Ok::<_, ReadError>(true)
    });
    let lines = read.and_then(|()| {
        let text = small.get("liste.txt").ok_or(ReadError::NoListe)?;
        vicerpf::liste(text).map_err(ReadError::Vicerpf)
    });
    let lines = match lines {
        Ok(l) => l,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let manifest = lines
        .iter()
        .find(|l| l.path == "vicerpf-mod.json")
        .and_then(|l| small.get(&l.entry))
        .and_then(|t| vicerpf::manifest(t).ok());
    let copy = vicerpf::car_copy(scripts);
    let mut c = Component::new(Format::Vicerpf, f.to_path_buf(), folder_label(pack, f));
    if let Some(m) = &manifest {
        c.adds.extend(m.cars.iter().map(|x| x.name.clone()));
        if let Some(x) = m.cars.first().filter(|x| !x.shown.is_empty()) {
            c.label.clone_from(&x.shown);
        }
    }
    if let Some((_, car)) = &copy
        && !c.adds.contains(car)
    {
        c.adds.push(car.clone());
    }
    let count = |k| lines.iter().filter(|l| l.kind == k).count();
    let copied = count(vicerpf::Kind::Copied) + count(vicerpf::Kind::CopiedDiff);
    c.notes.push(format!(
        "liste.txt: {} new files, {copied} from vicerpf's `car copy`{} ({} with diffs), {} stock entries with diffs",
        count(vicerpf::Kind::New),
        copy.as_ref().map_or_else(String::new, |(d, n)| format!(" {d} {n}")),
        count(vicerpf::Kind::CopiedDiff),
        count(vicerpf::Kind::StockDiff)
    ));
    let entries: Vec<String> = lines.iter().map(|l| l.path.clone()).collect();
    c.tables = tables_of(&entries);
    c.support = Support::Planned("milestone M2 (add-ons), built over vicerpf's `car copy` output");
    if let Some((donor, car)) = copy {
        c.copy = Some(CarCopy {
            shown: manifest
                .as_ref()
                .and_then(|m| m.cars.iter().find(|x| x.name == car))
                .map_or_else(|| car.clone(), |x| x.shown.clone()),
            name: car,
            donor: Some(donor),
            source: CopySource::Liste,
        });
        c.support = Support::Planned(COPY);
    }
    pack.components.push(c);
}

fn read_patches(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let dir = f.parent().unwrap_or(f);
    let text = match fs.read_string(f) {
        Ok(t) => t,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    match patches_txt::read(fs, dir, &text) {
        Ok(r) => {
            let mut c = Component::new(Format::PatchesTxt, f.to_path_buf(), folder_label(pack, f));
            c.replaces.extend(patches_txt::model_from_files(&r));
            c.support = Support::Planned("rebuilt from the game's archives at start");
            c.ranges = r;
            pack.components.push(c);
        }
        Err(e) => pack.errors.push(PackError::unread(f, e)),
    }
}

/// The game archive a header-less `.dat` patches: the installer script's line naming it says
/// `audio` for `audio.rpf`; anything else is `levels.rpf`. Checked again at launch against the
/// old bytes' hashes.
fn bare_target(f: &Path, scripts: &str) -> &'static str {
    let name = lower_name(f);
    let audio = scripts
        .lines()
        .map(str::to_ascii_lowercase)
        .any(|l| l.contains(&name) && l.contains("audio"));
    if audio { "audio.rpf" } else { "levels.rpf" }
}

/// An XOR delta, described by a JSON manifest in its folder or by the pack's installer script.
fn read_xor_delta(fs: &dyn Files, pack: &mut Pack, f: &Path, scripts: &str) {
    if fs.meta(f).map_or(true, |m| m.len > MAX_SNIFF) {
        return;
    }
    let Ok(bytes) = fs.read(f) else { return };
    let Some(archive) = xor_delta::archive_of(scripts) else {
        return pack.errors.push(PackError::NoDeltaArchive(f.to_path_buf()));
    };
    let manifest = f.parent().and_then(|d| {
        fs.list(d).ok()?.into_iter().find_map(|p| {
            if ext(&p) != "json" || fs.meta(&p).map_or(true, |m| m.len > MAX_DELTA_MANIFEST) {
                return None;
            }
            let t = fs.read_string(&p).ok()?;
            t.contains("\"offset\"").then_some(t)
        })
    });
    let read = match &manifest {
        Some(m) => xor_delta::from_manifest(m, f, &bytes, &archive),
        None => xor_delta::from_script(scripts, f, &bytes, &archive),
    };
    match read {
        Ok(d) => {
            let mut c = Component::new(Format::XorDelta, f.to_path_buf(), folder_label(pack, f));
            c.notes.push(format!(
                "{} bytes of {archive} at 0x{:x}, checked against the stock {}",
                d.range.len,
                d.range.offset,
                if d.range.old_sha256.is_some() {
                    "range"
                } else {
                    "archive (read whole once)"
                }
            ));
            c.ranges.push(d.range);
            pack.components.push(c);
        }
        Err(e) => pack.errors.push(PackError::unread(f, e)),
    }
}

fn read_dat(
    fs: &dyn Files,
    pack: &mut Pack,
    f: &Path,
    script_model: Option<&str>,
    scripts: &str,
    memo: &mut crate::read::memo::Verified,
) {
    let Some(meta) = fs.meta(f).ok().filter(|m| m.len <= MAX_SNIFF) else {
        return;
    };
    let Ok(bytes) = fs.read(f) else { return };
    let hashes = if memo.check(f, meta) {
        Hashes::Trust
    } else {
        Hashes::Check
    };
    let (errors, found) = (pack.errors.len(), pack.components.len());
    read_dat_bytes(pack, f, &bytes, script_model, scripts, hashes);
    // remembered only when it read as one of the formats, cleanly
    if hashes == Hashes::Check && pack.errors.len() == errors && pack.components.len() > found {
        memo.add(f, meta);
    }
}

fn read_dat_bytes(
    pack: &mut Pack,
    f: &Path,
    bytes: &[u8],
    script_model: Option<&str>,
    scripts: &str,
    hashes: Hashes,
) {
    let label = lower_name(f);
    if let Some(r) = ranges::read_autopak(f, bytes, hashes) {
        match r {
            Ok(a) => {
                let mut c = Component::new(Format::AutoPak, f.to_path_buf(), a.name.clone());
                if !a.spawn.is_empty() {
                    c.replaces.push(a.spawn.to_ascii_lowercase());
                }
                if !a.car.is_empty() {
                    c.notes.push(format!("in place of the {}", a.car));
                }
                c.notes.extend(
                    a.files
                        .iter()
                        .map(|(p, s)| format!("needs {p} of {s} bytes")),
                );
                c.ranges = a.ranges;
                pack.components.push(c);
            }
            Err(e) => pack.errors.push(PackError::unread(f, e)),
        }
    } else if let Some(r) = ranges::read_range_dat(f, bytes, hashes) {
        match r {
            Ok(d) => {
                let mut c = Component::new(Format::RangeDat, f.to_path_buf(), label);
                let model = ranges::model_from_script(&d.trailer)
                    .or_else(|| script_model.map(str::to_owned));
                c.replaces.extend(model);
                c.notes.push(format!(
                    "{}: {} ranges of levels.rpf",
                    d.magic,
                    d.ranges.len()
                ));
                if let Some(first) = crate::text::filled_lines(&d.trailer).next() {
                    c.notes.push(first.trim().to_owned());
                }
                c.ranges = d.ranges;
                pack.components.push(c);
            }
            Err(e) => pack.errors.push(PackError::unread(f, e)),
        }
    } else if let Some(r) = ranges::read_bare_ranges(f, bytes, bare_target(f, scripts), hashes) {
        match r {
            Ok(ranges) => {
                let mut c = Component::new(Format::RangeDat, f.to_path_buf(), label);
                c.replaces.extend(script_model.map(str::to_owned));
                c.notes.push(format!(
                    "{} ranges of {} (file named by the installer script)",
                    ranges.len(),
                    ranges[0].file
                ));
                c.ranges = ranges;
                pack.components.push(c);
            }
            Err(e) => pack.errors.push(PackError::unread(f, e)),
        }
    }
}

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

fn read_czft_car_txt(fs: &dyn Files, pack: &mut Pack, f: &Path) {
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

/// Whether `f` is an `RSC8` resource (what vise-vfs streams).
pub(crate) fn is_resource(fs: &dyn Files, f: &Path) -> bool {
    sniff_magic(fs, f, b"RSC8")
}

/// Whether `f` is a V `RSC7` resource (`.yft`, `.ytd`, `.ydr`): not the game's.
pub(crate) fn is_v_resource(fs: &dyn Files, f: &Path) -> bool {
    sniff_magic(fs, f, b"RSC7")
}

/// Files no other component took: `.dgtex` textures by folder, and folders of resources named after
/// stock models (an installer would copy them to vise-vfs' `stream`).
fn read_loose(fs: &dyn Files, pack: &mut Pack, files: &[PathBuf], s21_dirs: &BTreeSet<PathBuf>) {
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

/// `<decimal offset>.<before>` and `<offset>.<after>` of the same size (RDTK's M1000RR
/// `luzes/75268529648.antes` + `.bmw`): the stock bytes and the pack's. The archive is the one the
/// pack's scripts name most; the before file is told by its name (`antes`, `before`, `orig`, `stock`).
fn read_before_after(fs: &dyn Files, pack: &mut Pack, files: &[PathBuf], scripts: &str) {
    const BEFORE: [&str; 6] = ["antes", "before", "orig", "original", "stock", "vanilla"];
    let mut by_block: BTreeMap<(PathBuf, u64), Vec<&PathBuf>> = BTreeMap::new();
    for f in files {
        let Some(stem) = f.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let (Ok(off), Some(dir)) = (stem.parse::<u64>(), f.parent()) {
            by_block
                .entry((dir.to_path_buf(), off))
                .or_default()
                .push(f);
        }
    }
    let mut groups: BTreeMap<PathBuf, Vec<Range>> = BTreeMap::new();
    for ((dir, offset), fs_) in by_block {
        let [a, b] = fs_[..] else { continue };
        let (before, after) = if BEFORE.contains(&ext(a).as_str()) {
            (a, b)
        } else if BEFORE.contains(&ext(b).as_str()) {
            (b, a)
        } else {
            continue;
        };
        let (Ok(old), Ok(len)) = (fs.read(before), fs.meta(after).map(|m| m.len)) else {
            continue;
        };
        if old.len() as u64 != len || len == 0 || len > MAX_SNIFF {
            continue;
        }
        groups.entry(dir).or_default().push(Range {
            file: String::new(),
            offset,
            len,
            raw: true,
            old_sha256: Some(sha2::Sha256::digest(&old).into()),
            new_sha256: None,
            file_stock: None,
            table: false,
            data: crate::model::DataRef {
                path: after.clone(),
                offset: 0,
                len,
                zlib: false,
                xor: false,
            },
        });
    }
    if groups.is_empty() {
        return;
    }
    let Some(archive) = xor_delta::archive_of(scripts) else {
        return pack.errors.push(PackError::NoBlockArchive);
    };
    for (dir, mut ranges) in groups {
        for r in &mut ranges {
            r.file.clone_from(&archive);
        }
        let mut c = Component::new(
            Format::BeforeAfter,
            dir.clone(),
            folder_label(pack, &dir.join("x")),
        );
        c.notes.push(format!(
            "{} blocks of {archive}, each checked against the stock bytes it ships",
            ranges.len()
        ));
        c.ranges = ranges;
        pack.components.push(c);
    }
}

/// A stock model, or a part named after one (`<model>_...`).
fn stock_or_part(name: &str) -> bool {
    crate::read::stock::is_stock(name)
        || name
            .match_indices('_')
            .any(|(at, _)| crate::read::stock::is_stock(&name[..at]))
}

/// vise-vfs `stream` folder: files replace the game's by name; `addon` folders add new ones.
fn read_stream(fs: &dyn Files, pack: &mut Pack, stream: &Path) {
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
    let catalogue = files
        .iter()
        .any(|f| lower_name(f) == crate::ir::vise::REGISTER_FILE);
    for f in files {
        if ext(&f) != "zft" {
            continue;
        }
        let Some(m) = model_stem(&f) else { continue };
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
    let label = folder_label(pack, stream);
    let mut c = Component::new(Format::ViseStream, stream.to_path_buf(), label);
    c.replaces = replaces.into_iter().collect();
    c.adds = adds.into_iter().collect();
    // Replacements by name need nothing but vise-vfs; new cars also need catalogue entries: from
    // the catalogue the pack ships (`package.rs`), else not yet (M2).
    c.support = if c.adds.is_empty() || catalogue {
        Support::Ready
    } else {
        Support::Planned("milestone M2 (add-ons need catalogue entries)")
    };
    if c.adds.is_empty() {
        c.notes
            .push("handed to VISE as files by name (needs VISE)".into());
    } else {
        // What the startup declarations would take of it (`changeset.rs`).
        let files: Vec<_> = files_under(fs, stream)
            .into_iter()
            .filter_map(|f| {
                let rel = f.strip_prefix(stream).ok()?.to_string_lossy().into_owned();
                Some(crate::model::Staged { src: f, rel })
            })
            .collect();
        let d = crate::read::changeset::declare(&files, "");
        if !d.vehicles.is_empty() {
            c.notes.push(format!(
                "complete add-on sets, startup declarations ready: {}",
                d.vehicles.join(", ")
            ));
        }
        c.notes.extend(d.refused);
        if catalogue {
            c.notes.push(format!(
                "new cars: their rows from the {} it ships, merged by vise-vfs at its start",
                crate::ir::vise::REGISTER_FILE
            ));
        }
    }
    pack.components.push(c);
}

/// Vehicle Forge's package file, next to a car's `addon/` folder.
const FORGE_PACKAGE: &str = "rvr-package.ini";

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
        c.notes.push(format!(
            "Vehicle Forge add-on, cloned from its template {template}: its own models and data files over the copy"
        ));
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

/// `name` and `template` of an `rvr-package.ini`'s `[package]`, in lower case.
fn forge_package(text: &str) -> Option<(String, String)> {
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

/// Folder names that say nothing about the car: loaders' own and generic ones.
const GENERIC_FOLDERS: [&str; 8] = [
    "mods", "stream", "vodka", "files", "fichiers", "pack", "mod", "data",
];

/// The innermost folder inside the pack above `dir` with a telling name (not in
/// [`GENERIC_FOLDERS`]), or the pack's name when there is none (never a folder outside the pack, such as
/// the cache).
fn folder_label(pack: &Pack, dir: &Path) -> String {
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

fn read_carloader(fs: &dyn Files, pack: &mut Pack, dir: &Path) {
    let mut replaces = BTreeSet::new();
    let mut textures = false;
    for f in files_under(fs, dir) {
        if f.has_part(dir, "new") {
            continue;
        }
        match ext(&f).as_str() {
            "zft" => replaces.extend(model_stem(&f)),
            "ctex" => textures = true,
            _ => {}
        }
    }
    if replaces.is_empty() {
        // `.ctex` alone (the Bugatti's s21 car draws with a Czft carrier texture): converted once
        // that car is built (`from_game::build_car_textures`), not on its own, where it would
        // only change the stock livery it takes over
        if textures {
            let mut c =
                Component::new(Format::CzftReplace, dir.to_path_buf(), "carloader textures");
            c.notes
                .push("Czft .ctex textures with no model of their own".into());
            c.support = Support::Planned("textures for the pack's new car: converted with it");
            pack.components.push(c);
        }
        return;
    }
    let mut c = Component::new(Format::CzftReplace, dir.to_path_buf(), "carloader");
    c.replaces = replaces.into_iter().collect();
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
