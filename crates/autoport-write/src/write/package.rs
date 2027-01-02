//! The VISE packages Autoport writes for the packs it hands to vise-vfs.
//!
//! One package per car pack, `packages/autoport-<pack>/` in VISE's data folder
//! ([`autoport_ir::vise::package_ids`]), with its `vise.mod.json`, the pack's streaming files under
//! `stream/<pack>/` and the rest of what the pack needs: each works alone, copied into another
//! VISE's `packages/`. Their `load_order` is the packs' load order from 1, so VISE's
//! `(load_order, id)` order agrees with Autoport's, the first pack winning. The shared package
//! `packages/autoport/` (`load_order` 0) holds what can only exist once: the menu, and the files
//! Autoport merges from several packs, which VISE cannot merge across packages yet. vise-vfs reads
//! packages at its start and on a rescan, and registers `stream/` files by name (`addon/` folders
//! as new assets). Complete add-on sets also get startup declarations (`patches/`, `overrides/`):
//! `changeset.rs`; and, given the game's vehicle catalogue, their rows (`catalogue.rs`) as `clone`
//! rows vise-vfs builds from the stock register at its start, or a register fragment it merges
//! (`tables/`), or in that table rebuilt whole as [`CATALOGUE`] when something vise-vfs does not
//! take changes it too. Byte ranges go in `ranges/` (`ranges.rs`), and the rows of the shared
//! tables vise-vfs merges at its start in `tables/` (`ir/vise.rs`).
//!
//! At every start Autoport's packages of the start before are removed and written anew. Files are
//! hard links to the unpacked pack when the disk allows, copies otherwise.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use semver::Version;
use vicerpf_cars::write::{loose_resource, read_loose};

use crate::write::spawn_menu;
use autoport_ir::files::{Changes, Files, Host, Op};
use autoport_ir::ir::s21::Fragment;
use autoport_ir::ir::{Asset, Car, vise};
use autoport_ir::names::ViseModKey;

pub use autoport_ir::vise::ID;
use autoport_ir::vise::{is_package, model_len, package_ids, short_folder};

/// The VISE Autoport writes for: its vise-vfs reads all Autoport writes.
///
/// Byte ranges from `ranges/`, `.needs` sidecars, new streamed files by key (`addon/0x<key>`),
/// shared-table rows from `tables/`, whose merged register it serves the game by name (VISE #686),
/// their `clone` rows, built from the stock register at each scan (VISE #673), and
/// `tints` parts, served in a `common.rpf` vise-vfs rebuilds when the player opts in (VISE #675).
/// CI's `vise-abi` job reads this line as it is written, to check the plugin against its `vise.h`.
pub const MIN_VISE: [u32; 3] = [1, 3, 0];

/// Whether VISE `version` is [`MIN_VISE`] or later; `None` when it is not a semantic version.
///
/// Only the release numbers count: `PengVIn`'s port `1.3.0-pengvin.1` is VISE 1.3.0, though
/// semantic versioning orders a pre-release before its release.
#[must_use]
pub fn vise_supported(version: &str) -> Option<bool> {
    let v = Version::parse(version).ok()?;
    Some([v.major, v.minor, v.patch] >= MIN_VISE.map(u64::from))
}
pub use autoport_ir::vise::{CATALOGUE, OVERRIDES};

