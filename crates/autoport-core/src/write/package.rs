//! The VISE package Autoport writes for the packs it hands to vise-vfs.
//!
//! It is one folder `packages/autoport/` in VISE's data folder, with `vise.mod.json` and the
//! packs' streaming files under `stream/<pack>/`. vise-vfs reads packages at its start and on a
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

use crate::files::{Changes, Files, Host, Op};

use crate::ir::{Asset, Car, Named, vise};
use crate::model::{Component, Format, Pack, Support};
use crate::names::ViseModKey;
use crate::plan::{self, Plan};
use crate::write::spawn_menu;

pub use crate::vise::ID;
/// The first VISE whose vise-vfs reads all Autoport writes: byte ranges from `ranges/`, `.needs`
/// sidecars, new streamed files by key (`addon/0x<key>`) and shared-table rows from `tables/`.
pub const MIN_VISE: [u32; 3] = [1, 2, 2];

/// The three numbers VISE `version` starts with (`1.2.2`, or `1.2.2-pengvin.1` for `PengVIn`'s port).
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

pub use crate::model::Staged;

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
/// The patch's bytes: [`crate::read::changeset`]'s limit of declarations keeps it far under.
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
            "{}: left out of the VISE package ({} files, {} MiB): with it, the package would pass VISE's cap of {} files, {} GiB or {} entries in {}, and VISE would skip the whole package",
            self.at,
            self.files,
            self.bytes >> crate::text::MIB_SHIFT,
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

/// The unit kept or left out whole: a pack's folder under `stream/` or `textures/`, all of
/// `ranges/` and of `tables/` (their manifests name their data files), else the file.
fn unit(rel: &str) -> &str {
    let Some((top, rest)) = rel.split_once('/') else {
        return rel;
    };
    if top == crate::write::ranges::DIR || top == crate::ir::vise::DIR {
        return top;
    }
    match rest.split_once('/') {
        Some((folder, _))
            if top.eq_ignore_ascii_case("stream") || top.eq_ignore_ascii_case("textures") =>
        {
            &rel[..=top.len() + folder.len()]
        }
        _ => rel,
    }
}

