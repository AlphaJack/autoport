//! The VISE package Autoport writes for the packs it hands to vise-vfs.
//!
//! It is one folder `packages/autoport/` in VISE's data folder, with `vise.mod.json` and the
//! packs' streaming files under `stream/<pack>/`; what would pass VISE's caps there goes in
//! `packages/autoport-2/` and on. vise-vfs reads packages at its start and on a
//! rescan, and registers `stream/` files by name (`addon/` folders as new assets). Complete add-on
//! sets also get startup declarations (`patches/`, `overrides/`): `changeset.rs`; and, given the
//! game's vehicle catalogue, their rows (`catalogue.rs`) as a register fragment that vise-vfs
//! merges at its start (`tables/`), or in that table rebuilt whole as [`CATALOGUE`] when something
//! vise-vfs does not take changes it too. Byte ranges go in `ranges/` (`ranges.rs`), and the
//! rows of the shared tables vise-vfs merges at its start in `tables/` (`ir/vise.rs`).
//!
//! The folder is rebuilt beside the old one and swapped in, so VISE never sees half of it. Files are
//! hard links to the unpacked pack when the disk allows, copies otherwise.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use vicerpf_cars::write::{loose_resource, read_loose};

use crate::files::{Changes, Files, Host, Op};

use crate::ir::Format;
use crate::ir::{Asset, Car, Named, vise};
use crate::model::{Component, Pack, StagedCopy, Support};
use crate::names::ViseModKey;
use crate::plan::{self, Plan};
use crate::read::scan::staged;
use crate::write::spawn_menu;

pub use crate::vise::ID;
/// The first VISE whose vise-vfs reads all Autoport writes.
///
/// Byte ranges from `ranges/`, `.needs` sidecars, new streamed files by key (`addon/0x<key>`) and
/// shared-table rows from `tables/`, whose merged register it serves the game by name (VISE #686).
/// CI's `vise-abi` job reads this line as it is written, to check the plugin against its `vise.h`.
pub const MIN_VISE: [u32; 3] = [1, 2, 5];

/// The three numbers VISE `version` starts with (`1.2.5`, or `1.2.5-pengvin.1` for `PengVIn`'s port).
fn release(version: &str) -> Option<[u32; 3]> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u32>().ok());
    let mut v = MIN_VISE.map(|_| 0);
    for x in &mut v {
        *x = parts.next().flatten()?;
    }
    Some(v)
}

/// Whether VISE `version` is [`MIN_VISE`] or later; `None` when it does not start with three
/// numbers.
#[must_use]
pub fn vise_supported(version: &str) -> Option<bool> {
    Some(release(version)? >= MIN_VISE)
}
/// Where the rebuilt vehicle catalogue goes in the package (a stock name: vise-vfs replaces it).
/// s21 cars' table is staged at the same path; the catalogue, built over it, takes its place.
pub const CATALOGUE: &str = "stream/_shared/lights_and_vehicleinfo.zmt";
/// Where rebuilt files for vise-vfs's loose mount go, in a rebuilt folder and in the package.
pub const OVERRIDES: &str = "overrides";

pub use crate::vise::Staged;

/// Where VISE Manager moves a package it turns off: `packages/.disabled/<id>/`
/// (`mod_package.hpp`, `disabled_directory_name`).
pub const DISABLED: &str = ".disabled";

/// VISE's caps on a package's game-asset folders (`mod_package.hpp`, `package_within_caps`).
///
/// Past any of them VISE skips the whole package. The rest (manifest, stamp, script) stays far under
/// the core caps (256 files, 32 MiB).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caps {
    /// Regular files.
    pub files: usize,
    /// Their bytes, each path counted (a hard link twice).
    pub bytes: u64,
    /// Files and folders, the asset folders included.
    pub entries: usize,
}

/// The asset folders [`Caps`] cover (top level, any case).
pub const ASSET_DIRS: [&str; 6] = [
    "stream",
    "textures",
    "patches",
    "overrides",
    "tables",
    crate::write::ranges::DIR,
];

/// A GiB, as a shift.
const GIB_SHIFT: u32 = 30;

/// `max_package_asset_files`, `max_package_asset_bytes`, `max_package_asset_scan_entries`.
pub const VISE_CAPS: Caps = Caps {
    files: 4096,
    bytes: 2 << GIB_SHIFT,
    entries: 16384,
};

/// Room kept for what [`write()`] adds: the catalogue or the register fragment and its manifest,
/// the patch, and their folders.
const RESERVE_FILES: usize = 3;
const RESERVE_ENTRIES: usize = 8;
/// The patch's bytes: [`crate::vise::changeset`]'s limit of declarations keeps it far under.
const RESERVE_PATCH_BYTES: u64 = 1 << 20;

/// What did not fit in the package: a pack's folder (`stream/<pack>`), or one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    pub at: String,
    pub files: usize,
    pub bytes: u64,
}

impl std::fmt::Display for LeftOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: left out of the VISE packages ({} files, {} MiB): with it, any of the {} packages Autoport writes would pass VISE's cap of {} files, {} GiB or {} entries in {}, and VISE would skip the whole package",
            self.at,
            self.files,
            self.bytes >> crate::text::MIB_SHIFT,
            MAX_PACKAGES,
            VISE_CAPS.files,
            VISE_CAPS.bytes >> GIB_SHIFT,
            VISE_CAPS.entries,
            ASSET_DIRS.map(|d| format!("{d}/")).join(", ")
        )
    }
}

fn is_asset(rel: &str) -> bool {
    let top = rel.split('/').next().unwrap_or("");
    ASSET_DIRS.iter().any(|d| d.eq_ignore_ascii_case(top))
}

/// The unit kept or left out whole: an add-on car of a pack's `stream/.../addon/` folder (its
/// files share the start of its name, [`car_len`]), or a model of its other folders with its
/// levels of detail and sidecars ([`model_len`]), so a pack of many cars can spread over
/// packages; the rest of a pack's folder under `stream/` or `textures/`; all of `ranges/` and of
/// `tables/` (their manifests name their data files); else the file.
fn unit(rel: &str) -> &str {
    let Some((top, rest)) = rel.split_once('/') else {
        return rel;
    };
    if top == crate::write::ranges::DIR || top == vise::DIR {
        return top;
    }
    if top.eq_ignore_ascii_case("stream")
        && let Some((dir, name)) = rel.rsplit_once('/')
        && dir
            .rsplit('/')
            .next()
            .is_some_and(|d| d.eq_ignore_ascii_case("addon"))
        && let Some(n) = car_len(name)
    {
        return &rel[..dir.len() + 1 + n];
    }
    let streamed = top.eq_ignore_ascii_case("stream") || top.eq_ignore_ascii_case("textures");
    if streamed
        && let Some((dir, name)) = rel.rsplit_once('/')
        && let Some(n) = model_len(name)
    {
        return &rel[..dir.len() + 1 + n];
    }
    match rest.split_once('/') {
        Some((folder, _)) if streamed => &rel[..=top.len() + folder.len()],
        _ => rel,
    }
}

