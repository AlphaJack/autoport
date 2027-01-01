//! s21carloader cars built at start, as s21build does, and staged as loose files.
//!
//! [`build`] makes each waiting s21 car's new entries (its grafts with a `like`, `S21DIFF1` files
//! applied to the game's entries) into add-on files under `cache/s21/<key>/addon/`, staged by the
//! package as car copy's are. [`edits`] gives, for the kept cars together, the changes of the
//! game's shared tables (the register, the car list, the lists built from the cars' parts, and
//! entries a car replaces whole), which `copies.rs` applies with car copy's and stages whole.
//! FORMATS.md -> "s21carloader car". The combining logic is s21build's (`s21build.rs`).

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;
use vicerpf_cars::write::read_loose;
use vicerpf_core::rpf::Entry;

use crate::cache::Cache;
use crate::error::HandlingError;
use crate::error::{self, FileError};
use crate::files::{Host, Op, Shared as FilesOf, file_stamps};
use crate::game;
use crate::hash::name_hash;
use crate::ir::Format;
use crate::ir::Renaming;
use crate::ir::s21::{DIFF_MAGIC, Fragment};
use crate::ir::{Car, HandlingField, RowSet, TableId, TableRows};
use crate::model::{Component, Pack, Support};
use crate::names::PartKind;
use crate::read::formats::s21::{self, Graft};
use crate::read::formats::valet::LIGHTS;
use crate::read::formats::valet_lights;
use crate::read::rows;
use crate::vise::changeset::{CAR_FILES, CarFile, rename_paths};
use crate::write::bikepack::{patch_path, set_handling};
use crate::write::carcopy::{self, Edit, Game, Keyed};
use crate::write::rebuild;
use crate::write::s21build::psin_diff::{Against, psin_fragment};
use crate::write::s21build::{self, register};
use crate::write::shared::{self, PACKS, REGISTER, SHARED, SHEETS};
use crate::write::valet_lamps::{self, Presets, Request};