pub use autoport_ir::vise::Staged;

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
pub const ASSET_DIRS: [&str; 7] = [
    "stream",
    "textures",
    "patches",
    "overrides",
    "tables",
    ir::vise_package::ENTRIES_DIR,
    DIR,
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
/// The patch's bytes: [`autoport_ir::vise::changeset`]'s limit of declarations keeps it far under.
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
            "{}: left out of its VISE package ({} files, {} MiB): with it, the package would pass VISE's cap of {} files, {} GiB or {} entries in {}, and VISE would skip the whole package",
            self.at,
            self.files,
            self.bytes >> text::MIB_SHIFT,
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
/// levels of detail and sidecars ([`model_len`]), so a pack of many cars loses only the cars past
/// the caps; the rest of a pack's folder under `stream/`, `textures/` or `patches/`; all of `ranges/` and of
/// `tables/` (their manifests name their data files); else the file.
fn unit(rel: &str) -> &str {
    let Some((top, rest)) = rel.split_once('/') else {
        return rel;
    };
    if top == DIR || top == vise::DIR {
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
    // a pack's patches are one folder: a preset names its patch files beside it
    let patches = top.eq_ignore_ascii_case(PATCHES);
    match rest.split_once('/') {
        Some((folder, _)) if streamed || patches => &rel[..=top.len() + folder.len()],
        _ => rel,
    }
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
    changeset::addon_vehicle(&format!("addon/{base}")).map(|car| car.len())
}

/// Whether [`changeset::declare`](autoport_ir::vise::changeset::declare) may link the file a second
/// time (an add-on's part): it then counts twice.
fn may_link(rel: &str) -> bool {
    let p = Path::new(rel);
    p.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.eq_ignore_ascii_case("addon"))
        && p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| changeset::vehicle_of(&n.to_ascii_lowercase()).is_some())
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

/// The packages' files from `cars` (priority order), each in its pack's package.
///
/// Each car's whole files, by their place in the package; of two at one place, the first keeps
/// it, in its pack's package. Parts of files and archive entries are not staged (vise-vfs takes whole files).
#[must_use]
pub fn stage(cars: &[Car]) -> Vec<Staged> {
    let mut out: Vec<Staged> = Vec::new();
    let mut taken = std::collections::BTreeSet::new();
    for (car, n) in cars
        .iter()
        .flat_map(|c| c.assets.iter().map(move |n| (c, n)))
    {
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
                pack: Some(car.from.pack.clone()),
            });
        }
    }
    out
}

use autoport_ir::ir;
use autoport_ir::text;
use autoport_ir::vise::PATCHES;
use autoport_ir::vise::SIDECAR_MODELS;
use autoport_ir::vise::changeset;
use autoport_ir::vise::ranges::DIR;
pub use autoport_ir::vise::{LIKE, NEEDS};
/// vise-vfs's most texture keys in one `.needs` sidecar.
pub const MAX_NEEDS: usize = 4096;
/// A `.needs` sidecar (vise-vfs) beside each staged model of a pack with stock textures to hold, in
/// the model's package.
///
/// The pack's kept cars name them ([`Car::needs`]). By its place in the package:
/// every key of the pack, one a line. A loose model has no texture list of its own; the sidecar
/// adds to the one vise-vfs keeps. A pack with more than [`MAX_NEEDS`] keys gets none.
#[must_use]
pub fn needs(cars: &[Car], files: &[Staged]) -> Made {
    // each pack's keys, by its folder under `stream/`
    let mut keys: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for car in cars.iter().filter(|car| !car.needs.is_empty()) {
        let k = keys.entry(short_folder(&car.from.pack)).or_default();
        for &n in &car.needs {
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
        let model = Path::new(&f.rel)
            .extension()
            .is_some_and(|e| SIDECAR_MODELS.iter().any(|m| e.eq_ignore_ascii_case(m)));
        let list = f
            .rel
            .strip_prefix("stream/")
            .and_then(|r| r.split_once('/'))
            .and_then(|(folder, _)| lists.get(folder));
        if model && let Some(list) = list {
            out.insert((f.pack.clone(), format!("{}.{NEEDS}", f.rel)), list.clone());
        }
    }
    out
}

/// Hex digits of the SHA-256 of a made file's place in the package, its name in the cache.
const MADE_NAME_HEX: usize = 16;

/// Files Autoport makes for the packages, by their pack (`None`: the shared package) and their
/// place in its package.
pub type Made = BTreeMap<(Option<String>, String), Vec<u8>>;

/// `files` made for the package of `pack` (`None`: the shared one), as [`Made`].
#[must_use]
pub fn made_for(pack: Option<&str>, files: BTreeMap<String, Vec<u8>>) -> Made {
    files
        .into_iter()
        .map(|(rel, b)| ((pack.map(str::to_owned), rel), b))
        .collect()
}

/// Files Autoport makes for the packages ([`Made`]).
///
/// Kept in the cache folder `dir` for the packages to link: the changes that bring `dir` to them
/// (a file whose bytes differ written, one no longer made removed, the rest left alone) and the
/// files to stage.
#[must_use]
pub fn made(fs: &dyn Files, files: &Made, dir: &Path) -> (Changes, Vec<Staged>) {
    let name = |(pack, rel): &(Option<String>, String)| {
        let key = pack
            .as_ref()
            .map_or_else(|| rel.clone(), |p| format!("{p}\n{rel}"));
        let mut n = sha256_hex(key.as_bytes());
        n.truncate(MADE_NAME_HEX);
        n
    };
    let names: Vec<String> = files.keys().map(name).collect();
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
    for (((pack, rel), bytes), n) in files.iter().zip(names) {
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
            pack: pack.clone(),
        });
    }
    (Changes::of(ops), staged)
}