/// The kinds of file [`model_len`] groups by model: models, their textures and sidecars.
const MODEL_KINDS: [&str; 8] = ["zft", "ztd", "zdr", "zdd", "zbft", "dgtex", NEEDS, LIKE];

/// How long the name of the model is that the file `name` is part of: up to its first `.`, less
/// a level of detail (`_hi`, `_mid`, `+hi`). `None` for a file of another kind (a table).
fn model_len(name: &str) -> Option<usize> {
    let (stem, _) = name.split_once('.')?;
    let ext = name.rsplit('.').next()?;
    if !MODEL_KINDS.iter().any(|k| ext.eq_ignore_ascii_case(k)) {
        return None;
    }
    let base = ["_hi", "_mid", "+hi"]
        .iter()
        .find_map(|lod| stem.strip_suffix(lod))
        .unwrap_or(stem);
    (!base.is_empty()).then_some(base.len())
}

/// How long the name of the add-on car is that the file `name` of an `addon/` folder is part
/// of: a model or table of its set, a data file of a car copy, or a `.zbft`, `.needs` or `.like`
/// beside its model.
fn car_len(name: &str) -> Option<usize> {
    if !name.is_ascii() {
        return None;
    }
    let lower = name.to_ascii_lowercase();
    let base = [NEEDS, LIKE]
        .iter()
        .find_map(|x| lower.strip_suffix(&format!(".{x}")))
        .unwrap_or(&lower);
    let base = base
        .strip_suffix(".zbft")
        .map_or_else(|| base.to_owned(), |stem| format!("{stem}.zft"));
    crate::vise::changeset::addon_vehicle(&format!("addon/{base}")).map(|car| car.len())
}

/// Whether [`changeset::declare`](crate::vise::changeset::declare) may link the file a second
/// time (an add-on's part): it then counts twice.
fn may_link(rel: &str) -> bool {
    let p = Path::new(rel);
    p.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.eq_ignore_ascii_case("addon"))
        && p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| crate::vise::changeset::vehicle_of(&n.to_ascii_lowercase()).is_some())
}

/// Keeps `files` (in priority order) within `caps` less `reserve` bytes: each pack's folder whole,
/// or left out whole when it does not fit, so higher priority packs keep their place.
#[must_use]
pub fn fit(
    files: &[Staged],
    caps: Caps,
    reserve: u64,
    size: impl Fn(&Staged) -> u64,
) -> (Vec<Staged>, Vec<LeftOut>) {
    let mut units: Vec<(&str, Vec<&Staged>)> = Vec::new();
    // where each unit is in `units`: one lookup per file, however many packs
    let mut index = BTreeMap::new();
    for f in files {
        let u = unit(&f.rel);
        let i = *index.entry(u).or_insert_with(|| {
            units.push((u, Vec::new()));
            units.len() - 1
        });
        units[i].1.push(f);
    }
    let mut dirs = std::collections::BTreeSet::new();
    let (mut n, mut bytes, mut entries) = (RESERVE_FILES, reserve, RESERVE_ENTRIES);
    let (mut kept, mut out) = (Vec::new(), Vec::new());
    for (u, group) in units {
        let (mut un, mut ub, mut new_dirs) = (0, 0u64, Vec::new());
        for f in group.iter().filter(|f| is_asset(&f.rel)) {
            let times = if may_link(&f.rel) { 2 } else { 1 };
            un += times;
            ub += size(f) * times as u64;
            let mut at = f.rel.as_str();
            while let Some((dir, _)) = at.rsplit_once('/') {
                if !dirs.contains(dir) && !new_dirs.contains(&dir) {
                    new_dirs.push(dir);
                }
                at = dir;
            }
        }
        let fits = n + un <= caps.files
            && bytes + ub <= caps.bytes
            && entries + un + new_dirs.len() <= caps.entries;
        if fits {
            n += un;
            bytes += ub;
            entries += un + new_dirs.len();
            dirs.extend(new_dirs);
            kept.extend(group.into_iter().cloned());
        } else {
            out.push(LeftOut {
                at: u.to_owned(),
                files: group.len(),
                bytes: group.iter().map(|f| size(f)).sum(),
            });
        }
    }
    (kept, out)
}

/// The files of every kept, ready vise-vfs component, in priority order: [`stage`] of [`cars`].
#[must_use]
pub fn collect(fs: &dyn Files, packs: &[Pack], plan: &Plan) -> Vec<Staged> {
    stage(&cars(fs, packs, plan))
}

/// The kept components' cars ([`Plan::cars`]), in priority order, each with the files of its
/// component the package stages (`assets`; none when it [`stages`] nothing).
#[must_use]
pub fn cars(fs: &dyn Files, packs: &[Pack], plan: &Plan) -> Vec<Car> {
    let mut out = Vec::new();
    let kept = (plan.kept.iter()).filter_map(|at| packs.get(at.pack)?.components.get(at.component));
    let chosen = StagedCopy::chosen(kept.filter(|c| stages(c)));
    for &at in &plan.kept {
        let pack = &packs[at.pack];
        let c = &pack.components[at.component];
        let mut files = if stages(c) {
            let folder = short_folder(&pack.id);
            let mut files = assets(fs, c, &folder);
            if let (Some(own), Some(chosen)) = (&c.staged, chosen) {
                files.extend(staged_assets(fs, chosen, &own.at, &folder));
            }
            files.extend(loose_assets(c));
            files
        } else {
            Vec::new()
        };
        // the models of its cars another pack replaces first ([`Plan::dropped`])
        let dropped: Vec<&str> = plan
            .dropped
            .iter()
            .filter(|d| d.at == at)
            .map(|d| d.stock.as_str())
            .collect();
        if !dropped.is_empty() {
            files.retain(|f| {
                let name = f.name.rsplit('/').next().unwrap_or(&f.name);
                model_len(name)
                    .is_none_or(|n| !dropped.iter().any(|m| m.eq_ignore_ascii_case(&name[..n])))
            });
        }
        out.extend(plan.cars(at).iter().cloned().map(|mut car| {
            car.assets.clone_from(&files);
            car
        }));
    }
    out
}