type R<T> = Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Car(carcopy::Error),
    Archives(game::Error),
    S21(s21build::Error),
    Read(s21::Error),
    File(FileError),
    /// A key of `s21car.json` is not hex.
    Hex(String),
    /// A file the car names is not one of its own (outside its folder, or not in its DLL).
    NotInCar(String),
    /// An `S21DIFF1` graft names no stock entry it changes.
    NoStock(String),
    /// A graft's type is not one the game's index stores.
    Type(u32),
    /// A texture patch's game file is not the one it was made for.
    PatchStock(String),
    /// The car's handling values do not go in its row.
    Handling(HandlingError),
    /// The game's handling list did not change with the car's row in it.
    NoHandlingRow,
    /// The game's light presets are not laid out as the car's own preset needs.
    Lamps(valet_lamps::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Car(e) => write!(f, "{e}"),
            Self::Archives(e) => write!(f, "{e}"),
            Self::S21(e) => write!(f, "{e}"),
            Self::Read(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::Hex(v) => write!(f, "{v:?} is not a hex key"),
            Self::NotInCar(p) => write!(f, "{p}: not a file of the car"),
            Self::NoStock(p) => write!(f, "{p}: a change file without the entry it changes"),
            Self::Type(t) => write!(f, "type {t} out of range"),
            Self::PatchStock(file) => write!(
                f,
                "{file} does not hold the bytes the texture patch was made for (another game version?)"
            ),
            Self::Handling(e) => write!(f, "the car's handling row: {e}"),
            Self::NoHandlingRow => {
                f.write_str("the game's handling list did not take the car's row")
            }
            Self::Lamps(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<carcopy::Error> for Error {
    fn from(e: carcopy::Error) -> Self {
        Self::Car(e)
    }
}

impl From<game::Error> for Error {
    fn from(e: game::Error) -> Self {
        Self::Archives(e)
    }
}

impl From<s21build::Error> for Error {
    fn from(e: s21build::Error) -> Self {
        Self::S21(e)
    }
}

impl From<s21::Error> for Error {
    fn from(e: s21::Error) -> Self {
        Self::Read(e)
    }
}

impl From<FileError> for Error {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

/// Bumped when the output for the same inputs changes.
const VERSION: &str = "s21 6";
const STAMP: &str = ".inputs";
/// [`Addons::requests`] of a built car, one hex key a line; its register records' names, alike.
const REQUESTS: &str = ".requests";
const RECORDS: &str = ".records";
/// Where built add-on files go in a car's folder (staged under the pack's `stream/` folder).
const ADDON: &str = "addon";
/// The car's description in its folder or DLL.
const JSON: &str = "s21car.json";

/// The entry type of a model's ray-tracing tree (`pack/core_bvh4/core_bvh4.rpf`, `.zbft`).
const RAY_TRACING: u8 = 17;

/// A resource's size words: the version nibbles kept, and (system word) its top flag.
const SYS_KEEP: u32 = 0x8000_000F;
const GFX_KEEP: u32 = 0xF;

enum Source {
    /// A folder of the host's files.
    Dir(FilesOf, PathBuf),
    /// A DLL's bytes and its files' places in them.
    Dll(bytes::Bytes, Vec<(String, std::ops::Range<usize>)>),
}

impl Source {
    fn of(fs: &dyn crate::files::Files, c: &Component) -> R<Self> {
        if c.format == Format::S21Dll {
            let bytes = fs.read(&c.path).map_err(error::at(&c.path))?;
            let files = s21::dll_files(&bytes)?;
            Ok(Self::Dll(bytes, files))
        } else {
            Ok(Self::Dir(fs.shared(), c.path.clone()))
        }
    }

    /// The car's file `name` (s21build: a file of the car's own folder only).
    fn read(&self, name: &str) -> R<Vec<u8>> {
        let outside = name.contains("..")
            || name.contains(':')
            || name.starts_with(['/', '\\'])
            || name.is_empty();
        if outside {
            return Err(Error::NotInCar(name.to_owned()));
        }
        match self {
            Self::Dir(fs, d) => {
                let f = name
                    .split(['/', '\\'])
                    .fold(d.clone(), |p, part| p.join(part));
                Ok(Vec::from(fs.read(&f).map_err(error::at(&f))?))
            }
            Self::Dll(bytes, files) => files
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .and_then(|(_, r)| bytes.get(r.clone()))
                .map(<[u8]>::to_vec)
                .ok_or_else(|| Error::NotInCar(name.to_owned())),
        }
    }

    /// The files whose changes the cache depends on.
    fn paths(&self, c: &Component) -> Vec<PathBuf> {
        match self {
            Self::Dir(fs, d) => crate::files::files_under(&**fs, d),
            Self::Dll(..) => vec![c.path.clone()],
        }
    }
}

/// The car of an s21 component, and where its files are. A loader's shared grafts are a car with
/// no name and nothing but its grafts.
fn car_of(fs: &dyn crate::files::Files, c: &Component) -> R<(s21::Car, Source)> {
    let src = Source::of(fs, c)?;
    let car = if c.format == Format::S21Grafts {
        let json = src.read(s21::SHARED_JSON)?;
        s21::Car {
            name: String::new(),
            grafts: s21::read_grafts(&String::from_utf8_lossy(&json))?,
            parts: Vec::new(),
            unknown_parts: Vec::new(),
            register: None,
            patches: Vec::new(),
            content: false,
            live_dials: false,
            sound: None,
        }
    } else {
        let json = src.read(JSON)?;
        s21::read(&String::from_utf8_lossy(&json))?
    };
    Ok((car, src))
}

fn hex(v: &str) -> R<u64> {
    u64::from_str_radix(v, crate::text::HEX).map_err(|_| Error::Hex(v.to_owned()))
}

fn opt_hex(v: Option<&String>) -> R<Option<u64>> {
    v.map(|v| hex(v)).transpose()
}

/// The extension the game names for entry type `ty`.
fn ext_of(game: &Game, ty: Option<u8>) -> Option<&str> {
    ty.and_then(|t| game.archives().ext(t))
}

/// A graft's bytes: its file, an `S21DIFF1` applied to the game's entry it changes.
fn graft_bytes(game: &mut Game, g: &Graft, file: Vec<u8>) -> R<Vec<u8>> {
    if !file.starts_with(DIFF_MAGIC) {
        return Ok(file);
    }
    let like = opt_hex(g.like.as_ref())?;
    let from = opt_hex(g.from.as_ref())?
        .or(like)
        .ok_or_else(|| Error::NoStock(g.path.clone()))?;
    let archive = opt_hex(g.from_archive.as_ref().or(g.archive.as_ref()))?.unwrap_or(0);
    let (a, e) = game.keyed(
        Keyed {
            file: &g.file,
            archive,
            key: from,
        },
        None,
    )?;
    let stock = game.archives().read_entry(a, &e)?;
    let diff = s21::diff(&file)?;
    Ok(s21build::apply_diff(&diff, &stock)?)
}

/// A new entry as a loose file: a resource under the `RSC8` header of its donor's size words with
/// its own sizes (as vicerpf's `graft` sets the index's), else its bytes.
fn loose_graft(donor: &Entry, virt: u64, bytes: &[u8]) -> R<Vec<u8>> {
    let Some([sys, gfx]) = donor.rsc else {
        return Ok(bytes.to_vec());
    };
    let len = bytes.len() as u64;
    let phys = len.checked_sub(virt).ok_or(s21build::Error::Size)?;
    let virt = u32::try_from(virt).map_err(|_| s21build::Error::Size)?;
    let phys = u32::try_from(phys).map_err(|_| s21build::Error::Size)?;
    let mut e = donor.clone();
    e.rsc = Some([(sys & SYS_KEEP) | virt, (gfx & GFX_KEEP) | phys]);
    Ok(game::loose(&e, bytes)?)
}

/// The name a new entry is known by: the graft's file stem, the car's models, or one of its sheets
/// (`<car>/<file>`); `None` when none hashes to `key`.
fn entry_name(car: &str, g: &Graft, key: u64) -> Option<String> {
    let file = g.path.rsplit(['/', '\\']).next().unwrap_or(&g.path);
    let stem = file.split('.').next().unwrap_or(file).to_ascii_lowercase();
    let mut tries = vec![
        stem.clone(),
        car.to_owned(),
        format!("{car}_hi"),
        format!("{car}_mid"),
        format!("{car}/{stem}"),
    ];
    tries.extend(CAR_FILES.iter().map(|f| format!("{car}/{f}")));
    tries.into_iter().find(|n| name_hash(n) == key)
}

type Files = BTreeMap<String, Vec<u8>>;

/// The car's new entries.
#[derive(Debug, Default)]
struct Addons {
    files: Files,
    /// What is left out.
    notes: Vec<String>,
    /// The texture names their lists would name: their own `needs`, and their donor's list when no
    /// `.like` names the donor by name. A loose file carries no list, so they go in the package's
    /// `.needs` sidecars (`package::needs`).
    requests: Vec<u64>,
}

/// What a graft without a `like` makes: a car's go with the shared tables
/// ([`read_car`]); a loader's shared grafts are stock entries replaced by loose files of their
/// names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Over {
    Tables,
    Loose,
}

/// The entry graft `g` is made like: with [`Over::Loose`] its own; `None` for one another writer
/// takes (a car's entry replaced whole goes with the shared tables), or left out (noted).
fn like_of(g: &Graft, over: Over, notes: &mut Vec<String>) -> R<Option<u64>> {
    Ok(match (opt_hex(g.like.as_ref())?, over) {
        (Some(like), Over::Tables) => Some(like),
        (None, Over::Loose) => Some(hex(&g.name)?),
        (None, Over::Tables) => None,
        (Some(_), Over::Loose) => {
            notes.push(format!(
                "{}: left out, a new entry with no car to add it",
                g.path
            ));
            None
        }
    })
}

/// The models whose donor a `.like` may name by key, when its name is not known. vise-vfs finds a
/// donor by key only in a type the game looks up by 64-bit key (`stream_like.hpp`), as it
/// registers `addon/0x<key>` files only of such a type: those s21 cars stage by key.
const LIKE_BY_KEY: [&str; 2] = ["zft", "zdr"];

/// The donor a new model names in its `.like` sidecar (vise-vfs takes the donor's texture list).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Like {
    /// A stock model's name.
    Named(String),
    /// Its key, for a donor whose name is not known.
    Keyed(u64),
}

impl Like {
    /// The donor of a new `.<ext>` made like the entry `key`: by name when it is a stock model's,
    /// else by key where vise-vfs takes one ([`LIKE_BY_KEY`]); `None` for a file no sidecar goes
    /// beside.
    fn of(key: u64, ext: &str) -> Option<Self> {
        let model = |kinds: &[&str]| kinds.iter().any(|k| ext.eq_ignore_ascii_case(k));
        if !model(&crate::vise::SIDECAR_MODELS) {
            return None;
        }
        game::stock::resource_name(key, [])
            .map(Self::Named)
            .or_else(|| model(&LIKE_BY_KEY).then_some(Self::Keyed(key)))
    }

    /// The sidecar's text.
    fn text(&self) -> Vec<u8> {
        match self {
            Self::Named(n) => format!("{n}\n"),
            Self::Keyed(k) => format!("0x{k:016x}\n"),
        }
        .into_bytes()
    }
}

/// The name a new entry is staged by: its own ([`entry_name`]), a sheet's loose name (its bytes'
/// paths renamed), or `None` when only its key is known.
fn loose_stem(car: &str, g: &Graft, key: u64, bytes: &mut [u8]) -> Option<String> {
    entry_name(car, g, key).map(|n| {
        if let Some((_, f)) = n.split_once('/') {
            rename_paths(bytes, car);
            CarFile { car, file: f }.loose_name()
        } else {
            n
        }
    })
}

/// Whether `bytes` is the ray-tracing tree `e` of the game's archive `a` as it is: left out, as the
/// game builds a model's tree from the model when it has none, and a tree that does not match the
/// model is no use (vicerpf docs/FORMAT.md, "Ray tracing trees").
fn donor_tree(game: &Game, (a, e): (usize, &Entry), bytes: &[u8]) -> R<bool> {
    Ok(e.ty == Some(RAY_TRACING) && game.archives().read_entry(a, e)? == bytes)
}

/// The car's new entries as loose files ([`Addons`]); with [`Over::Loose`], its stock entries
/// replaced whole instead, each made like itself.
///
/// A new model names its donor in a `.like` sidecar ([`Like`]); named, the donor's texture list
/// comes with it, so only the graft's own `needs` go in [`Addons::requests`].
fn addons(game: &mut Game, car: &s21::Car, src: &Source, over: Over) -> R<Addons> {
    let name = car.name.to_ascii_lowercase();
    let mut out = Addons::default();
    let mut lists: BTreeMap<usize, game::Lists> = BTreeMap::new();
    let mut by_key = Vec::new();
    for g in &car.grafts {
        let Some(like) = like_of(g, over, &mut out.notes)? else {
            continue;
        };
        let file = src.read(&g.path)?;
        let mut bytes = graft_bytes(game, g, file)?;
        let ty =
            g.ty.map(|t| u8::try_from(t).map_err(|_| Error::Type(t)))
                .transpose()?;
        let archive = opt_hex(g.archive.as_ref())?.unwrap_or(0);
        let (a, donor) = game.keyed(
            Keyed {
                file: &g.file,
                archive,
                key: like,
            },
            ty,
        )?;
        if donor_tree(game, (a, &donor), &bytes)? {
            out.notes.push(format!(
                "{}: left out, its donor's ray-tracing tree as it is",
                g.path
            ));
            continue;
        }
        let ext = ext_of(game, ty.or(donor.ty)).map(str::to_owned);
        let sidecar = ext
            .as_deref()
            .filter(|_| over == Over::Tables)
            .and_then(|e| Like::of(like, e));
        let listed = match lists.entry(a) {
            std::collections::btree_map::Entry::Occupied(l) => l.into_mut(),
            std::collections::btree_map::Entry::Vacant(v) => v.insert(game.archives().lists(a)?),
        };
        let donor_list = listed
            .get(&(donor.name, donor.ty))
            .filter(|_| !matches!(sidecar, Some(Like::Named(_))));
        let needs = g.needs.iter().map(|n| hex(n)).collect::<R<Vec<u64>>>()?;
        for n in donor_list.into_iter().flatten().chain(&needs) {
            if !out.requests.contains(n) {
                out.requests.push(*n);
            }
        }
        let Some(ext) = ext else {
            out.notes.push(format!(
                "{}: left out, the game names no extension for its type",
                g.path
            ));
            continue;
        };
        let key = hex(&g.name)?;
        let stem = loose_stem(&name, g, key, &mut bytes).unwrap_or_else(|| {
            by_key.push(g.path.as_str());
            format!("0x{key:016x}")
        });
        if let Some(l) = sidecar {
            out.files
                .insert(format!("{stem}.{ext}.{}", crate::vise::LIKE), l.text());
        }
        out.files.insert(
            format!("{stem}.{ext}"),
            loose_graft(&donor, g.virt, &bytes)?,
        );
    }
    if !by_key.is_empty() {
        out.notes.push(format!(
            "{}: names not known, staged by key as `addon/0x<key>`",
            by_key.join(", ")
        ));
    }
    Ok(out)
}

fn stamp(fs: &dyn crate::files::Files, paths: &[PathBuf]) -> String {
    format!("{VERSION}\n{}", file_stamps(fs, paths))
}

/// The game files a car reads: the executable and every file its grafts name.
fn game_paths(game_dir: &Path, car: &s21::Car) -> Vec<PathBuf> {
    let mut files: Vec<&str> = car.grafts.iter().map(|g| g.file.as_str()).collect();
    files.sort_unstable();
    files.dedup();
    let mut out = vec![game_dir.join(game::EXE)];
    out.extend(
        files
            .iter()
            .map(|f| f.split('/').fold(game_dir.to_path_buf(), |p, x| p.join(x))),
    );
    out
}

/// Builds each waiting s21 car's add-on files into `cache/s21/<key>`; each becomes ready, or
/// refused with the reason. A folder of shared lists becomes ready when a pack has its car. Lines
/// for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut log = Vec::new();
    let mut opened = Opened::default();
    let cars: Vec<String> = packs
        .iter()
        .flat_map(|p| &p.components)
        .filter(|c| matches!(c.format, Format::S21 | Format::S21Dll))
        .map(|c| c.label.to_ascii_lowercase())
        .collect();
    for pack in packs.iter_mut() {
        let mut added = Vec::new();
        for c in &mut pack.components {
            if !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let key = name_hash(&c.path.to_string_lossy());
            let out = cache.join("s21").join(format!("{key:016x}"));
            if matches!(c.format, Format::S21 | Format::S21Dll) {
                let patched = cache.join("s21").join(format!("{key:016x}.patches"));
                let at = Folders {
                    game: game_dir,
                    out: &patched,
                };
                match patches(host, c, at) {
                    Ok(Some(p)) => added.push(p),
                    Ok(None) => {}
                    Err(e) => {
                        log.push(format!("{} / {}: not built: {e}", pack.id, c.label));
                        c.support = Support::Refused(e.into());
                        continue;
                    }
                }
            }
            let made = match c.format {
                Format::S21 | Format::S21Dll | Format::S21Grafts => built_car(
                    host,
                    c,
                    Folders {
                        game: game_dir,
                        out: &out,
                    },
                    &mut opened,
                )
                .map(|(n, cached)| {
                    let what = if c.format == Format::S21Grafts {
                        "s21 shared grafts"
                    } else {
                        "s21 car"
                    };
                    if cached {
                        format!("{what} built earlier ({n} files)")
                    } else {
                        format!("{what}: {n} files")
                    }
                }),
                Format::S21Shared => shared_lists(host, c, &cars, &out),
                _ => continue,
            };
            match made {
                Ok(line) => {
                    log.push(format!("{} / {}: {line}", pack.id, c.label));
                    c.support = Support::Ready;
                    c.built = Some(out);
                }
                Err(e) => {
                    log.push(format!("{} / {}: not built: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                    let label = format!("{} texture patches", c.label);
                    added.retain(|p: &Component| p.label != label);
                }
            }
        }
        pack.components.extend(added);
    }
    log
}

/// Where a car is built from and into: the game's folder, and the car's own under the cache.
#[derive(Clone, Copy)]
struct Folders<'a> {
    game: &'a Path,
    out: &'a Path,
}

/// The car's `S21PTCH1` texture patches as same-length byte ranges of the game's files, each
/// checked against the game's own bytes (s21build `patch_build`); their bytes are copied to `dir`.
fn patches(host: &dyn Host, c: &Component, at: Folders<'_>) -> R<Option<Component>> {
    use sha2::{Digest, Sha256};
    let Folders {
        game: game_dir,
        out: dir,
    } = at;
    let (car, src) = car_of(host, c)?;
    if car.patches.is_empty() {
        return Ok(None);
    }
    let mut ranges = Vec::new();
    for (i, name) in car.patches.iter().enumerate() {
        let bytes = src.read(name)?;
        let p = s21::read_patch(&bytes)?;
        let stock = game::find_game_file(host, game_dir, &p.file)
            .ok_or_else(|| Error::PatchStock(p.file.clone()))?;
        if host.meta(&stock).map_err(error::at(&stock))?.len != p.size {
            return Err(Error::PatchStock(p.file));
        }
        let copy = dir.join(format!("{i}.s21patch"));
        crate::files::write(host, &copy, bytes.as_slice())?;
        for part in &p.parts {
            let old = host
                .read_at(&stock, part.offset, part.len)
                .map_err(error::at(&stock))?;
            if s21build::fnv(&old) != part.old_fnv {
                return Err(Error::PatchStock(p.file));
            }
            ranges.push(crate::ir::Range {
                file: p.file.clone(),
                offset: part.offset,
                len: part.len as u64,
                raw: true,
                old_sha256: Some(Sha256::digest(&old).into()),
                new_sha256: None,
                file_stock: Some(crate::ir::FileStock {
                    size: p.size,
                    sha256: None,
                }),
                table: false,
                data: crate::ir::DataRef {
                    path: copy.clone(),
                    offset: part.at as u64,
                    len: part.len as u64,
                    zlib: false,
                    xor: false,
                },
            });
        }
    }
    let mut t = Component::new(
        Format::S21,
        dir.to_path_buf(),
        format!("{} texture patches", c.label),
    );
    t.ranges = ranges;
    t.notes
        .push(format!("{} S21PTCH1 texture patch(es)", car.patches.len()));
    Ok(Some(t))
}

/// The car's folder `cache/s21/<key>`, built unless it was for the same inputs: (add-on files,
/// whether it was built before).
fn built_car(
    host: &dyn Host,
    c: &mut Component,
    at: Folders<'_>,
    opened: &mut Opened,
) -> R<(usize, bool)> {
    let Folders {
        game: game_dir,
        out,
    } = at;
    let (car, src) = car_of(host, c)?;
    let mut paths = game_paths(game_dir, &car);
    paths.extend(src.paths(c));
    let lamps = lamps_of(host, c, game_dir, &mut paths);
    let inputs = stamp(host, &paths);
    // a car's new entries are add-ons; shared grafts replace stock entries by name
    let (over, addon) = if c.format == Format::S21Grafts {
        (Over::Loose, out.to_path_buf())
    } else {
        (Over::Tables, out.join(ADDON))
    };
    if host
        .read_string(&out.join(STAMP))
        .is_ok_and(|s| s == inputs)
        && let Ok(requests) = host.read_string(&out.join(REQUESTS))
        && let Ok(records) = host.read_string(&out.join(RECORDS))
    {
        c.requests = requests.lines().map(hex).collect::<R<_>>()?;
        c.records = records
            .lines()
            .map(|l| hex(l).and_then(|v| u32::try_from(v).map_err(|_| Error::Hex(l.to_owned()))))
            .collect::<R<_>>()?;
        return Ok((rebuild::built_files(host, &addon), true));
    }
    let game = &mut opened.game;
    let g = match game {
        Some(g) => g,
        None => game.insert(Game::open(host, game_dir)?),
    };
    let mut made = addons(g, &car, &src, over)?;
    if let Some(found) = lamps {
        let want = Request {
            car: &car.name,
            lamps: &found.lamps,
        };
        own_lamps(g, &mut opened.presets, want, &mut made);
    }
    let records = record_names(g, &car, &src)?;
    let mut ops = vec![Op::Remove(out.to_path_buf()), Op::Dir(addon.clone())];
    ops.extend(made.files.iter().map(|(name, bytes)| Op::Write {
        at: addon.join(name),
        bytes: bytes.clone().into(),
    }));
    let requests = made
        .requests
        .iter()
        .map(|n| format!("{n:016x}"))
        .collect::<Vec<_>>()
        .join("\n");
    let names = records
        .iter()
        .map(|n| format!("{n:08x}"))
        .collect::<Vec<_>>()
        .join("\n");
    // the stamp last: a build cut short is made again
    for (file, text) in [(REQUESTS, requests), (RECORDS, names), (STAMP, inputs)] {
        ops.push(Op::Write {
            at: out.join(file),
            bytes: text.into_bytes().into(),
        });
    }
    crate::files::apply(host, out, ops)?;
    c.notes.extend(made.notes);
    c.requests = made.requests;
    c.records = records;
    Ok((made.files.len(), false))
}

/// The game's light presets and their entry, read once for the cars with lamps.
#[derive(Debug)]
struct Lamped {
    entry: Entry,
    presets: Presets,
}

/// What a build opens once: the game, and its light presets when a car has lamps
/// (`valet_lights.txt`).
#[derive(Debug, Default)]
struct Opened {
    game: Option<Game>,
    presets: Option<R<Lamped>>,
}

/// The car's lights sheet as its loose file is named: `<car>_lights.zmt`.
const LIGHTS_SHEET: &str = "lights";
const SHEET_EXT: &str = "zmt";

/// The lamps of the s21 car `c` (`valet_lights.txt`, which Valet reads from a car folder only), if
/// any; the files its build then reads too go in `paths`.
fn lamps_of(
    host: &dyn Host,
    c: &Component,
    game_dir: &Path,
    paths: &mut Vec<PathBuf>,
) -> Option<valet_lights::Found> {
    if c.format != Format::S21 {
        return None;
    }
    let found = valet_lights::find(host, &c.path)?;
    paths.extend(found.files.iter().cloned());
    paths.push(game_dir.join(valet_lamps::FILE));
    Some(found)
}

/// The game's light presets (`am_lights_proxy.ztyp`), checked.
fn read_presets(game: &mut Game) -> R<Lamped> {
    let at = Keyed {
        file: valet_lamps::FILE,
        archive: valet_lamps::ARCHIVE,
        key: valet_lamps::ENTRY,
    };
    let (a, entry) = game.keyed(at, None)?;
    let bytes = game.archives().read_entry(a, &entry)?;
    let presets = Presets::parse(bytes).map_err(Error::Lamps)?;
    Ok(Lamped { entry, presets })
}

/// Gives the car of `want` its own light preset: the preset file among `made`'s files, the rows
/// of its lights sheet there pointed at it (`write/valet_lamps.rs`). Lines in `made.notes`.
fn own_lamps(
    game: &mut Game,
    presets: &mut Option<R<Lamped>>,
    want: Request<'_>,
    made: &mut Addons,
) {
    let lines = match presets.get_or_insert_with(|| read_presets(game)) {
        Ok(lamped) => lamp_files(lamped, want, &mut made.files),
        Err(e) => vec![format!(
            "left out; the game's light presets ({}): {e}",
            valet_lamps::FILE
        )],
    };
    made.notes
        .extend(lines.into_iter().map(|l| format!("{LIGHTS}: {l}")));
}

/// [`own_lamps`] with the presets read: lines for the log.
fn lamp_files(lamped: &Lamped, want: Request<'_>, files: &mut Files) -> Vec<String> {
    let car = want.car.to_ascii_lowercase();
    let sheet = format!(
        "{}.{SHEET_EXT}",
        CarFile {
            car: &car,
            file: LIGHTS_SHEET,
        }
        .loose_name()
    );
    let Some(file) = files.get_mut(&sheet) else {
        return vec![format!("left out; the car has no {sheet} of its own")];
    };
    let head = match read_loose(file) {
        Ok((_, body)) => file.len() - body.len(),
        Err(e) => return vec![format!("left out; {sheet}: {e:#}")],
    };
    let made = match valet_lamps::apply(&lamped.presets, want, &mut file[head..]) {
        Ok(m) => m,
        Err(e) => return vec![format!("left out; {sheet}: {e}")],
    };
    let mut lines = made.lines;
    if let Some(ztyp) = made.file {
        let virt = ztyp.len() as u64;
        match loose_graft(&lamped.entry, virt, &ztyp) {
            Ok(loose) => {
                let name = valet_lamps::file_name(&car);
                files.insert(format!("{name}.{}", valet_lamps::EXT), loose);
            }
            Err(e) => lines = vec![format!("left out; {e}")],
        }
    }
    lines
}

/// The names of the records the car's register fragment adds, by the game's register schemas.
fn record_names(game: &mut Game, car: &s21::Car, src: &Source) -> R<Vec<u32>> {
    let Some(r) = &car.register else {
        return Ok(Vec::new());
    };
    let file = src.read(r)?;
    let fragment = s21::fragment(&file)?;
    fragment_names(game, &fragment)
}

/// The own handling row of `car`: its donor's cloned under its name (`car copy`) with `fields` set,
/// as the `S21PSIN1` fragment that appends it to the game's handling list (s21 part `handling`).
///
/// # Errors
/// The donor can't be copied, a field does not go in, the list does not take the row, or the list
/// with it is not the game's with a row appended.
pub fn handling_rows(game: &mut Game, car: Renaming<'_>, fields: &[HandlingField]) -> R<TableRows> {
    let mut files = carcopy::copy(game, car, None)?.files;
    set_handling(&mut files, fields).map_err(Error::Handling)?;
    // only the handling patch: the rest of the copy is the s21 car's own
    let patch = files.remove(&patch_path()).ok_or(Error::NoHandlingRow)?;
    let row = TableRows {
        table: TableId::at(newcar::HANDLING),
        rows: RowSet::XmlPatch(String::from_utf8_lossy(&patch).into_owned()),
    };
    let installed = carcopy::install(game, &[], &[vec![row]], Vec::new())?;
    let key = SHARED
        .iter()
        .find(|s| s.kind == PartKind::Handling)
        .map(|s| s.key)
        .ok_or(Error::NoHandlingRow)?;
    let (a, e, with) = installed
        .changed
        .into_iter()
        .find(|(_, e, _)| e.name == key)
        .ok_or(Error::NoHandlingRow)?;
    let stock = game.archives().read_entry(a, &e)?;
    Ok(TableRows {
        table: TableId::Handling,
        rows: RowSet::PsinAppend(psin_fragment(Against {
            stock: &stock,
            pack: &with,
        })?),
    })
}

/// The game's vehicle register (`lights_and_vehicleinfo`), decoded.
///
/// # Errors
/// The game does not have it once, or it does not read.
pub fn stock_register(game: &mut Game) -> R<Vec<u8>> {
    let (a, e) = game.keyed(
        Keyed {
            file: PACKS,
            archive: SHEETS,
            key: REGISTER,
        },
        None,
    )?;
    Ok(game.archives().read_entry(a, &e)?)
}

/// The names of the records an `S21REG01` fragment adds, by the game's register schemas.
///
/// # Errors
/// The game's register or the fragment does not read.
pub fn fragment_names(game: &mut Game, fragment: &Fragment) -> R<Vec<u32>> {
    let stock = stock_register(game)?;
    let schemas = register::schemas(&stock)?;
    Ok(register::record_names(&schemas, fragment)?)
}

/// A folder of `.s21diff` files for another car: nothing to build; its files take the place of that
/// car's when the shared tables are made. Refused when no pack has that car.
fn shared_lists(host: &dyn Host, c: &Component, cars: &[String], out: &Path) -> R<String> {
    let target = target_of(c);
    if !cars.contains(&target) {
        return Err(Error::NotInCar(format!("no pack has the s21 car {target}")));
    }
    let text = stamp(host, &crate::files::files_under(host, &c.path));
    crate::files::write(host, &out.join(STAMP), text)?;
    Ok(format!("lists for the s21 car {target}, used with it"))
}

/// The car a folder of shared lists is for: the folder's name.
fn target_of(c: &Component) -> String {
    c.path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().to_ascii_lowercase())
}

/// What the shared tables' cache depends on for these components.
#[must_use]
pub fn stamps(fs: &dyn crate::files::Files, kept: &[&Component]) -> String {
    kept.iter()
        .filter_map(|c| c.built.as_ref())
        .map(|b| fs.read_string(&b.join(STAMP)).unwrap_or_default())
        .collect()
}

/// The game files the shared lists are in.
pub fn game_files() -> impl Iterator<Item = &'static str> {
    SHARED.iter().map(|s| s.file)
}