/// The manifest of package `g` with `count` files, which runs its entry when it has a `script`.
fn manifest(g: &Group, count: usize, script: bool) -> String {
    let (id, load_order) = (g.id.as_str(), g.load_order);
    let (name, description) = g.pack.as_deref().map_or_else(
        || {
            (
                "Autoport".to_owned(),
                format!("{count} files Autoport shares among the car packs it loads"),
            )
        },
        |pack| {
            (
                format!("{pack} (Autoport)"),
                format!("{count} files of the car pack {pack}, converted by Autoport"),
            )
        },
    );
    let mut m = serde_json::json!({
        (ViseModKey::Schema.as_str()): "vise.mod.v1",
        (ViseModKey::Id.as_str()): id,
        (ViseModKey::Name.as_str()): name,
        (ViseModKey::Version.as_str()): env!("CARGO_PKG_VERSION"),
        (ViseModKey::Description.as_str()): description,
        (ViseModKey::LoadOrder.as_str()): load_order,
    });
    if script {
        m[ViseModKey::Entry.as_str()] = spawn_menu::ENTRY.into();
    }
    m.to_string()
}

/// A package's Luau: its entry, and the modules the entry requires by their path in the package.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Luau {
    pub entry: String,
    pub modules: Vec<(String, String)>,
}

/// The packs and the packages' Luau, for [`write()`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packs {
    /// The packs' ids in load order, the first winning a clash: each pack's package takes its place
    /// from 1 as its `load_order` (the shared package's is 0). Packs of staged files not named
    /// here follow, in the order of their first file.
    pub order: Vec<String>,
    /// The shared package's Luau: the menu (`spawn_menu.rs`).
    pub shared: Option<Luau>,
    /// Each pack's Luau, by its id: its runtime, engine sound and own scripts.
    pub scripts: BTreeMap<String, Luau>,
}

/// What [`write()`] did: files hard-linked, and files it had to copy (and why linking failed).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Written {
    pub linked: usize,
    pub copied: usize,
    pub copied_bytes: u64,
    /// Why the first link failed, when any did.
    pub link_error: Option<String>,
    /// Add-ons that went into the vehicle catalogue.
    pub addons: Vec<String>,
    /// Add-on files or sets left out, with why.
    pub refused: Vec<String>,
    /// What did not fit in its package (VISE's caps).
    pub left_out: Vec<LeftOut>,
    /// The packages written, by id: the shared one first, then the packs' in load order.
    pub packages: Vec<String>,
    /// The packages VISE Manager turned off (`packages/.disabled/<id>/`): not written.
    pub disabled: Vec<String>,
    /// Autoport's packages found at the start ([`is_package`]), removed before the new are written.
    pub removed: Vec<PathBuf>,
    /// Lines for the log: game files several packs change, merged (`overlay.rs`); files of one
    /// game entry left out but the first, and tables staged by their names (`entries.rs`).
    pub merged: Vec<String>,
    /// Lines for the log: the vehicle catalogues packs ship whole, taken as their own rows.
    pub catalogues: Vec<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    text::hex_text(&sha2::Sha256::digest(bytes))
}