/// The package's files from `cars` (priority order).
///
/// Each car's whole files, by their place in the package; of two at one place, the first keeps it. Parts of files and archive entries are
/// not staged (vise-vfs takes whole files).
#[must_use]
pub fn stage(cars: &[Car]) -> Vec<Staged> {
    let mut out: Vec<Staged> = Vec::new();
    let mut taken = std::collections::BTreeSet::new();
    for n in cars.iter().flat_map(|c| &c.assets) {
        let Asset::File {
            path, offset: 0, ..
        } = &n.asset
        else {
            continue;
        };
        if taken.insert(n.name.as_str()) {
            out.push(Staged {
                src: path.clone(),
                rel: n.name.clone(),
            });
        }
    }
    out
}

/// The files of component `c` the package stages, named by their place in it: `stream/<folder>/`
/// and `textures/<folder>/` for the pack's own (`folder`: the pack's), `overrides/` for files
/// rebuilt for vise-vfs's loose mount (a path as the game opens it, the same for every pack).
fn assets(fs: &dyn Files, c: &Component, folder: &str) -> Vec<Named> {
    // vise-vfs streams every file of a `stream` folder; of others, only the models.
    // files Autoport built for it: all of them (but its own bookkeeping, `.inputs` ...)
    let built = |rel: &Path| !rel.to_string_lossy().starts_with('.');
    let wanted = |f: &Path, rel: &Path| match c.format {
        _ if c.built.is_some() => built(rel),
        // V resources beside the game's ones (RSC7) are no use to vise-vfs.
        Format::ViseStream => !crate::read::scan::is_v_resource(fs, f),
        Format::CzftReplace => {
            rel.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zft"))
                && !crate::read::scan::names_part(rel, "new")
        }
        // One folder each (a sub-folder is a component of its own).
        Format::LooseModels => {
            rel.parent() == Some(Path::new("")) && crate::read::scan::is_resource(fs, f)
        }
        Format::ViseTextures => {
            rel.parent() == Some(Path::new(""))
                && rel
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("dgtex"))
        }
        _ => false,
    };
    let root = c.built.as_ref().unwrap_or(&c.path);
    let mut out = Vec::new();
    for f in crate::files::files_under(fs, root) {
        let Ok(rel) = f.strip_prefix(root) else {
            continue;
        };
        if !wanted(&f, rel) {
            continue;
        }
        let rel: Vec<String> = rel.components().map(crate::read::scan::part_name).collect();
        let name = if c.built.is_some() && rel.first().is_some_and(|t| t == OVERRIDES) {
            rel.join("/")
        } else {
            // vise-textures reads `textures/`, vise-vfs `stream/`
            let top = if c.format == Format::ViseTextures
                || f.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("dgtex"))
            {
                "textures"
            } else {
                "stream"
            };
            format!("{top}/{folder}/{}", rel.join("/"))
        };
        let len = fs.meta(&f).map_or(0, |m| m.len);
        out.push(Named {
            name,
            asset: Asset::File {
                path: f,
                offset: 0,
                len,
            },
        });
    }
    out
}

/// The files of the copy `chosen` (of all kept packs' copies, [`StagedCopy::chosen`]) that a
/// component with a copy of its own stages, its folder `at` below the pack's root, as its pack's plugin would put them in place:
/// those of the component's folder in `stream/<folder>/`, the rest of the `mods/` mount vise-vfs
/// serves in `overrides/`, but the handling table, whose rows go in the shared tables
/// (`copies.rs`). Each pack's component stages the same files, so the packs' copies of the
/// catalogue give the same rows once ([`own_rows`]).
fn staged_assets(fs: &dyn Files, chosen: &StagedCopy, at: &Path, folder: &str) -> Vec<Named> {
    let copy = StagedCopy {
        at: at.to_path_buf(),
        ..chosen.clone()
    };
    let (dir, mount) = (copy.dir(), copy.mount());
    let mut out = Vec::new();
    for f in crate::files::files_under(fs, &mount) {
        let placed = |from: &Path| f.strip_prefix(from).ok().and_then(staged::placed);
        let Some(rel) = placed(&mount) else {
            continue;
        };
        let name = match placed(&dir) {
            Some(in_stream) => format!("stream/{folder}/{}", in_stream.join("/")),
            None if is_handling(&rel) => continue,
            None => format!("{OVERRIDES}/{}", rel.join("/")),
        };
        let len = fs.meta(&f).map_or(0, |m| m.len);
        out.push(Named {
            name,
            asset: Asset::File {
                path: f,
                offset: 0,
                len,
            },
        });
    }
    out
}

/// The whole game files of component `c` ([`Component::loose`]), by their path under `overrides/`
/// (vise-vfs's loose mount, as the pack's installer would place them in `mods/`).
fn loose_assets(c: &Component) -> impl Iterator<Item = Named> + '_ {
    c.loose.iter().map(|l| Named {
        name: format!("{OVERRIDES}/{}", l.at.join("/")),
        asset: Asset::File {
            path: l.path.clone(),
            offset: 0,
            len: l.len,
        },
    })
}