/// Whether `c` is a built s21 car or shared lists, whose tables [`edits`] makes.
#[must_use]
pub fn is_s21(c: &Component) -> bool {
    matches!(c.format, Format::S21 | Format::S21Dll | Format::S21Shared) && c.built.is_some()
}

/// Car `c` with its register fragment, name, parts and the entries it replaces whole (a change
/// file as that entry's diff, applied when the tables are merged); files of `overrides` (folders
/// of shared lists for a car) take the place of the car's own.
fn read_car(
    game: &mut Game,
    c: &Component,
    overrides: &[(String, &Path)],
    log: &mut Vec<String>,
) -> R<Car> {
    let (s, src) = car_of(game.files(), c)?;
    let name = s.name.to_ascii_lowercase();
    let mut car = Car::added(&name, c);
    log.extend(rows::s21(&mut car, &s, |p| src.read(p))?);
    let found = crate::read::cars::valet_of(game.files(), c);
    log.extend(crate::write::valet::with_car(
        game,
        &mut car,
        &s,
        found.as_ref(),
    ));
    for g in s.grafts.iter().filter(|g| g.like.is_none()) {
        let over = overrides
            .iter()
            .filter(|(t, _)| *t == name)
            .map(|(_, d)| Source::Dir(game.files().shared(), d.to_path_buf()))
            .find_map(|s| s.read(&g.path).ok());
        let file = match over {
            Some(f) => f,
            None => src.read(&g.path)?,
        };
        let archive = opt_hex(g.archive.as_ref())?.unwrap_or(0);
        let key = hex(&g.name)?;
        let rows = if file.starts_with(DIFF_MAGIC) && !over_itself(g)? {
            RowSet::Whole {
                bytes: graft_bytes(game, g, file)?.into(),
                virt: g.virt,
            }
        } else {
            rows::s21_whole(file, g.virt)?
        };
        car.shared.push(TableRows {
            table: TableId::Entry {
                file: g.file.clone(),
                archive,
                key,
            },
            rows,
        });
    }
    Ok(car)
}