/// The packages' changes and what they make; the counts of links and copies come from applying
/// them.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Package {
    pub changes: Changes,
    pub written: Written,
}

/// Writes the packages into `packages` (VISE's `packages` folder): [`package()`], applied.
///
/// # Errors
/// A host error.
pub fn write(
    host: &dyn Host,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    packs: &Packs,
) -> io::Result<Written> {
    let p = package(host, packages, files, catalogue, packs);
    let applied = host.apply(&p.changes)?;
    for dir in &p.written.removed {
        tracing::info!(
            file = %dir.display(),
            "removed; Autoport writes its packages anew at every start"
        );
    }
    Ok(Written {
        linked: applied.linked,
        copied: applied.copied,
        copied_bytes: applied.copied_bytes,
        link_error: applied.link_error,
        ..p.written
    })
}

/// Autoport's packages in `packages` ([`is_package`]).
///
/// The folders there named [`ID`] or [`autoport_ir::vise::PACK_PREFIX`] and more. A link by such a name
/// is removed as a link (`Op::Remove` does not follow it); what it leads to is left alone.
#[must_use]
pub fn found(host: &dyn Files, packages: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = host
        .list(packages)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_package)
        })
        .collect();
    out.sort();
    out
}

/// One package to write: its id, its pack (`None`: the shared package), its `load_order` and its
/// staged files.
struct Group {
    id: String,
    pack: Option<String>,
    load_order: usize,
    files: Vec<Staged>,
}

/// The staged `files` by package: the shared one first, then each pack's in load order
/// ([`Packs::order`]), with their ids ([`package_ids`]).
fn groups(files: &[Staged], packs: &Packs) -> Vec<Group> {
    let mut order: Vec<&str> = packs.order.iter().map(String::as_str).collect();
    for p in files.iter().filter_map(|f| f.pack.as_deref()) {
        if !order.contains(&p) {
            order.push(p);
        }
    }
    let ids = package_ids(&order);
    let shared = Group {
        id: ID.to_owned(),
        pack: None,
        load_order: 0,
        files: files.iter().filter(|f| f.pack.is_none()).cloned().collect(),
    };
    let own = order
        .iter()
        .zip(ids)
        .enumerate()
        .map(|(n, (pack, id))| Group {
            id,
            pack: Some((*pack).to_owned()),
            load_order: n + 1,
            files: (files.iter())
                .filter(|f| f.pack.as_deref() == Some(*pack))
                .cloned()
                .collect(),
        });
    std::iter::once(shared).chain(own).collect()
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
    script: Option<&'a Luau>,
}

/// What writing the packages changes in `packages`.
///
/// Every package of Autoport's there is removed ([`found`]), then the shared package [`ID`] and
/// one per pack are written anew, those VISE Manager turned off ([`DISABLED`]) left out; with no
/// `files`, none is written. What would pass VISE's caps in a package is left out ([`fit`]). A
/// package with nothing in it is not written.
///
/// Add-on sets among `files` get their declarations (`changeset.rs`) in their pack's package.
/// With `catalogue`, only those whose catalogue rows go in are declared and staged, the rows in
/// their package's register fragment and `clone` rows (`tables/`), or, when the register is staged
/// whole as [`CATALOGUE`], in that table; without, they are declared with no catalogue rows (no
/// car). `packs` orders the packs' packages and gives each package its Luau ([`Packs`]).
#[must_use]
pub fn package(
    host: &dyn Files,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    packs: &Packs,
) -> Package {
    packaged(host, packages, files, catalogue, packs, VISE_CAPS)
}