/// Whether `rel`, a path below the `mods/` mount, is the handling table ([`staged::HANDLING`]).
fn is_handling(rel: &[String]) -> bool {
    rel.len() == staged::HANDLING.len()
        && rel
            .iter()
            .zip(staged::HANDLING)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Whether the component's files go in the package (a ready vise-vfs or carloader folder, or
/// resources rebuilt for it).
#[must_use]
pub fn stages(c: &Component) -> bool {
    c.support == Support::Ready
        && (c.built.is_some()
            || matches!(
                c.format,
                Format::ViseStream
                    | Format::CzftReplace
                    | Format::LooseModels
                    | Format::ViseTextures
            ))
}

pub use crate::vise::{LIKE, NEEDS};
/// vise-vfs's most texture keys in one `.needs` sidecar.
pub const MAX_NEEDS: usize = 4096;
/// A `.needs` sidecar (vise-vfs) beside each staged model of a pack with stock textures to hold.
///
/// The pack's kept components name them (`Component::requests`). By its place in the package:
/// every key of the pack, one a line. A loose model has no texture list of its own; the sidecar
/// adds to the one vise-vfs keeps. A pack with more than [`MAX_NEEDS`] keys gets none.
#[must_use]
pub fn needs(packs: &[Pack], plan: &Plan, files: &[Staged]) -> BTreeMap<String, Vec<u8>> {
    // each pack's keys, by its folder under `stream/`
    let mut keys: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for at in &plan.kept {
        let pack = &packs[at.pack];
        let requests = &pack.components[at.component].requests;
        if requests.is_empty() {
            continue;
        }
        let k = keys.entry(short_folder(&pack.id)).or_default();
        for &n in requests {
            if !k.contains(&n) {
                k.push(n);
            }
        }
    }
    let lists: BTreeMap<String, Vec<u8>> = keys
        .into_iter()
        .filter(|(_, k)| k.len() <= MAX_NEEDS)
        .map(|(folder, k)| {
            (
                folder,
                k.iter()
                    .fold(String::new(), |mut s, n| {
                        writeln!(s, "{n:016x}").ok();
                        s
                    })
                    .into_bytes(),
            )
        })
        .collect();
    let mut out = BTreeMap::new();
    for f in files {
        let model = Path::new(&f.rel).extension().is_some_and(|e| {
            crate::vise::SIDECAR_MODELS
                .iter()
                .any(|m| e.eq_ignore_ascii_case(m))
        });
        let list = f
            .rel
            .strip_prefix("stream/")
            .and_then(|r| r.split_once('/'))
            .and_then(|(folder, _)| lists.get(folder));
        if model && let Some(list) = list {
            out.insert(format!("{}.{NEEDS}", f.rel), list.clone());
        }
    }
    out
}

/// Hex digits of the SHA-256 of a made file's place in the package, its name in the cache.
const MADE_NAME_HEX: usize = 16;

/// Files Autoport makes for the package (`files`, by their place in it).
///
/// Kept in the cache folder `dir` for the package to link: the changes that bring `dir` to them (a file whose bytes differ
/// written, one no longer made removed, the rest left alone so the package stays unchanged) and
/// the files to stage.
#[must_use]
pub fn made(
    fs: &dyn Files,
    files: &BTreeMap<String, Vec<u8>>,
    dir: &Path,
) -> (Changes, Vec<Staged>) {
    let name = |rel: &str| {
        let mut n = sha256_hex(rel.as_bytes());
        n.truncate(MADE_NAME_HEX);
        n
    };
    let names: Vec<String> = files.keys().map(|rel| name(rel)).collect();
    let mut ops: Vec<Op> = fs
        .list(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_none_or(|n| !names.iter().any(|m| m == n))
        })
        .map(Op::Remove)
        .collect();
    let mut staged = Vec::with_capacity(files.len());
    for ((rel, bytes), n) in files.iter().zip(names) {
        let at = dir.join(n);
        if fs.read(&at).ok().as_deref() != Some(bytes.as_slice()) {
            ops.push(Op::Write {
                at: at.clone(),
                bytes: bytes.clone().into(),
            });
        }
        staged.push(Staged {
            src: at,
            rel: rel.clone(),
        });
    }
    (Changes::of(ops), staged)
}

/// Letters of a pack's name in its folder's name.
const FOLDER_SLUG: usize = 16;

/// A short folder name per pack (VISE skips files whose path passes 250 bytes): the first letters
/// of the pack's settings key and its hash.
fn short_folder(pack_id: &str) -> String {
    let key = plan::pack_stem(pack_id);
    let key = key.trim_start_matches("pack_");
    let (slug, hash) = key.rsplit_once('_').unwrap_or(("", key));
    let slug: String = slug.chars().take(FOLDER_SLUG).collect();
    format!("{}_{hash}", slug.trim_end_matches('_'))
}

/// The manifest of a package of `count` files, which runs `script` when it has one.
fn manifest(id: &str, count: usize, script: Option<&str>) -> String {
    let mut m = serde_json::json!({
        (ViseModKey::Schema.as_str()): "vise.mod.v1",
        (ViseModKey::Id.as_str()): id,
        (ViseModKey::Name.as_str()): format!("Autoport{}", id.strip_prefix(ID).unwrap_or_default().replace('-', " ")),
        (ViseModKey::Version.as_str()): env!("CARGO_PKG_VERSION"),
        (ViseModKey::Description.as_str()): format!("{count} files from the car packs Autoport loads; rebuilt when they change"),
    });
    if script.is_some() {
        m[ViseModKey::Entry.as_str()] = spawn_menu::ENTRY.into();
    }
    m.to_string()
}

/// The package's Luau: its entry (`spawn_menu.rs`), and the modules the entry requires by their
/// path in the package (`runtime.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Luau {
    pub entry: String,
    pub modules: Vec<(String, String)>,
}

/// What [`write()`] did: files hard-linked, and files it had to copy (and why linking failed).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Written {
    pub linked: usize,
    pub copied: usize,
    pub copied_bytes: u64,
    /// Why the first link failed, when any did.
    pub link_error: Option<String>,
    /// The package already held these files, unchanged: nothing was written.
    pub unchanged: bool,
    /// Add-ons that went into the vehicle catalogue.
    pub addons: Vec<String>,
    /// Add-on files or sets left out, with why.
    pub refused: Vec<String>,
    /// What did not fit in any package (VISE's caps).
    pub left_out: Vec<LeftOut>,
    /// How many packages the files went in ([`id_of`]).
    pub packages: usize,
    /// VISE Manager turned the package off (`packages/.disabled/autoport/`): nothing was written.
    pub disabled: bool,
    /// Lines for the log: game files several packs change, merged (`overlay.rs`); files of one
    /// game entry left out but the first, and tables staged by their names (`entries.rs`).
    pub merged: Vec<String>,
    /// Lines for the log: the vehicle catalogues packs ship whole, taken as their own rows.
    pub catalogues: Vec<String>,
}

/// The file in the package recording what it was built from.
const STAMP: &str = ".autoport-stamp";

/// Each file's place, source, size and time, the manifest and the script: equal stamps, equal
/// packages.
fn stamp(host: &dyn Files, manifest: &str, files: &[Staged], script: Option<&str>) -> String {
    let mut out = manifest.to_owned();
    out.push('\n');
    if let Some(s) = script {
        writeln!(out, "{}\t{}", spawn_menu::ENTRY, sha256_hex(s.as_bytes())).ok();
    }
    for f in files {
        let m = host.meta(&f.src).ok();
        writeln!(
            out,
            "{}\t{}\t{}\t{}",
            f.rel,
            f.src.display(),
            m.map_or(0, |m| m.len),
            m.map_or(0, |m| m.modified_nanos())
        )
        .ok();
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    crate::write::apply::hex(&sha2::Sha256::digest(bytes))
}

/// The package's changes and what they make; the counts of links and copies come from applying
/// them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Package {
    pub changes: Changes,
    /// The last folders of earlier packages, left by the swaps: their removal may fail.
    pub leftover: Vec<PathBuf>,
    pub written: Written,
}