/// Whether graft `g`, which replaces its entry (`name` of nested archive `archive`) whole, takes
/// its bytes from that entry itself (its `from` and `from_archive`), so its change file is that
/// entry's diff.
fn over_itself(g: &Graft) -> R<bool> {
    let archive = opt_hex(g.archive.as_ref())?.unwrap_or(0);
    let key = hex(&g.name)?;
    let from = opt_hex(g.from.as_ref())?;
    let from_archive = opt_hex(g.from_archive.as_ref())?.unwrap_or(archive);
    Ok(from == Some(key) && from_archive == archive)
}

/// The kept s21 components `kept` (priority order) as cars; folders of shared lists are read into
/// the car they are for. Lines for the log.
///
/// # Errors
/// A car's files do not read, or a change file over another entry is for other stock bytes.
pub fn cars(game: &mut Game, kept: &[&Component], log: &mut Vec<String>) -> R<Vec<Car>> {
    let overrides: Vec<(String, &Path)> = kept
        .iter()
        .filter(|c| c.format == Format::S21Shared)
        .map(|c| (target_of(c), c.path.as_path()))
        .collect();
    kept.iter()
        .filter(|c| c.format != Format::S21Shared)
        .map(|c| read_car(game, c, &overrides, log))
        .collect()
}

/// The changes of the game's shared tables for the kept s21 components `kept` (priority order):
/// [`cars`] merged ([`shared::merge`]).
///
/// # Errors
/// As [`cars`].
pub fn edits(game: &mut Game, kept: &[&Component], log: &mut Vec<String>) -> R<Vec<Edit>> {
    let cars = cars(game, kept, log)?;
    Ok(shared::merge(&cars, log).edits)
}

#[cfg(test)]
#[path = "s21cars_tests.rs"]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the s21 car, for the golden output's packs"
)]
pub(crate) mod tests;