/// Whether [`changeset::declare`](crate::read::changeset::declare) may link the file a second
/// time (an add-on's part): it then counts twice.
fn may_link(rel: &str) -> bool {
    let p = Path::new(rel);
    p.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.eq_ignore_ascii_case("addon"))
        && p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| crate::read::changeset::vehicle_of(&n.to_ascii_lowercase()).is_some())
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
    for &at in &plan.kept {
        let pack = &packs[at.pack];
        let c = &pack.components[at.component];
        let files = if stages(c) {
            assets(fs, c, &short_folder(&pack.id))
        } else {
            Vec::new()
        };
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
    for f in crate::read::scan::files_under(fs, root) {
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

pub use crate::vise::NEEDS;
/// vise-vfs's most texture keys in one `.needs` sidecar.
pub const MAX_NEEDS: usize = 4096;
/// The models a `.needs` sidecar goes beside.
const NEEDS_MODELS: [&str; 3] = ["zft", "zdr", "zdd"];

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
        let model = Path::new(&f.rel)
            .extension()
            .is_some_and(|e| NEEDS_MODELS.iter().any(|m| e.eq_ignore_ascii_case(m)));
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
fn manifest(count: usize, script: Option<&str>) -> String {
    let mut m = serde_json::json!({
        (ViseModKey::Schema.as_str()): "vise.mod.v1",
        (ViseModKey::Id.as_str()): ID,
        (ViseModKey::Name.as_str()): "Autoport",
        (ViseModKey::Version.as_str()): env!("CARGO_PKG_VERSION"),
        (ViseModKey::Description.as_str()): format!("{count} files from the car packs Autoport loads; rebuilt when they change"),
    });
    if script.is_some() {
        m[ViseModKey::Entry.as_str()] = spawn_menu::ENTRY.into();
    }
    m.to_string()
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
    /// What did not fit in the package (VISE's caps).
    pub left_out: Vec<LeftOut>,
    /// VISE Manager turned the package off (`packages/.disabled/autoport/`): nothing was written.
    pub disabled: bool,
    /// Lines for the log: game files several packs change, merged (`overlay.rs`).
    pub merged: Vec<String>,
}

/// The file in the package recording what it was built from.
const STAMP: &str = ".autoport-stamp";

/// Each file's place, source, size and time, the manifest and the script: equal stamps, equal
/// packages.
fn stamp(host: &dyn Files, files: &[Staged], script: Option<&str>) -> String {
    let mut out = manifest(files.len(), script);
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
    /// The last folder of an earlier package, left by the swap: its removal may fail.
    pub leftover: Option<PathBuf>,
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
    script: Option<&str>,
) -> io::Result<Written> {
    let p = package(host, packages, files, catalogue, script);
    let applied = host.apply(&p.changes)?;
    if let Some(old) = p.leftover {
        // removed again at the next write
        host.apply(&Changes {
            ops: vec![Op::Remove(old)],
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

/// What writing the package changes in `packages`: it is built beside the old one and swapped in.
///
/// Touches nothing else there, and nothing at all when VISE Manager turned it off ([`DISABLED`]).
/// Packs past VISE's caps are left out ([`fit`]).
///
/// Add-on sets among `files` get their declarations (`changeset.rs`). With `catalogue`, only
/// those whose catalogue rows go in are declared and staged, the rows in the register fragment
/// (`tables/`) or in the table staged as [`CATALOGUE`]; without, they are declared with no
/// catalogue rows (no car). `script` is the package's Luau entry (`spawn_menu.rs`).
#[must_use]
pub fn package(
    host: &dyn Files,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    script: Option<&str>,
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
    let (files, left_out) = fit(files, VISE_CAPS, reserve, |f| {
        host.meta(&f.src).map_or(0, |m| m.len)
    });
    let mut p = fitted(host, packages, &files, catalogue, script);
    p.written.left_out = left_out;
    p
}

/// [`package()`] for files within VISE's caps.
fn fitted(
    host: &dyn Files,
    packages: &Path,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
    script: Option<&str>,
) -> Package {
    let dest = packages.join(ID);
    let work = packages.join(format!(".{ID}.part"));
    let old = packages.join(format!(".{ID}.old"));
    let mut ops = vec![Op::Remove(work.clone()), Op::Remove(old.clone())];
    if files.is_empty() {
        ops.push(Op::Remove(dest));
        return Package {
            changes: Changes {
                ops,
                undo: Vec::new(),
            },
            ..Package::default()
        };
    }
    let (declared, tables, addons, files) = catalogued(host, files, catalogue);
    let mut stamp = stamp(host, &files, script);
    for (rel, t) in &tables {
        writeln!(stamp, "{rel}\t{}", sha256_hex(t)).ok();
    }
    let written = Written {
        addons,
        refused: declared.refused,
        ..Written::default()
    };
    if host
        .read_string(&dest.join(STAMP))
        .is_ok_and(|s| s == stamp)
        && files.iter().all(|f| host.is_file(&dest.join(&f.rel)))
    {
        return Package {
            written: Written {
                unchanged: true,
                ..written
            },
            ..Package::default()
        };
    }
    ops.push(Op::Dir(work.clone()));
    // s21's table, when the catalogue built over it is written in its place, and the register
    // fragment and manifest, when the add-ons' fragment is added to them
    let replaced = |f: &&Staged| tables.iter().any(|(rel, _)| *rel == f.rel);
    for f in files.iter().filter(|f| !replaced(f)).chain(&declared.links) {
        ops.push(Op::Link {
            at: work.join(&f.rel),
            from: f.src.clone(),
        });
    }
    let manifest = manifest(files.len(), script);
    for (rel, bytes) in tables {
        ops.push(Op::Write {
            at: work.join(rel),
            bytes: bytes.into(),
        });
    }
    for (rel, bytes) in [
        (
            crate::read::changeset::PATCH,
            declared.patch.map(String::into_bytes),
        ),
        (spawn_menu::ENTRY, script.map(|s| s.as_bytes().to_vec())),
        ("vise.mod.json", Some(manifest.into_bytes())),
        (STAMP, Some(stamp.into_bytes())),
    ] {
        if let Some(bytes) = bytes {
            ops.push(Op::Write {
                at: work.join(rel),
                bytes: bytes.into(),
            });
        }
    }
    Package {
        changes: swap(host, ops, [work, dest, old.clone()]),
        leftover: Some(old),
        written,
    }
}

/// Files the package writes in place of those staged: by their path in it.
type Writes = Vec<(String, Vec<u8>)>;

/// Why the add-ons' register fragment does not go in.
#[derive(Debug)]
enum RegisterError {
    /// A staged file does not read.
    Read(io::Error),
    Fragment(crate::write::s21build::Error),
    /// The staged manifest is no JSON object.
    Manifest,
}

impl std::fmt::Display for RegisterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(e) => write!(f, "{e}"),
            Self::Fragment(e) => write!(f, "{e}"),
            Self::Manifest => write!(f, "{}/{}: no JSON object", vise::DIR, vise::MANIFEST),
        }
    }
}

/// The register fragment staged among `files` (the cars' records) with `fragment` (the add-ons'
/// rows) after it, and the manifest naming it (a new one when none is staged).
fn register_writes(
    host: &dyn Files,
    files: &[Staged],
    fragment: Vec<u8>,
) -> Result<Writes, RegisterError> {
    let staged = |rel: &str| {
        files
            .iter()
            .find(|f| f.rel == rel)
            .map(|f| host.read(&f.src).map(Vec::from))
            .transpose()
            .map_err(RegisterError::Read)
    };
    let data = format!("{}/{}", vise::DIR, vise::REGISTER_DATA);
    let at = format!("{}/{}", vise::DIR, vise::MANIFEST);
    let fragments: Vec<Vec<u8>> = staged(&data)?.into_iter().chain([fragment]).collect();
    let one =
        crate::write::s21build::register::combine(&fragments).map_err(RegisterError::Fragment)?;
    let manifest = staged(&at)?;
    let json = vise::with_register(manifest.as_deref()).ok_or(RegisterError::Manifest)?;
    Ok(vec![(data, one), (at, json)])
}

/// The declarations (`changeset.rs`) and catalogue rows of the add-ons among `files`, with the
/// files written for them, the add-ons that went in, and `files` less the add-ons left out.
///
/// The rows go in a register fragment vise-vfs merges at its start, with the cars' one staged
/// ([`crate::ir::vise`]); when the register is staged whole instead ([`CATALOGUE`], something
/// vise-vfs does not take changes it), in that table, as far as it has room.
fn catalogued(
    host: &dyn Files,
    files: &[Staged],
    catalogue: Option<&crate::write::catalogue::Stock>,
) -> (
    crate::read::changeset::Declared,
    Writes,
    Vec<String>,
    Vec<Staged>,
) {
    let mut declared = crate::read::changeset::declare(files, ID);
    let (table, addons, left) = match catalogue.filter(|_| !declared.vehicles.is_empty()) {
        Some(stock) => {
            let whole = files.iter().any(|f| f.rel == CATALOGUE);
            let mut built = if whole {
                stock.build(&declared.vehicles)
            } else {
                stock.fragment(&declared.vehicles)
            };
            let writes = built.file.take().map(|file| {
                if whole {
                    Ok(vec![(CATALOGUE.to_owned(), file)])
                } else {
                    register_writes(host, files, file)
                }
            });
            let table = match writes {
                None => Vec::new(),
                Some(Ok(w)) => w,
                Some(Err(e)) => {
                    let added = std::mem::take(&mut built.added);
                    built
                        .refused
                        .extend(added.iter().map(|v| format!("{v}: catalogue: {e}")));
                    Vec::new()
                }
            };
            let left: Vec<String> = declared
                .vehicles
                .iter()
                .filter(|v| !built.added.contains(v))
                .cloned()
                .collect();
            declared.keep(&built.added, ID);
            declared.refused.extend(built.refused);
            (table, built.added, left)
        }
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    // an add-on with no catalogue row stays out whole: vise-vfs registers its models from the
    // stream folder anyway, and the game crashes on a car with no row
    let files: Vec<Staged> = files
        .iter()
        .filter(|f| {
            crate::read::changeset::addon_vehicle(&f.rel).is_none_or(|v| !left.contains(&v))
        })
        .cloned()
        .collect();
    (declared, table, addons, files)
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
mod tests {
    use super::*;
    use crate::files::Memory;
    use crate::plan::{Order, plan};

    /// Whole files staged by their place, the first car's kept; parts and zip entries left out.
    #[test]
    fn cars_whole_files_staged_once() {
        let file = |name: &str, path: &str, offset: u64| Named {
            name: name.into(),
            asset: Asset::File {
                path: path.into(),
                offset,
                len: 1,
            },
        };
        let c = Component::new(Format::ViseStream, "p".into(), "P");
        let mut high = Car::of(&c).remove(0);
        high.assets = vec![file("stream/a/x.zft", "high", 0)];
        let mut low = high.clone();
        low.assets = vec![
            file("stream/a/x.zft", "low", 0),
            file("stream/a/part.zft", "low", 1),
            Named {
                name: "stream/a/zip.zft".into(),
                asset: Asset::Zip {
                    zip: "p.zip".into(),
                    entry: "zip.zft".into(),
                },
            },
            file("stream/a/y.zft", "low", 0),
        ];
        let staged = stage(&[high, low]);
        let got: Vec<(&str, &Path)> = staged
            .iter()
            .map(|s| (s.rel.as_str(), s.src.as_path()))
            .collect();
        assert_eq!(
            got,
            [
                ("stream/a/x.zft", Path::new("high")),
                ("stream/a/y.zft", Path::new("low"))
            ]
        );
    }

    #[test]
    fn knows_the_supported_vise() {
        assert_eq!(vise_supported("1.2.2"), Some(true));
        assert_eq!(vise_supported("1.2.2-pengvin.1"), Some(true));
        assert_eq!(vise_supported("1.10.0"), Some(true));
        assert_eq!(vise_supported("1.2.1"), Some(false));
        assert_eq!(vise_supported("1.2.1-pengvin.1"), Some(false));
        assert_eq!(vise_supported("1.2.0"), Some(false));
        assert_eq!(vise_supported("dev"), None);
    }

    #[test]
    fn writes_swaps_and_removes() {
        let host = Memory::new();
        let car = Path::new("cars").join("celta");
        let stream = car.join("mods").join("stream");
        host.put(&stream.join("celta.zft"), b"m".as_slice());
        host.put(&stream.join("addon").join("new.zft"), b"n".as_slice());
        let mut pack = crate::read::scan::scan(&host, "celta.zip", &car);
        // A replace-only stream folder is ready; this one also adds, so make it ready by hand.
        for c in &mut pack.components {
            c.support = Support::Ready;
        }
        let packs = vec![pack];
        let files = collect(&host, &packs, &plan(&packs, &Order::default()));
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|f| f.rel.starts_with("stream/celta_zip_")));
        assert!(files.iter().any(|f| f.rel.ends_with("/addon/new.zft")));

        let packages = Path::new("vise").join("packages");
        host.put_dir(&packages.join("someone_else"));
        let w = write(&host, &packages, &files, None, None).unwrap();
        assert_eq!((w.linked, w.copied, w.link_error), (files.len(), 0, None));
        let root = packages.join(ID);
        let json: serde_json::Value =
            serde_json::from_slice(&host.get(&root.join("vise.mod.json")).unwrap()).unwrap();
        assert_eq!(json["schema"], "vise.mod.v1");
        assert_eq!(json["id"], ID);
        assert_eq!(host.get(&root.join(&files[0].rel)).unwrap().len(), 1);
        // every file is a link to the pack's own file
        let p = package(&host, Path::new("elsewhere"), &files, None, None);
        assert!(
            p.changes
                .ops
                .iter()
                .any(|op| matches!(op, Op::Link { from, .. } if *from == files[0].src))
        );

        // Nothing changed: nothing written. A file gone from the package: rebuilt.
        assert!(
            write(&host, &packages, &files, None, None)
                .unwrap()
                .unchanged
        );
        // a script: the package's entry, and a change
        assert!(
            !write(&host, &packages, &files, None, Some("--"))
                .unwrap()
                .unchanged
        );
        let json: serde_json::Value =
            serde_json::from_slice(&host.get(&root.join("vise.mod.json")).unwrap()).unwrap();
        assert_eq!(json["entry"], spawn_menu::ENTRY);
        assert_eq!(host.get(&root.join(spawn_menu::ENTRY)).unwrap(), b"--");
        host.apply(&Changes {
            ops: vec![Op::Remove(root.join(&files[0].rel))],
            undo: Vec::new(),
        })
        .unwrap();
        let w = write(&host, &packages, &files, None, None).unwrap();
        assert!(!w.unchanged && host.is_file(&root.join(&files[0].rel)));

        write(&host, &packages, &files[..1], None, None).unwrap();
        assert!(!host.exists(&root.join(&files[1].rel)) || files[0].rel == files[1].rel);
        write(&host, &packages, &[], None, None).unwrap();
        assert!(!host.exists(&root));
        assert!(host.is_dir(&packages.join("someone_else")));
    }

    #[test]
    fn rebuilt_resources_staged() {
        let host = Memory::new();
        let dir = Path::new("r34");
        let built = dir.join("rebuilt");
        host.put(&built.join("elegy_hi.zft"), b"m".as_slice());
        host.put(&built.join(".inputs"), b"i".as_slice());
        let mut c = Component::new(Format::PatchesTxt, dir.join("patches.txt"), "r34");
        c.replaces.push("elegy".into());
        c.support = Support::Planned("needs the game");
        let mut packs = vec![Pack {
            id: "r34.zip".into(),
            root: dir.to_path_buf(),
            components: vec![c],
            skipped: Vec::new(),
            errors: Vec::new(),
        }];
        assert_eq!(collect(&host, &packs, &plan(&packs, &Order::default())), []);
        packs[0].components[0].support = Support::Ready;
        packs[0].components[0].built = Some(built);
        let files = collect(&host, &packs, &plan(&packs, &Order::default()));
        assert_eq!(files.len(), 1);
        assert!(files[0].rel.starts_with("stream/") && files[0].rel.ends_with("/elegy_hi.zft"));
    }

    #[test]
    fn carloader_models_only() {
        let host = Memory::new();
        let car = Path::new("cars").join("comet");
        let loader = car.join("mods").join("carloader");
        host.put(&loader.join("comet7_hi.zft"), b"m".as_slice());
        host.put(&loader.join("readme.txt"), b"r".as_slice());
        host.put(
            &loader.join("new").join("mine").join("mine.zft"),
            b"n".as_slice(),
        );
        let packs = vec![crate::read::scan::scan(&host, "comet.zip", &car)];
        let c = packs[0]
            .components
            .iter()
            .find(|c| c.format == Format::CzftReplace)
            .unwrap();
        assert_eq!(
            (c.replaces.as_slice(), &c.support),
            (["comet7".to_owned()].as_slice(), &Support::Ready)
        );
        let files = collect(&host, &packs, &plan(&packs, &Order::default()));
        assert_eq!(files.len(), 1);
        assert!(files[0].rel.ends_with("/comet7_hi.zft"));

        host.put(&loader.join("comet7.ctex"), b"t".as_slice());
        let packs = vec![crate::read::scan::scan(&host, "comet.zip", &car)];
        assert_eq!(collect(&host, &packs, &plan(&packs, &Order::default())), []);
    }

    #[test]
    fn addon_sets_declared() {
        let host = Memory::new();
        let addon = Path::new("src").join("addon");
        let files: Vec<Staged> = [
            "mycar.zft",
            "mycar_hi.zft",
            "mycar_mid.zft",
            "mycar_vehicleinfostr.zmt",
        ]
        .iter()
        .map(|n| {
            host.put(&addon.join(n), n.as_bytes());
            Staged {
                src: addon.join(n),
                rel: format!("stream/p_1/addon/{n}"),
            }
        })
        .collect();
        let packages = Path::new("packages");
        let w = write(&host, packages, &files, None, None).unwrap();
        assert_eq!(w.linked, 8);
        let root = packages.join(ID);
        assert_eq!(
            host.get(
                &root
                    .join("overrides")
                    .join("common")
                    .join("sdk_addons")
                    .join("mycar_hi.zft")
            )
            .unwrap(),
            b"mycar_hi.zft"
        );
        let patch = host
            .read_string(&root.join(crate::read::changeset::PATCH))
            .unwrap();
        assert!(patch.contains("common:/sdk_addons/mycar_mid.zft"));
    }

    #[test]
    fn addon_catalogue_staged() {
        let host = Memory::new();
        let addon = Path::new("src").join("addon");
        let mut files = Vec::new();
        for stem in ["mycar", "lonely"] {
            for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
                let n = format!("{stem}{s}");
                host.put(&addon.join(&n), n.as_bytes());
                files.push(Staged {
                    src: addon.join(&n),
                    rel: format!("stream/p_1/addon/{n}"),
                });
            }
        }
        // s21's table at the same path: the catalogue takes its place, and its source stays
        let s21 = Path::new("src").join("s21_table");
        host.put(&s21, b"s21".as_slice());
        files.push(Staged {
            src: s21.clone(),
            rel: CATALOGUE.to_owned(),
        });
        let stock = crate::write::catalogue::Stock::synthetic(&[("mycar", "donor1")]);
        let packages = Path::new("packages");
        let w = write(&host, packages, &files, Some(&stock), None).unwrap();
        assert_eq!(host.get(&s21).unwrap(), b"s21");
        assert_eq!(w.addons, ["mycar"]);
        assert!(
            w.refused.iter().any(|r| r.starts_with("lonely:")),
            "{:?}",
            w.refused
        );
        let root = packages.join(ID);
        let table = host.get(&root.join(CATALOGUE)).unwrap();
        assert_eq!(&table[..4], b"RSC8");
        assert!(
            crate::write::catalogue::vehicle(&table[16..], "mycar")
                .unwrap()
                .registered
        );
        let patch = host
            .read_string(&root.join(crate::read::changeset::PATCH))
            .unwrap();
        assert!(patch.contains("common:/sdk_addons/mycar.zft") && !patch.contains("lonely"));
        let lonely = root
            .join("overrides")
            .join("common")
            .join("sdk_addons")
            .join("lonely.zft");
        assert!(!host.exists(&lonely));
        let staged = root.join("stream").join("p_1").join("addon");
        assert!(!host.exists(&staged.join("lonely.zft")));
        assert!(host.exists(&staged.join("mycar.zft")));
        assert!(
            write(&host, packages, &files, Some(&stock), None)
                .unwrap()
                .unchanged
        );
    }

    /// Without s21's table staged whole, an add-on's catalogue rows go in the register fragment
    /// vise-vfs merges, after the cars' one, and the manifest names it.
    #[test]
    fn addon_rows_go_in_the_register_fragment() {
        let host = Memory::new();
        let src = Path::new("src");
        let mut files = Vec::new();
        for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
            let n = format!("mycar{s}");
            host.put(&src.join(&n), n.as_bytes());
            files.push(Staged {
                src: src.join(&n),
                rel: format!("stream/p_1/addon/{n}"),
            });
        }
        // the cars' fragment (no blocks) and the manifest, as the shared tables stage them
        let mut cars = b"S21REG01".to_vec();
        cars.resize(24, 0);
        let manifest = br#"{"schema":"vise.table_merge.v1","vehicles":["s21car"]}"#.to_vec();
        for (name, bytes) in [("register.s21reg", cars), ("tables.json", manifest)] {
            host.put(&src.join(name), bytes);
            files.push(Staged {
                src: src.join(name),
                rel: format!("tables/{name}"),
            });
        }
        let stock = crate::write::catalogue::Stock::synthetic(&[("mycar", "donor1")]);
        let packages = Path::new("packages");
        let w = write(&host, packages, &files, Some(&stock), None).unwrap();
        assert_eq!(w.addons, ["mycar"]);
        let root = packages.join(ID);
        assert!(!host.exists(&root.join(CATALOGUE)));
        let tables = root.join("tables");
        let fragment = host.get(&tables.join("register.s21reg")).unwrap();
        assert!(fragment.starts_with(b"S21REG01") && fragment.len() > 24);
        let manifest: serde_json::Value =
            serde_json::from_slice(&host.get(&tables.join("tables.json")).unwrap()).unwrap();
        assert_eq!(manifest["register"], "register.s21reg");
        assert_eq!(manifest["vehicles"], serde_json::json!(["s21car"]));
        // the staged sources stay as they were
        assert_eq!(host.get(&src.join("register.s21reg")).unwrap().len(), 24);
        let patch = host
            .read_string(&root.join(crate::read::changeset::PATCH))
            .unwrap();
        assert!(patch.contains("common:/sdk_addons/mycar.zft"));
    }

    #[test]
    fn made_files_staged_from_the_cache() {
        let host = Memory::new();
        let dir = Path::new("cache").join("made");
        host.put(&dir.join("stale"), b"x".as_slice());
        let files = BTreeMap::from([
            ("ranges/ranges.json".to_owned(), b"{}".to_vec()),
            ("stream/p_1/car.zft.needs".to_owned(), b"0a\n".to_vec()),
        ]);
        let (changes, staged) = made(&host, &files, &dir);
        assert!(changes.ops.contains(&Op::Remove(dir.join("stale"))));
        host.apply(&changes).unwrap();
        assert_eq!(staged.len(), 2);
        assert!(
            staged
                .iter()
                .all(|s| host.get(&s.src) == files.get(&s.rel).cloned())
        );
        // the same files again: nothing to write
        assert!(made(&host, &files, &dir).0.is_empty());
        // none: every file goes
        let (changes, staged) = made(&host, &BTreeMap::new(), &dir);
        assert!(staged.is_empty() && changes.ops.len() == 2);
    }

    #[test]
    fn needs_beside_each_model_of_the_pack() {
        let host = Memory::new();
        let car = Path::new("cars").join("comet");
        let loader = car.join("mods").join("carloader");
        host.put(&loader.join("comet7_hi.zft"), b"m".as_slice());
        let mut packs = vec![crate::read::scan::scan(&host, "comet.zip", &car)];
        for c in &mut packs[0].components {
            c.requests = vec![0x24f9, 0x24f9, 1];
        }
        let p = plan(&packs, &Order::default());
        let files = collect(&host, &packs, &p);
        let got = needs(&packs, &p, &files);
        assert_eq!(got.len(), 1);
        let (rel, text) = got.iter().next().unwrap();
        assert!(rel.ends_with("/comet7_hi.zft.needs"));
        assert_eq!(text, b"00000000000024f9\n0000000000000001\n");
    }

    #[test]
    fn a_failed_swap_keeps_the_old_package() {
        let host = Memory::new();
        let packages = Path::new("packages");
        host.put(&Path::new("src").join("m.zft"), b"m".as_slice());
        let files = [Staged {
            src: Path::new("src").join("m.zft"),
            rel: "stream/p_1/m.zft".into(),
        }];
        write(&host, packages, &files, None, None).unwrap();
        let gone = [Staged {
            src: Path::new("src").join("gone.zft"),
            rel: "stream/p_1/gone.zft".into(),
        }];
        assert!(write(&host, packages, &gone, None, None).is_err());
        assert!(host.is_file(&packages.join(ID).join(&files[0].rel)));
        assert_eq!(host.list(packages).unwrap(), [packages.join(ID)]);
    }

    fn staged(rel: &str) -> Staged {
        Staged {
            src: rel.into(),
            rel: rel.into(),
        }
    }

    #[test]
    fn fits_vise_caps_in_priority_order() {
        let caps = Caps {
            files: RESERVE_FILES + 4,
            bytes: 100,
            entries: 1000,
        };
        let files = [
            staged("stream/a_1/x.zft"),
            staged("stream/a_1/y.zft"),
            staged("stream/b_2/x.zft"),
            staged("stream/b_2/y.zft"),
            staged("stream/b_2/z.zft"),
            staged("overrides/common/z.zmt"),
        ];
        let (kept, out) = fit(&files, caps, 0, |_| 10);
        // b's three files would pass four: left out whole; the lower priority file still fits
        assert_eq!(
            kept.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(),
            [
                "stream/a_1/x.zft",
                "stream/a_1/y.zft",
                "overrides/common/z.zmt"
            ]
        );
        assert_eq!(
            out,
            [LeftOut {
                at: "stream/b_2".into(),
                files: 3,
                bytes: 30
            }]
        );
        assert!(out[0].to_string().contains("4096 files, 2 GiB"));
        // bytes: 2 GiB exactly fits (VISE refuses only past it), with the reserve counted
        let (kept, out) = fit(&files[..1], VISE_CAPS, 1, |_| VISE_CAPS.bytes - 1);
        assert_eq!((kept.len(), out.len()), (1, 0));
        let (kept, out) = fit(&files[..1], VISE_CAPS, 2, |_| VISE_CAPS.bytes - 1);
        assert_eq!((kept.len(), out.len()), (0, 1));
        // an add-on part counts twice (its link under overrides/), folders count as entries
        let addon = [staged("stream/c_3/addon/car.zft")];
        let tight = Caps {
            files: RESERVE_FILES + 1,
            ..caps
        };
        assert_eq!(fit(&addon, tight, 0, |_| 1).1.len(), 1);
        let entries = Caps {
            entries: RESERVE_ENTRIES + 3,
            ..caps
        };
        assert_eq!(fit(&files[..1], entries, 0, |_| 1).1.len(), 0);
        assert_eq!(fit(&files[..2], entries, 0, |_| 1).1.len(), 1);
        // ranges/ is kept or left out whole
        let ranges = [staged("ranges/ranges.json"), staged("ranges/a.bin")];
        let (kept, out) = fit(&ranges, caps, 0, |_| 10);
        assert_eq!((kept.len(), out.len()), (2, 0));
        let (kept, out) = fit(&ranges, caps, 0, |_| 60);
        assert_eq!((kept.len(), out[0].at.as_str()), (0, "ranges"));
        // and so is tables/
        let tables = [staged("tables/tables.json"), staged("tables/parts/a.bin")];
        let (kept, out) = fit(&tables, caps, 0, |_| 60);
        assert_eq!((kept.len(), out[0].at.as_str()), (0, "tables"));
    }

    #[test]
    fn disabled_package_untouched() {
        let host = Memory::new();
        let packages = Path::new("packages");
        host.put_dir(&packages.join(DISABLED).join(ID));
        host.put(Path::new("m.zft"), b"m".as_slice());
        let files = [Staged {
            src: "m.zft".into(),
            rel: "stream/p_1/m.zft".into(),
        }];
        assert!(write(&host, packages, &files, None, None).unwrap().disabled);
        assert!(!host.exists(&packages.join(ID)));
    }
}