/// Writes the package into `packages` (VISE's `packages` folder) as `packages/autoport/`, or
/// removes it when `files` is empty: [`package()`], applied.
///
/// # Errors
/// A host error; the previous package then stays as it was.
pub fn write(
    host: &dyn Host,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    script: Option<&Luau>,
) -> io::Result<Written> {
    let p = package(host, packages, files, catalogue, script);
    let applied = host.apply(&p.changes)?;
    if !p.leftover.is_empty() {
        // removed again at the next write
        host.apply(&Changes {
            ops: p.leftover.into_iter().map(Op::Remove).collect(),
            undo: Vec::new(),
        })
        .ok();
    }
    Ok(Written {
        linked: applied.linked,
        copied: applied.copied,
        copied_bytes: applied.copied_bytes,
        link_error: applied.link_error,
        ..p.written
    })
}

/// How many packages Autoport writes at most: [`ID`], then `autoport-2` and on.
pub const MAX_PACKAGES: usize = 8;

/// The id, and folder, of package `n` (from 0): [`ID`], then `autoport-2` and on.
#[must_use]
pub fn id_of(n: usize) -> String {
    if n == 0 {
        ID.to_owned()
    } else {
        format!("{ID}-{}", n + 1)
    }
}

/// The end of a package line when the files went in several packages ([`Written::packages`]).
#[must_use]
pub fn spread(packages: usize) -> String {
    if packages > 1 {
        format!(
            ", in {packages} packages ({ID} to {}); one would pass VISE's caps",
            id_of(packages - 1)
        )
    } else {
        String::new()
    }
}

/// What writing the packages changes in `packages`: each is built beside the old one and swapped
/// in.
///
/// Touches nothing else there, and nothing at all when VISE Manager turned [`ID`] off
/// ([`DISABLED`]); another package it turned off stays as it is. What does not fit in one package
/// within VISE's caps goes in the next ([`id_of`]), up to [`MAX_PACKAGES`]; packs past them all
/// are left out ([`fit`]).
///
/// Add-on sets among `files` get their declarations (`changeset.rs`). With `catalogue`, only
/// those whose catalogue rows go in are declared and staged, the rows in the register fragment
/// (`tables/`) or in the table staged as [`CATALOGUE`]; without, they are declared with no
/// catalogue rows (no car). `script` is the package's Luau, its entry and modules ([`Luau`]). The
/// patch, the scripts and the tables go in [`ID`]; an add-on's second links go with its files.
#[must_use]
pub fn package(
    host: &dyn Files,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    script: Option<&Luau>,
) -> Package {
    packaged(host, packages, files, catalogue, script, VISE_CAPS)
}

/// [`package()`] within `caps`.
fn packaged(
    host: &dyn Files,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    script: Option<&Luau>,
    caps: Caps,
) -> Package {
    if host.exists(&packages.join(DISABLED).join(ID)) {
        return Package {
            written: Written {
                disabled: true,
                ..Written::default()
            },
            ..Package::default()
        };
    }
    let reserve = catalogue.map_or(0, |c| c.decoded.len() as u64) + RESERVE_PATCH_BYTES;
    let (bins, left_out) = bins(files, caps, reserve, |f| {
        host.meta(&f.src).map_or(0, |m| m.len)
    });
    let mut p = fitted(host, packages, &bins, catalogue, script);
    p.written.left_out = left_out;
    p
}

/// `files` in packages within `caps`, the first less `reserve` bytes and the others less
/// [`RESERVE_PATCH_BYTES`]: each takes ([`fit`]) what the ones before left out, up to
/// [`MAX_PACKAGES`]. And what none took.
///
/// `tables/` and `ranges/` go first, so in the first package: what [`write()`] writes in place of
/// their files (the register fragment with the add-ons' rows) can be larger than what is staged,
/// and only the first package's reserve counts the catalogue.
fn bins(
    files: &[Staged],
    caps: Caps,
    reserve: u64,
    size: impl Fn(&Staged) -> u64,
) -> (Vec<Vec<Staged>>, Vec<LeftOut>) {
    let written = |f: &&Staged| {
        let u = unit(&f.rel);
        u == vise::DIR || u == crate::write::ranges::DIR
    };
    let files: Vec<Staged> = files
        .iter()
        .filter(written)
        .chain(files.iter().filter(|f| !written(f)))
        .cloned()
        .collect();
    let files = files.as_slice();
    let (first, mut out) = fit(files, caps, reserve, &size);
    let mut bins = vec![first];
    while !out.is_empty() && bins.len() < MAX_PACKAGES {
        let units: std::collections::BTreeSet<&str> = out.iter().map(|l| l.at.as_str()).collect();
        let rest: Vec<Staged> = files
            .iter()
            .filter(|f| units.contains(unit(&f.rel)))
            .cloned()
            .collect();
        let (next, still) = fit(&rest, caps, RESERVE_PATCH_BYTES, &size);
        if next.is_empty() {
            break;
        }
        bins.push(next);
        out = still;
    }
    (bins, out)
}

/// What goes in one package.
#[derive(Default)]
struct Contents<'a> {
    files: Vec<Staged>,
    /// Second links of add-on files (`changeset.rs`).
    links: Vec<Staged>,
    /// Files written in place of those staged, or beside them.
    writes: Writes,
    patch: Option<String>,
    script: Option<&'a str>,
}