/// [`package()`] within `caps`.
fn packaged(
    host: &dyn Files,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    packs: &Packs,
    caps: Caps,
) -> Package {
    let removed = found(host, packages);
    let mut ops: Vec<Op> = removed.iter().cloned().map(Op::Remove).collect();
    let mut written = Written {
        removed,
        ..Written::default()
    };
    if files.is_empty() {
        return Package {
            changes: Changes {
                ops,
                undo: Vec::new(),
            },
            written,
        };
    }
    let groups = fitted(
        host,
        groups(files, packs),
        catalogue,
        caps,
        &mut written.left_out,
    );
    let rows = rows_by_package(host, &groups, catalogue);
    for (g, c) in groups.iter().zip(rows) {
        written.addons.extend(c.addons);
        written.refused.extend(c.declared.refused);
        written.catalogues.extend(c.log);
        let script = match &g.pack {
            None => packs.shared.as_ref(),
            Some(p) => packs.scripts.get(p),
        };
        let mut contents = Contents {
            files: c.files,
            links: c.declared.links,
            writes: c.tables,
            patch: c.declared.patch,
            script,
        };
        if contents.files.is_empty() && contents.writes.is_empty() && script.is_none() {
            continue;
        }
        if host.exists(&packages.join(DISABLED).join(&g.id)) {
            written.disabled.push(g.id.clone());
            continue;
        }
        contents.writes.extend(
            (script.into_iter())
                .flat_map(|s| &s.modules)
                .map(|(rel, text)| (rel.clone(), text.clone().into_bytes())),
        );
        let m = manifest(g, contents.files.len(), script.is_some());
        ops.extend(built(&packages.join(&g.id), m, contents));
        written.packages.push(g.id.clone());
    }
    Package {
        changes: Changes {
            ops,
            undo: Vec::new(),
        },
        written,
    }
}

/// The bytes of staged file `f` in `host`; 0 when it can't say.
#[must_use]
pub fn size(host: &dyn Files, f: &Staged) -> u64 {
    host.meta(&f.src).map_or(0, |m| m.len)
}

/// `groups` with each package's files within `caps` ([`fit`]), the shared one less the room the
/// catalogue may take; what does not fit in `left_out`.
fn fitted(
    host: &dyn Files,
    mut groups: Vec<Group>,
    catalogue: Option<&crate::write::catalogue::Stock>,
    caps: Caps,
    left_out: &mut Vec<LeftOut>,
) -> Vec<Group> {
    let bytes = |f: &Staged| size(host, f);
    for g in &mut groups {
        let reserve = RESERVE_PATCH_BYTES
            + match (&g.pack, catalogue) {
                (None, Some(c)) => c.decoded.len() as u64,
                _ => 0,
            };
        let (kept, out) = fit(&g.files, caps, reserve, bytes);
        g.files = kept;
        left_out.extend(out);
    }
    groups
}

/// Each of `groups`' add-on declarations and catalogue rows ([`catalogued`]), in its own package:
/// the register fragment and `clone` rows of a pack's add-ons in its package's `tables/`, after the
/// fragment of its cars staged there. When the register is staged whole
/// ([`CATALOGUE`]), the rows of all go in it, in the package that stages it ([`whole`]).
fn rows_by_package(
    host: &dyn Files,
    groups: &[Group],
    catalogue: Option<&crate::write::catalogue::Stock>,
) -> Vec<Catalogued> {
    let all: Vec<Staged> = groups
        .iter()
        .flat_map(|g| g.files.iter().cloned())
        .collect();
    if all.iter().any(|f| f.rel == CATALOGUE) {
        return whole(host, groups, &all, catalogue);
    }
    groups
        .iter()
        .map(|g| {
            let staged = catalogue.and_then(|c| c.staged.get(&g.pack));
            catalogued(host, &g.files, catalogue, &g.id, staged)
        })
        .collect()
}