/// [`package()`] for files within VISE's caps: `bins[n]` in package [`id_of`] `n`, the packages
/// past them removed.
fn fitted(
    host: &dyn Files,
    packages: &Path,
    bins: &[Vec<Staged>],
    catalogue: Option<&crate::write::catalogue::Stock>,
    script: Option<&Luau>,
) -> Package {
    let all = bins.concat();
    let from = if all.is_empty() { 0 } else { bins.len() };
    let removed: Vec<Op> = (from..MAX_PACKAGES)
        .flat_map(|n| folders(packages, &id_of(n)))
        .filter(|d| host.exists(d))
        .map(Op::Remove)
        .collect();
    if all.is_empty() {
        return Package {
            written: Written {
                unchanged: removed.is_empty(),
                ..Written::default()
            },
            changes: Changes {
                ops: removed,
                undo: Vec::new(),
            },
            ..Package::default()
        };
    }
    let Catalogued {
        declared,
        tables,
        addons,
        log,
        files,
    } = catalogued(host, &all, catalogue);
    let mut contents = shared_out(bins, files, tables, declared.links);
    contents[0].patch = declared.patch;
    contents[0].script = script.map(|s| s.entry.as_str());
    contents[0].writes.extend(
        script
            .into_iter()
            .flat_map(|s| &s.modules)
            .map(|(rel, text)| (rel.clone(), text.clone().into_bytes())),
    );
    let (mut ops, mut swaps, mut undo, mut leftover) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (n, c) in contents.into_iter().enumerate() {
        let id = id_of(n);
        if n > 0 && host.exists(&packages.join(DISABLED).join(&id)) {
            continue;
        }
        if let Some((built, swap, old)) = built(host, packages, &id, c) {
            ops.extend(built);
            swaps.extend(swap.ops);
            undo.extend(swap.undo);
            leftover.push(old);
        }
    }
    let unchanged = ops.is_empty() && removed.is_empty();
    ops.extend(swaps);
    ops.extend(removed);
    Package {
        changes: Changes { ops, undo },
        leftover,
        written: Written {
            addons,
            refused: declared.refused,
            catalogues: log,
            unchanged,
            packages: bins.len(),
            ..Written::default()
        },
    }
}

/// A package's folder, the one it is built in, and the one the old is moved to.
fn folders(packages: &Path, id: &str) -> [PathBuf; 3] {
    [
        packages.join(id),
        packages.join(format!(".{id}.part")),
        packages.join(format!(".{id}.old")),
    ]
}

/// What goes in each package: its bin's `files`, the `links` of their files and the `tables` in
/// place of one of them (else in the first).
fn shared_out<'a>(
    bins: &[Vec<Staged>],
    files: Vec<Staged>,
    tables: Writes,
    links: Vec<Staged>,
) -> Vec<Contents<'a>> {
    let mut by_rel = BTreeMap::new();
    let mut by_src = BTreeMap::new();
    for (n, bin) in bins.iter().enumerate() {
        for f in bin {
            by_rel.insert(f.rel.as_str(), n);
            by_src.insert(f.src.as_path(), n);
        }
    }
    let mut out: Vec<Contents<'_>> = bins.iter().map(|_| Contents::default()).collect();
    for f in files {
        out[by_rel.get(f.rel.as_str()).copied().unwrap_or(0)]
            .files
            .push(f);
    }
    for l in links {
        out[by_src.get(l.src.as_path()).copied().unwrap_or(0)]
            .links
            .push(l);
    }
    for (rel, bytes) in tables {
        out[by_rel.get(rel.as_str()).copied().unwrap_or(0)]
            .writes
            .push((rel, bytes));
    }
    out
}

/// The ops that build package `id` from `c` beside the old one, its swap, and where the old one
/// goes; `None` when it already holds them.
fn built(
    host: &dyn Files,
    packages: &Path,
    id: &str,
    c: Contents<'_>,
) -> Option<(Vec<Op>, Changes, PathBuf)> {
    let [dest, work, old] = folders(packages, id);
    let manifest = manifest(id, c.files.len(), c.script);
    let mut stamp = stamp(host, &manifest, &c.files, c.script);
    for (rel, t) in &c.writes {
        writeln!(stamp, "{rel}\t{}", sha256_hex(t)).ok();
    }
    if host
        .read_string(&dest.join(STAMP))
        .is_ok_and(|s| s == stamp)
        && c.files.iter().all(|f| host.is_file(&dest.join(&f.rel)))
    {
        return None;
    }
    let mut ops = vec![
        Op::Remove(work.clone()),
        Op::Remove(old.clone()),
        Op::Dir(work.clone()),
    ];
    // s21's table, when the catalogue built over it is written in its place, and the register
    // fragment and manifest, when the add-ons' fragment is added to them
    let replaced = |f: &&Staged| c.writes.iter().any(|(rel, _)| *rel == f.rel);
    for f in c.files.iter().filter(|f| !replaced(f)).chain(&c.links) {
        ops.push(Op::Link {
            at: work.join(&f.rel),
            from: f.src.clone(),
        });
    }
    let named = [
        (
            crate::vise::changeset::PATCH,
            c.patch.map(String::into_bytes),
        ),
        (spawn_menu::ENTRY, c.script.map(|s| s.as_bytes().to_vec())),
        ("vise.mod.json", Some(manifest.into_bytes())),
        (STAMP, Some(stamp.into_bytes())),
    ];
    let writes = c.writes.into_iter().chain(
        named
            .into_iter()
            .filter_map(|(rel, b)| Some((rel.to_owned(), b?))),
    );
    for (rel, bytes) in writes {
        ops.push(Op::Write {
            at: work.join(rel),
            bytes: bytes.into(),
        });
    }
    Some((ops, swap(host, Vec::new(), [work, dest, old.clone()]), old))
}

/// Files the package writes in place of those staged: by their path in it.
type Writes = Vec<(String, Vec<u8>)>;

/// Why the add-ons' register fragment does not go in, or the register is not built over a pack's.
#[derive(Debug)]
enum RegisterError {
    /// A staged file does not read.
    Read(io::Error),
    Fragment(crate::write::s21build::Error),
    /// The staged manifest is no JSON object.
    Manifest,
    /// A pack's catalogue is no loose resource, or the one built over it does not make one.
    Loose(anyhow::Error),
    /// A pack's catalogue is shorter than its header says.
    CutShort,
}

impl std::fmt::Display for RegisterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(e) => write!(f, "{e}"),
            Self::Fragment(e) => write!(f, "{e}"),
            Self::Manifest => write!(f, "{}/{}: no JSON object", vise::DIR, vise::MANIFEST),
            Self::Loose(e) => write!(f, "{e:#}"),
            Self::CutShort => f.write_str("the catalogue is cut short"),
        }
    }
}

/// A loose resource's two size words.
const SIZE_WORDS: std::ops::Range<usize> = 8..16;

/// The bytes of the file staged at `rel` among `files`, when one is.
fn staged_bytes(
    host: &dyn Files,
    files: &[Staged],
    rel: &str,
) -> Result<Option<Vec<u8>>, RegisterError> {
    files
        .iter()
        .find(|f| f.rel == rel)
        .map(|f| host.read(&f.src).map(Vec::from))
        .transpose()
        .map_err(RegisterError::Read)
}

/// The register fragment staged among `files` (the cars' records) with `fragments` (the add-ons'
/// rows) after it, and the manifest naming it (a new one when none is staged).
fn register_writes(
    host: &dyn Files,
    files: &[Staged],
    fragments: Vec<Vec<u8>>,
) -> Result<Writes, RegisterError> {
    let data = format!("{}/{}", vise::DIR, vise::REGISTER_DATA);
    let at = format!("{}/{}", vise::DIR, vise::MANIFEST);
    let fragments: Vec<Vec<u8>> = staged_bytes(host, files, &data)?
        .into_iter()
        .chain(fragments)
        .collect();
    let one =
        crate::write::s21build::register::combine(&fragments).map_err(RegisterError::Fragment)?;
    let manifest = staged_bytes(host, files, &at)?;
    let json = vise::with_register(manifest.as_deref()).ok_or(RegisterError::Manifest)?;
    Ok(vec![(data, one), (at, json)])
}

/// The vehicle catalogues packs ship whole among the staged files, as their own rows.
#[derive(Debug, Default)]
struct OwnRows {
    /// The `S21REG01` pieces of their own records, each once.
    pieces: Vec<Vec<u8>>,
    /// The folders (paths in the package) of those that gave rows: their add-ons need no donor.
    folders: Vec<String>,
    /// Those taken as rows, no longer staged whole.
    taken: Vec<String>,
    /// Lines for the log.
    log: Vec<String>,
    /// The first that changes the game's records: when vise-vfs would merge a register, which
    /// would replace it, the register is built over it instead ([`over_changed`]).
    changes: Option<Changing>,
}

/// A vehicle catalogue a pack ships whole that changes the game's records: its file, and the
/// records it adds as an `S21REG01` piece (they are in it).
#[derive(Debug)]
struct Changing {
    file: Staged,
    piece: Option<Vec<u8>>,
}

impl OwnRows {
    /// Whether add-on `vehicle` has its rows in a catalogue its pack ships: one of its files is
    /// in that catalogue's folder.
    fn covers(&self, files: &[Staged], vehicle: &str) -> bool {
        files.iter().any(|f| {
            crate::vise::changeset::addon_vehicle(&f.rel).is_some_and(|v| v == vehicle)
                && self.folders.iter().any(|d| {
                    f.rel
                        .strip_prefix(d.as_str())
                        .is_some_and(|r| r.starts_with('/'))
                })
        })
    }
}

/// Whether the file staged at `rel` is a vehicle catalogue a pack ships whole in its stream folder
/// (not [`CATALOGUE`]).
fn ships_register(rel: &str) -> bool {
    rel != CATALOGUE
        && rel
            .rsplit('/')
            .next()
            .is_some_and(|name| name.eq_ignore_ascii_case(vise::REGISTER_FILE))
}

/// The vehicle catalogues among `files` that packs ship whole in their stream folders (not
/// [`CATALOGUE`]), as their own records over the game's (`stock`, decoded): those it adds go in
/// the register fragment, and the catalogue is no longer staged whole. One that changes the
/// game's records, adds none or does not read stays whole; of those that change the game's
/// records only the first, the others left out.
fn own_rows(host: &dyn Files, files: &[Staged], stock: &[u8]) -> OwnRows {
    let mut out = OwnRows::default();
    for f in files {
        let Some((folder, _)) = f.rel.rsplit_once('/').filter(|_| ships_register(&f.rel)) else {
            continue;
        };
        let read = host.read(&f.src).map_err(|e| e.to_string());
        let rows = read.and_then(|pack| {
            let catalogues = crate::write::s21build::psin_diff::Against { stock, pack: &pack };
            crate::write::czft::catalogue(catalogues, &f.rel).map_err(|e| e.to_string())
        });
        let c = match rows {
            Ok(c) => c,
            Err(e) => {
                out.log.push(format!("{}: staged whole; {e}", f.rel));
                continue;
            }
        };
        let piece = match (c.piece, c.changed) {
            (Some(piece), 0) => piece,
            (None, 0) => {
                out.log
                    .push(format!("{}: staged whole; it adds no records", f.rel));
                continue;
            }
            (piece, changed) => {
                out.log.push(format!(
                    "{}: staged whole; it changes {changed} of the game's records",
                    f.rel
                ));
                if let Some(first) = &out.changes {
                    // one whole register loads: the first pack's
                    out.log.push(format!(
                        "{}: left out; {} changes the game's records too, and loads",
                        f.rel, first.file.rel
                    ));
                    out.taken.push(f.rel.clone());
                    continue;
                }
                // its add-ons' records are in it
                if piece.is_some() {
                    out.folders.push(folder.to_owned());
                }
                out.changes = Some(Changing {
                    file: f.clone(),
                    piece,
                });
                continue;
            }
        };
        out.log.extend(c.log);
        if !out.pieces.contains(&piece) {
            out.pieces.push(piece);
        }
        out.folders.push(folder.to_owned());
        out.taken.push(f.rel.clone());
    }
    out
}

/// The register built over `base`, a catalogue a pack ships that changes the game's records, with
/// the staged register fragment and `fragments` merged in, written in its place: vise-vfs's merged
/// register, made of the game's and the fragments, would replace it. The staged fragment and the
/// manifest's `register` are taken out (the manifest too, when nothing else is in it). With nothing
/// to merge nothing is written, and the base loads as it is. When the register can't be built over
/// it, the base stays whole and its own new records join `fragments` for vise-vfs
/// ([`register_writes`]).
fn over_changed(
    host: &dyn Files,
    files: &[Staged],
    base: Changing,
    fragments: Vec<Vec<u8>>,
    own: &mut OwnRows,
) -> Result<Writes, RegisterError> {
    let data = format!("{}/{}", vise::DIR, vise::REGISTER_DATA);
    let all: Vec<Vec<u8>> = staged_bytes(host, files, &data)?
        .into_iter()
        .chain(fragments.iter().cloned())
        .collect();
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let rel = &base.file.rel;
    match built_over(host, files, &base.file, &all) {
        Ok((writes, taken)) => {
            own.log.push(format!(
                "{rel}: the register built over it with {} register fragments, staged whole in place of vise-vfs's merged one",
                all.len()
            ));
            own.taken.extend(taken);
            Ok(writes)
        }
        Err(e) => {
            own.log.push(format!(
                "{rel}: vise-vfs's merged register replaces it; the register not built over it: {e}"
            ));
            let fragments: Vec<Vec<u8>> = fragments.into_iter().chain(base.piece).collect();
            register_writes(host, files, fragments)
        }
    }
}