/// [`rows_by_package`] with the register staged whole: [`catalogued`] over all the packages'
/// files, the files and the tables written back in the package of the file each is or replaces
/// (else the shared one), each pack's add-ons declared in its own package.
fn whole(
    host: &dyn Files,
    groups: &[Group],
    all: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
) -> Vec<Catalogued> {
    let staged = catalogue.and_then(|c| all_staged(c, groups));
    let one = catalogued(host, all, catalogue, ID, staged.as_ref());
    let owner = |rel: &str| {
        all.iter()
            .find(|f| f.rel == rel)
            .and_then(|f| f.pack.clone())
    };
    let mut out: Vec<Catalogued> = groups
        .iter()
        .map(|g| {
            let files: Vec<Staged> = (one.files.iter())
                .filter(|f| f.pack == g.pack)
                .cloned()
                .collect();
            let mut declared = changeset::declare(&files, &g.id);
            declared.keep(&one.addons, &g.id);
            declared.refused.clear();
            Catalogued {
                declared,
                tables: (one.tables.iter())
                    .filter(|(rel, _)| owner(rel) == g.pack)
                    .cloned()
                    .collect(),
                files,
                ..Catalogued::default()
            }
        })
        .collect();
    if let Some(shared) = out.first_mut() {
        shared.declared.refused = one.declared.refused;
        shared.addons = one.addons;
        shared.log = one.log;
    }
    out
}

/// The cars' register fragments staged in `groups`' packages ([`Stock::staged`]), in their order,
/// made one; none when there are none or they can't be made one.
///
/// [`Stock::staged`]: crate::write::catalogue::Stock::staged
fn all_staged(c: &crate::write::catalogue::Stock, groups: &[Group]) -> Option<Fragment> {
    let all: Vec<Fragment> = (groups.iter())
        .filter_map(|g| c.staged.get(&g.pack).cloned())
        .collect();
    match all.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        _ => crate::write::s21build::register::combine(&all).ok(),
    }
}

/// The ops that write package `dest` from `c` with its `manifest`.
fn built(dest: &Path, manifest: String, c: Contents<'_>) -> Vec<Op> {
    let mut ops = vec![Op::Dir(dest.to_path_buf())];
    // s21's table, when the catalogue built over it is written in its place, and the register
    // fragment and manifest, when the add-ons' fragment is added to them
    let replaced = |f: &&Staged| c.writes.iter().any(|(rel, _)| *rel == f.rel);
    for f in c.files.iter().filter(|f| !replaced(f)).chain(&c.links) {
        ops.push(Op::Link {
            at: dest.join(&f.rel),
            from: f.src.clone(),
        });
    }
    let named = [
        (changeset::PATCH, c.patch.map(String::into_bytes)),
        (
            spawn_menu::ENTRY,
            c.script.map(|s| s.entry.clone().into_bytes()),
        ),
        ("vise.mod.json", Some(manifest.into_bytes())),
    ];
    let writes = c.writes.into_iter().chain(
        named
            .into_iter()
            .filter_map(|(rel, b)| Some((rel.to_owned(), b?))),
    );
    for (rel, bytes) in writes {
        ops.push(Op::Write {
            at: dest.join(rel),
            bytes: bytes.into(),
        });
    }
    ops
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

/// The register fragment staged among `files` (the cars' records, `staged`, decoded) with
/// `fragments` (the add-ons' rows) after it, and the manifest naming it (a new one when none is
/// staged) with the add-ons' `clones` before the VISE packages' it carries ([`vise::with_clones`],
/// those taken out logged). With no fragment at all the manifest names none.
fn register_writes(
    host: &dyn Files,
    files: &[Staged],
    staged: Option<&Fragment>,
    fragments: Vec<Fragment>,
    clones: &[vise::CloneRow],
    log: &mut Vec<String>,
) -> Result<Writes, RegisterError> {
    let data = format!("{}/{}", vise::DIR, vise::REGISTER_DATA);
    let at = format!("{}/{}", vise::DIR, vise::MANIFEST);
    let fragments: Vec<Fragment> = staged.cloned().into_iter().chain(fragments).collect();
    let mut manifest = staged_bytes(host, files, &at)?;
    let mut writes = Vec::new();
    if !fragments.is_empty() {
        let one = crate::write::s21build::register::combine(&fragments)
            .map_err(RegisterError::Fragment)?;
        writes.push((data, one.encode()));
        manifest = Some(vise::with_register(manifest.as_deref()).ok_or(RegisterError::Manifest)?);
    }
    let (json, left) =
        vise::with_clones(manifest.as_deref(), clones).ok_or(RegisterError::Manifest)?;
    log.extend(left);
    writes.push((at, json));
    Ok(writes)
}

/// The register fragments merged over a catalogue a pack ships ([`over_changed`]): the cars' one
/// staged (decoded), and the add-ons' rows after it.
struct Registers<'a> {
    staged: Option<&'a Fragment>,
    fragments: Vec<Fragment>,
}