/// [`over_changed`]'s register built over `base` with `fragments`, and the manifest without the
/// register: the files written, and the staged ones taken out.
fn built_over(
    host: &dyn Files,
    files: &[Staged],
    base: &Staged,
    fragments: &[Vec<u8>],
) -> Result<(Writes, Vec<String>), RegisterError> {
    let file = host.read(&base.src).map_err(RegisterError::Read)?;
    let (virt, body) = read_loose(&file).map_err(RegisterError::Loose)?;
    let decoded = usize::try_from(virt)
        .ok()
        .and_then(|v| body.get(..v))
        .ok_or(RegisterError::CutShort)?;
    let merged = crate::write::s21build::register::merge(decoded, fragments)
        .map_err(RegisterError::Fragment)?;
    let words = file.get(SIZE_WORDS).ok_or(RegisterError::CutShort)?;
    let table = loose_resource(words, &merged, None).map_err(RegisterError::Loose)?;
    let mut writes = vec![(base.rel.clone(), table)];
    let data = format!("{}/{}", vise::DIR, vise::REGISTER_DATA);
    let at = format!("{}/{}", vise::DIR, vise::MANIFEST);
    let mut taken = Vec::new();
    if files.iter().any(|f| f.rel == data) {
        taken.push(data);
    }
    if let Some(manifest) = staged_bytes(host, files, &at)? {
        match vise::without_register(&manifest) {
            Some(json) => writes.push((at, json)),
            None => taken.push(at),
        }
    }
    Ok((writes, taken))
}

/// The catalogue rows of the add-ons `vehicles` among `files`, over the game's `stock`.
struct Rows {
    /// The files written for them.
    writes: Writes,
    /// The add-ons that went in, and those refused with why.
    built: crate::write::catalogue::Built,
    /// The catalogues packs ship whole, taken as their rows ([`own_rows`]).
    own: OwnRows,
}

/// [`Rows`]: in a register fragment, the rows of the catalogues packs ship ([`own_rows`]) for their
/// add-ons and rows cloned from a donor for the rest; or, when the register is staged whole
/// ([`CATALOGUE`]), in that table, cloned from a donor.
fn rows(
    host: &dyn Files,
    files: &[Staged],
    stock: &crate::write::catalogue::Stock,
    vehicles: &[String],
) -> Rows {
    let whole = files.iter().any(|f| f.rel == CATALOGUE);
    let mut own = if whole {
        OwnRows::default()
    } else {
        own_rows(host, files, &stock.decoded)
    };
    let (covered, rest): (Vec<String>, Vec<String>) =
        vehicles.iter().cloned().partition(|v| own.covers(files, v));
    let mut built = if whole {
        stock.build(&rest)
    } else {
        stock.fragment(&rest)
    };
    let file = built.file.take();
    let writes = if whole {
        file.map(|file| Ok(vec![(CATALOGUE.to_owned(), file)]))
    } else {
        let fragments: Vec<Vec<u8>> = std::mem::take(&mut own.pieces)
            .into_iter()
            .chain(file)
            .collect();
        match own.changes.take() {
            Some(base) => Some(over_changed(host, files, base, fragments, &mut own)),
            None => (!fragments.is_empty()).then(|| register_writes(host, files, fragments)),
        }
    };
    built.added.extend(covered);
    let writes = match writes {
        None => Vec::new(),
        Some(Ok(w)) => w,
        Some(Err(e)) => {
            let added = std::mem::take(&mut built.added);
            built
                .refused
                .extend(added.iter().map(|v| format!("{v}: catalogue: {e}")));
            own.taken.clear();
            Vec::new()
        }
    };
    Rows { writes, built, own }
}

/// The declarations (`changeset.rs`) and catalogue rows of the add-ons among `files`, with the
/// files written for them, the add-ons that went in, lines for the log, and `files` less the
/// add-ons left out and the catalogues taken as rows.
///
/// The rows go in a register fragment vise-vfs merges at its start, with the cars' one staged
/// ([`crate::ir::vise`]); when the register is staged whole instead ([`CATALOGUE`], something
/// vise-vfs does not take changes it), in that table, as far as it has room.
fn catalogued(
    host: &dyn Files,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
) -> Catalogued {
    let mut declared = crate::vise::changeset::declare(files, ID);
    // the catalogues packs ship go in the register, add-ons or not: one whole register loads
    let shipped = files.iter().any(|f| ships_register(&f.rel));
    let (table, addons, left, own) =
        match catalogue.filter(|_| !declared.vehicles.is_empty() || shipped) {
            Some(stock) => {
                let Rows { writes, built, own } = rows(host, files, stock, &declared.vehicles);
                let left: Vec<String> = declared
                    .vehicles
                    .iter()
                    .filter(|v| !built.added.contains(v))
                    .cloned()
                    .collect();
                declared.keep(&built.added, ID);
                declared.refused.extend(built.refused);
                (writes, built.added, left, own)
            }
            None => (Vec::new(), Vec::new(), Vec::new(), OwnRows::default()),
        };
    // an add-on with no catalogue row stays out whole: vise-vfs registers its models from the
    // stream folder anyway, and the game crashes on a car with no row
    let files: Vec<Staged> = files
        .iter()
        .filter(|f| {
            crate::vise::changeset::addon_vehicle(&f.rel).is_none_or(|v| !left.contains(&v))
                && !own.taken.contains(&f.rel)
        })
        .cloned()
        .collect();
    Catalogued {
        declared,
        tables: table,
        addons,
        log: own.log,
        files,
    }
}

/// What [`catalogued`] gives.
struct Catalogued {
    declared: crate::vise::changeset::Declared,
    /// Files written in place of those staged.
    tables: Writes,
    /// The add-ons that went in.
    addons: Vec<String>,
    /// Lines for the log.
    log: Vec<String>,
    /// The files staged.
    files: Vec<Staged>,
}

/// `ops`, then the swap of the built package `work` in at `dest`, the one there moved to `old`;
/// the undo puts the old one back when the swap fails half-way.
fn swap(host: &dyn Files, mut ops: Vec<Op>, [work, dest, old]: [PathBuf; 3]) -> Changes {
    if host.exists(&dest) {
        ops.push(Op::Rename {
            from: dest.clone(),
            to: old.clone(),
        });
    }
    ops.push(Op::Rename {
        from: work.clone(),
        to: dest.clone(),
    });
    Changes {
        ops,
        undo: vec![
            Op::Remove(work),
            Op::Rename {
                from: old,
                to: dest,
            },
        ],
    }
}

#[cfg(test)]
mod tests;