/// The vehicle catalogues packs ship whole among the staged files, as their own rows.
#[derive(Debug, Default)]
struct OwnRows {
    /// The `S21REG01` pieces of their own records, each once.
    pieces: Vec<Fragment>,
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
    piece: Option<Fragment>,
}

impl OwnRows {
    /// Whether add-on `vehicle` has its rows in a catalogue its pack ships: one of its files is
    /// in that catalogue's folder.
    fn covers(&self, files: &[Staged], vehicle: &str) -> bool {
        files.iter().any(|f| {
            changeset::addon_vehicle(&f.rel).is_some_and(|v| v == vehicle)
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
    fragments: Registers<'_>,
    own: &mut OwnRows,
) -> Result<Writes, RegisterError> {
    let Registers { staged, fragments } = fragments;
    let all: Vec<Fragment> = (staged.cloned().into_iter())
        .chain(fragments.iter().cloned())
        .collect();
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let rel = &base.file.rel;
    match built_over(host, files, &base.file, &all) {
        Ok((writes, taken, clones)) => {
            own.log.push(format!(
                "{rel}: the register built over it with {} register fragments, staged whole in place of vise-vfs's merged one",
                all.len()
            ));
            if clones > 0 {
                own.log.push(format!(
                    "{rel}: {clones} clone rows of the register from the VISE packages in the packs left out; vise-vfs's merge of them would replace the register staged whole"
                ));
            }
            own.taken.extend(taken);
            Ok(writes)
        }
        Err(e) => {
            own.log.push(format!(
                "{rel}: vise-vfs's merged register replaces it; the register not built over it: {e}"
            ));
            let fragments: Vec<Fragment> = fragments.into_iter().chain(base.piece).collect();
            register_writes(host, files, staged, fragments, &[], &mut own.log)
        }
    }
}

/// [`over_changed`]'s register built over `base` with `fragments`, and the manifest without the
/// register: the files written, the staged ones taken out, and how many clone rows of the register
/// went with it.
fn built_over(
    host: &dyn Files,
    files: &[Staged],
    base: &Staged,
    fragments: &[Fragment],
) -> Result<(Writes, Vec<String>, usize), RegisterError> {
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
    let mut clones = 0;
    if let Some(manifest) = staged_bytes(host, files, &at)? {
        let (rest, register_rows) = vise::without_register(&manifest);
        clones = register_rows;
        match rest {
            Some(json) => writes.push((at, json)),
            None => taken.push(at),
        }
    }
    Ok((writes, taken, clones))
}

/// The catalogue rows of the add-ons `vehicles` among `files`, over the game's `stock`.
struct Rows {
    /// The files written for them.
    writes: Writes,
    /// The add-ons that went in, and those refused with why.
    built: crate::write::catalogue::Built<()>,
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
    staged: Option<&Fragment>,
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
    let (mut built, writes) = if whole {
        let (file, built) = stock.build(&rest).split();
        (
            built,
            file.map(|file| Ok(vec![(CATALOGUE.to_owned(), file)])),
        )
    } else {
        let (mut file, built) = stock.fragment(&rest).split();
        // vise-vfs clones the add-ons it can from the player's own register, unless the register
        // is built whole over a pack's (`over_changed`)
        let clones = if own.changes.is_none() {
            clone_rows(stock, &built.added, &mut file)
        } else {
            Vec::new()
        };
        let fragments: Vec<Fragment> = std::mem::take(&mut own.pieces)
            .into_iter()
            .chain(file)
            .collect();
        let writes = match own.changes.take() {
            Some(base) => {
                let fragments = Registers { staged, fragments };
                Some(over_changed(host, files, base, fragments, &mut own))
            }
            None => (!fragments.is_empty() || !clones.is_empty())
                .then(|| register_writes(host, files, staged, fragments, &clones, &mut own.log)),
        };
        (built, writes)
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

/// The add-ons of `added` that vise-vfs clones ([`crate::write::catalogue::Stock::clones`]), with
/// `file`, the fragment of them all, rebuilt with the others' rows only (none when no other is
/// left). When that fragment does not take them all, none is cloned and `file` stays.
fn clone_rows(
    stock: &crate::write::catalogue::Stock,
    added: &[String],
    file: &mut Option<Fragment>,
) -> Vec<vise::CloneRow> {
    let cloned = stock.clones(added);
    if cloned.rows.is_empty() {
        return Vec::new();
    }
    let kept: Vec<String> = cloned.kept.iter().map(|(car, _)| car.clone()).collect();
    let rest = if kept.is_empty() {
        Some(None)
    } else {
        let (rest, built) = stock.fragment(&kept).split();
        (built.added == kept).then_some(rest)
    };
    let Some(rest) = rest else {
        return Vec::new();
    };
    *file = rest;
    for row in &cloned.rows {
        tracing::info!(
            car = row.to.as_str(),
            "catalogue rows cloned from {} by vise-vfs at its start (`clone` of tables/tables.json)",
            row.from
        );
    }
    for (car, why) in &cloned.kept {
        tracing::info!(
            car = car.as_str(),
            reason = %why,
            "catalogue rows in the register fragment, not a vise-vfs clone"
        );
    }
    cloned.rows
}

/// The declarations (`changeset.rs`) of package `id` and catalogue rows of the add-ons among
/// `files`, with the files written for them, the add-ons that went in, lines for the log, and
/// `files` less the add-ons left out and the catalogues taken as rows.
///
/// The rows go in `clone` rows and a register fragment vise-vfs merges at its start, after the
/// cars' one staged in the package (`staged`, decoded; [`autoport_ir::ir::vise`]); when the register is staged whole instead ([`CATALOGUE`], something
/// vise-vfs does not take changes it), in that table, as far as it has room.
fn catalogued(
    host: &dyn Files,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    id: &str,
    staged: Option<&Fragment>,
) -> Catalogued {
    let mut declared = changeset::declare(files, id);
    // the catalogues packs ship go in the register, add-ons or not: one whole register loads
    let shipped = files.iter().any(|f| ships_register(&f.rel));
    let (table, addons, left, own) = match catalogue
        .filter(|_| !declared.vehicles.is_empty() || shipped)
    {
        Some(stock) => {
            let Rows { writes, built, own } = rows(host, files, stock, staged, &declared.vehicles);
            let left: Vec<String> = declared
                .vehicles
                .iter()
                .filter(|v| !built.added.contains(v))
                .cloned()
                .collect();
            declared.keep(&built.added, id);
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
            changeset::addon_vehicle(&f.rel).is_none_or(|v| !left.contains(&v))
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
#[derive(Default)]
struct Catalogued {
    declared: changeset::Declared,
    /// Files written in place of those staged.
    tables: Writes,
    /// The add-ons that went in.
    addons: Vec<String>,
    /// Lines for the log.
    log: Vec<String>,
    /// The files staged.
    files: Vec<Staged>,
}

#[cfg(test)]
mod tests;
