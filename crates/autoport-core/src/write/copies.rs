//! New cars from packs, put in the title with vicerpf's `car copy` (`carcopy.rs`) and as s21build
//! does (`s21cars.rs`), and room for every added model (`gameconfig.rs`).
//!
//! Before planning, [`build`] makes each waiting car-copy component's vicerpf mod files (a vicerpf
//! mod folder; an installer's `liste.txt` over `car copy`; the models and own records of a Czft
//! add-on, a `.bikepack` or a Vehicle Forge add-on, over `car copy` of its donor) and its
//! add-on files. After planning, [`shared`] puts the kept ones into the title's tables together and
//! raises the vehicle model pool. FORMATS.md -> "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read as _};
use std::num::{ParseIntError, TryFromIntError};
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;
use vicerpf_core::rpf::Entry;

use crate::cache::Cache;
use crate::error::{self, FileError};
use crate::files::{Host, Op};
use crate::ir::{Asset, Base, Car, Kind, Named, RowSet, Rows};
use crate::model::{CarCopy, Component, CopySource, Format, Pack, Staged, Support};
use crate::plan::Plan;
use crate::read::changeset::{CAR_FILES, CarFile};
use crate::read::formats::vicerpf;
use crate::read::register::Renaming;
use crate::read::rows;
use crate::write::apply::Serve;
use crate::write::bikepack;
use crate::write::carcopy::{self, Game};
use crate::write::catalogue;
use crate::write::czft;
use crate::write::multivia;
use crate::write::oasis;
use crate::write::s21build::psin_diff::Against;
use crate::{
    hash, read::scan, read::title, read::unpack, write::gameconfig, write::s21cars, write::shared,
};

type R<T> = Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Car(carcopy::Error),
    Title(title::Error),
    Unpack(unpack::Error),
    Vicerpf(vicerpf::Error),
    Pool(gameconfig::Error),
    S21(s21cars::Error),
    Oasis(oasis::Error),
    Bikepack(bikepack::Error),
    Forge(crate::read::forge::Error),
    Czft(czft::Error),
    Multivia(multivia::Error),
    /// A file is larger than any of its kind.
    TooBig(PathBuf),
    File(FileError),
    /// A file of the cache can't be read or written.
    Io(io::Error),
    /// The component names no donor car.
    NoDonor,
    /// A `modifs.zip` entry can't be read.
    ZipEntry {
        name: String,
        source: io::Error,
    },
    NoListe,
    /// A `liste.txt` line names an entry `modifs.zip` does not have.
    NoZipEntry {
        path: String,
        entry: String,
    },
    /// A size does not fit in memory.
    Size(TryFromIntError),
    /// `car copy` did not make a file the list names.
    NotMade(String),
    /// `car copy` made other bytes than the list's diff is for.
    OtherBytes(String),
    /// Neither form of the title's entry is the one the list's diff is for.
    NotTitleBytes(String),
    /// A file made is not the one the list names.
    NotListed(String),
    /// A cached range's name is not `<file>@<offset>`.
    RangeName,
    /// A cached range's offset is not hex.
    RangeOffset(ParseIntError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Car(e) => write!(f, "{e}"),
            Self::Title(e) => write!(f, "{e}"),
            Self::Unpack(e) => write!(f, "{e}"),
            Self::Vicerpf(e) => write!(f, "{e}"),
            Self::Pool(e) => write!(f, "{e}"),
            Self::S21(e) => write!(f, "{e}"),
            Self::Oasis(e) => write!(f, "{e}"),
            Self::Bikepack(e) => write!(f, "{e}"),
            Self::Forge(e) => write!(f, "{e}"),
            Self::Czft(e) => write!(f, "{e}"),
            Self::Multivia(e) => write!(f, "{e}"),
            Self::TooBig(p) => write!(f, "{}: too big", p.display()),
            Self::File(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::NoDonor => f.write_str("no donor"),
            Self::ZipEntry { name, source } => write!(f, "{name}: {source}"),
            Self::NoListe => f.write_str("no liste.txt"),
            Self::NoZipEntry { path, entry } => write!(f, "{path}: no {entry} in modifs.zip"),
            Self::Size(e) => write!(f, "{e}"),
            Self::NotMade(path) => write!(f, "{path}: car copy did not make it"),
            Self::OtherBytes(path) => write!(f, "{path}: car copy made other bytes"),
            Self::NotTitleBytes(path) => {
                write!(f, "{path}: not the title's bytes the diff is for")
            }
            Self::NotListed(path) => write!(f, "{path}: made other bytes than the pack lists"),
            Self::RangeName => f.write_str("bad range name"),
            Self::RangeOffset(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<carcopy::Error> for Error {
    fn from(e: carcopy::Error) -> Self {
        Self::Car(e)
    }
}

impl From<title::Error> for Error {
    fn from(e: title::Error) -> Self {
        Self::Title(e)
    }
}

impl From<unpack::Error> for Error {
    fn from(e: unpack::Error) -> Self {
        Self::Unpack(e)
    }
}

impl From<vicerpf::Error> for Error {
    fn from(e: vicerpf::Error) -> Self {
        Self::Vicerpf(e)
    }
}

impl From<gameconfig::Error> for Error {
    fn from(e: gameconfig::Error) -> Self {
        Self::Pool(e)
    }
}

impl From<s21cars::Error> for Error {
    fn from(e: s21cars::Error) -> Self {
        Self::S21(e)
    }
}

impl From<FileError> for Error {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
type Files = BTreeMap<String, Vec<u8>>;

const STAMP: &str = ".inputs";
/// The vicerpf mod files a built folder keeps for [`shared`] (a dot folder: not staged).
const MOD: &str = ".mod";
/// Bumped when the output for the same inputs changes.
const VERSION: &str = "carcopy 6";
/// Largest `modifs.zip` entry read.
const MAX_ENTRY: u64 = 256 << 20;
/// Title files a copy is made from.
const TITLE_FILES: [&str; 3] = ["packs.rpf", "levels.rpf", "data.rpf"];
/// Largest title file staged whole when entries in it change (`common.rpf`, with the tints list
/// that has no name to stage it by, is 6.6 MB), or rebuilt whole when they outgrow their room.
const WHOLE_MAX: u64 = 64 << 20;
/// The title folder's mount under vise-vfs `overrides/` (`g:/common.rpf`).
const TITLE_MOUNT: &str = "g";

/// The title file a package path stages whole (`overrides/g/common.rpf`: `common.rpf`).
#[must_use]
pub fn whole_file(rel: &str) -> Option<&str> {
    rel.strip_prefix(crate::write::package::OVERRIDES)?
        .strip_prefix('/')?
        .strip_prefix(TITLE_MOUNT)?
        .strip_prefix('/')
}

fn stamp(fs: &dyn crate::files::Files, paths: &[PathBuf]) -> String {
    format!("{VERSION}\n{}", crate::read::memo::file_stamps(fs, paths))
}

fn title_paths(title_dir: &Path) -> Vec<PathBuf> {
    TITLE_FILES.iter().map(|f| title_dir.join(f)).collect()
}

/// `files` written under `root`, by their path in it.
fn write_files<'a>(root: &'a Path, files: &'a Files) -> impl Iterator<Item = Op> + 'a {
    files.iter().map(|(rel, bytes)| Op::Write {
        at: root.join(rel),
        bytes: bytes.clone().into(),
    })
}

fn read_files(fs: &dyn crate::files::Files, root: &Path) -> R<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for f in scan::files_under(fs, root) {
        let Ok(rel) = f.strip_prefix(root) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let bytes = fs.read(&f).map_err(error::at(&f))?;
        out.insert(rel, Vec::from(bytes));
    }
    Ok(out)
}

/// A vicerpf mod folder's files; Autoport's own (`.autoport-unpacked`) are no part of the mod.
fn folder_files(fs: &dyn crate::files::Files, dir: &Path) -> R<BTreeMap<String, Vec<u8>>> {
    Ok(read_files(fs, dir)?
        .into_iter()
        .filter(|(rel, _)| !rel.split('/').any(|p| p.starts_with('.')))
        .collect())
}

/// A vicerpf mod with no new car but entries of the title's archives: put in the title's tables
/// with the car copies.
fn no_car_mod(c: &Component) -> bool {
    c.copy.is_none() && c.format == Format::Vicerpf
}

/// A zipped bike pack's files (`c.path`) over the copy's `files`: its own models and records, and
/// its manifest's handling and shape.
fn zip_files(
    fs: &dyn crate::files::Files,
    c: &Component,
    copy: &CarCopy,
    mut files: BTreeMap<String, Vec<u8>>,
) -> R<BTreeMap<String, Vec<u8>>> {
    let mut manifest = None;
    unpack::zip_entries(fs, &c.path, |name, is_dir, r| {
        let file = name.rsplit('/').next().unwrap_or(name);
        let of = CarFile {
            car: &copy.name,
            file,
        };
        let at = own_model(of)
            .map(|m| format!("stream/{m}"))
            .or_else(|| own_record(of, &files));
        if is_dir || (at.is_none() && name != bikepack::MANIFEST) {
            return Ok(true);
        }
        let mut b = Vec::new();
        r.take(MAX_ENTRY)
            .read_to_end(&mut b)
            .map_err(|source| Error::ZipEntry {
                name: name.to_owned(),
                source,
            })?;
        match at {
            Some(at) => {
                files.insert(at, b);
            }
            None => manifest = Some(b),
        }
        Ok::<_, Error>(true)
    })?;
    if let Some(m) = manifest {
        bikepack::handling(&mut files, &m).map_err(Error::Bikepack)?;
        bikepack::shape(&mut files, &copy.name, &m).map_err(Error::Bikepack)?;
    }
    Ok(files)
}

/// The vicerpf mod files of `c`; what of the pack is left out goes in `log`.
fn mod_files(
    game: &mut Game,
    c: &Component,
    copy: &CarCopy,
    log: &mut Vec<String>,
) -> R<BTreeMap<String, Vec<u8>>> {
    let made = |game: &mut Game| -> R<BTreeMap<String, Vec<u8>>> {
        let donor = copy.donor.as_deref().ok_or(Error::NoDonor)?;
        Ok(carcopy::copy(
            game,
            Renaming {
                donor,
                name: &copy.name,
            },
            Some(&copy.shown),
        )?
        .files)
    };
    match copy.source {
        CopySource::ModFolder => folder_files(game.files(), &c.path),
        CopySource::Models => {
            let mut files = made(game)?;
            let resources = c.path.join(oasis::RESOURCES);
            // OASIS's data files are its donor's with a link cleared: the copy's are used
            let (dir, records) = if c.format == Format::OasisAddon {
                (&resources, false)
            } else {
                (&c.path, true)
            };
            for f in scan::files_under(game.files(), dir) {
                let name = f
                    .file_name()
                    .map_or_else(Default::default, |n| n.to_string_lossy());
                let of = CarFile {
                    car: &copy.name,
                    file: &name,
                };
                let at = own_model(of)
                    .map(|m| format!("stream/{m}"))
                    .or_else(|| own_record(of, &files).filter(|_| records));
                if let Some(at) = at
                    && f.parent() == Some(dir.as_path())
                {
                    let b = game.files().read(&f).map_err(error::at(&f))?;
                    files.insert(at, Vec::from(b));
                }
            }
            // an installed Vehicle Forge add-on's own handling values
            let manifest = c.path.join(crate::read::forge::MANIFEST);
            if records && game.files().is_file(&manifest) {
                let m = game.files().read(&manifest).map_err(error::at(&manifest))?;
                let m = crate::read::forge::Manifest::read(&m).map_err(Error::Forge)?;
                crate::write::forge::handling(&mut files, &m).map_err(Error::Forge)?;
                crate::write::forge::texts(&mut files, &m).map_err(Error::Forge)?;
            }
            if c.format == Format::CzftAddon {
                log.extend(czft_rows(game, &mut files, &c.path, &copy.name)?);
            }
            Ok(files)
        }
        CopySource::ZipModels => {
            let files = made(game)?;
            zip_files(game.files(), c, copy, files)
        }
        CopySource::Recipe => recipe_files(game, &c.path, copy),
        CopySource::Liste => {
            let copied = made(game)?;
            liste_files(game, &c.path, &copied)
        }
    }
}

/// A Czft add-on's own handling row and class items, from the installer's tables next to its
/// folder `dir`, over the copy's.
fn czft_rows(game: &mut Game, files: &mut Files, dir: &Path, car: &str) -> R<Vec<String>> {
    let mut log = Vec::new();
    let tables = czft::tables(game.files(), dir);
    let read = |game: &Game, t: &Path| game.files().read(t).map_err(error::at(t));
    if let Some(t) = &tables.catalogue {
        let pack = read(&*game, t)?;
        let stock = s21cars::stock_register(game)?;
        let catalogues = Against {
            stock: &stock,
            pack: &pack,
        };
        let own = czft::catalogue(catalogues).map_err(Error::Czft)?;
        log.extend(own.log);
        if let Some(p) = own.piece {
            files.insert(PIECE.to_owned(), p);
            let names: Vec<String> = own.names.iter().map(u32::to_string).collect();
            files.insert(RECORDS.to_owned(), names.join("\n").into_bytes());
        }
    }
    if let Some(t) = &tables.handling {
        let pack = read(&*game, t)?;
        let (_, stock) = game.stock_forms(newcar::HANDLING)?;
        let table = Against {
            stock: &stock,
            pack: &pack,
        };
        log.extend(czft::handling(files, table, car).map_err(Error::Czft)?);
    }
    if let Some(t) = &tables.class {
        let pack = read(&*game, t)?;
        log.extend(czft::class(files, &pack, car).map_err(Error::Czft)?);
    }
    Ok(log)
}

/// `file` (any case) when it is one of car `car`'s models (`<car>.zft`, `_mid`, `_hi`) or its texture
/// dictionary (`<car>.ztd`, the name car copy gives the copy's textures), in lower case.
fn own_model(of: CarFile<'_>) -> Option<String> {
    let CarFile { car, file } = of;
    let name = file.to_ascii_lowercase();
    ["", "_mid", "_hi"]
        .iter()
        .map(|m| format!("{car}{m}.zft"))
        .chain([format!("{car}.ztd")])
        .any(|n| name == n)
        .then_some(name)
}

/// Where a car copy of `car` has the data file `file` names (`<file>.zmt` as a `.bikepack` names it,
/// `<car>_<file>.zmt` as Vehicle Forge does, any case), when the copy has it: the pack's own goes
/// there in its place.
fn own_record(of: CarFile<'_>, files: &Files) -> Option<String> {
    let CarFile { car, file } = of;
    let lower = file.to_ascii_lowercase();
    let stem = lower.strip_suffix(".zmt")?;
    let stem = stem
        .strip_prefix(car)
        .and_then(|s| s.strip_prefix('_'))
        .unwrap_or(stem);
    let at = carcopy::record_path(CarFile { car, file: stem });
    (CAR_FILES.contains(&stem) && files.contains_key(&at)).then_some(at)
}

/// Largest `MVP1` recipe read.
const MAX_RECIPE: u64 = 64 << 20;

/// An `MVP1` recipe's files, built from `car copy` of each of its donors to `copy.name`, but for
/// the manifest (the car is named by the copy).
fn recipe_files(game: &mut Game, dat: &Path, copy: &CarCopy) -> R<Files> {
    let bytes = read_capped(game.files(), dat, MAX_RECIPE)?;
    let recipe = vicerpf::build_recipe(&bytes)?;
    let mut sources = Files::new();
    for donor in &recipe.donors {
        let made = carcopy::copy(
            game,
            Renaming {
                donor,
                name: &copy.name,
            },
            Some(&copy.shown),
        )?;
        sources.extend(
            made.files
                .into_iter()
                .map(|(p, b)| (format!("{donor}/{p}"), b)),
        );
    }
    let mut files = multivia::build(&bytes, &sources).map_err(Error::Multivia)?;
    files.remove(multivia::MANIFEST);
    Ok(files)
}

fn read_capped(fs: &dyn crate::files::Files, path: &Path, max: u64) -> R<Vec<u8>> {
    let mut b = Vec::new();
    fs.open(path)
        .and_then(|f| f.take(max.saturating_add(1)).read_to_end(&mut b))
        .map_err(error::at(path))?;
    if u64::try_from(b.len()).map_or(true, |n| n > max) {
        return Err(Error::TooBig(path.to_path_buf()));
    }
    Ok(b)
}

/// An installer's files: `liste.txt` of `modifs.zip` over `car copy`'s.
fn liste_files(
    game: &mut Game,
    zip: &Path,
    copied: &BTreeMap<String, Vec<u8>>,
) -> R<BTreeMap<String, Vec<u8>>> {
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    unpack::zip_entries(game.files(), zip, |name, is_dir, r| {
        if !is_dir {
            let mut b = Vec::new();
            r.take(MAX_ENTRY)
                .read_to_end(&mut b)
                .map_err(|source| Error::ZipEntry {
                    name: name.to_owned(),
                    source,
                })?;
            entries.insert(name.to_owned(), b);
        }
        Ok::<_, Error>(true)
    })?;
    let text = entries
        .get("liste.txt")
        .and_then(|b| String::from_utf8(b.clone()).ok())
        .ok_or(Error::NoListe)?;
    let entry = |l: &vicerpf::Line| {
        entries.get(&l.entry).ok_or_else(|| Error::NoZipEntry {
            path: l.path.clone(),
            entry: l.entry.clone(),
        })
    };
    let mut out = BTreeMap::new();
    for l in vicerpf::liste(&text)? {
        let size = usize::try_from(l.size).map_err(Error::Size)?;
        let made = match l.kind {
            vicerpf::Kind::New => entry(&l)?.clone(),
            vicerpf::Kind::Copied => copied
                .get(&l.path)
                .ok_or_else(|| Error::NotMade(l.path.clone()))?
                .clone(),
            vicerpf::Kind::CopiedDiff => {
                let src = copied
                    .get(&l.path)
                    .ok_or_else(|| Error::NotMade(l.path.clone()))?;
                if Some(multivia::sha(src)) != l.source {
                    return Err(Error::OtherBytes(l.path));
                }
                let diff = entry(&l)?;
                vicerpf::Diff(diff).apply(src, size)?
            }
            vicerpf::Kind::StockDiff => {
                let forms = game.stock_forms(&l.path)?;
                let src = <[Vec<u8>; 2]>::from(forms)
                    .into_iter()
                    .find(|s| Some(multivia::sha(s)) == l.source)
                    .ok_or_else(|| Error::NotTitleBytes(l.path.clone()))?;
                let diff = entry(&l)?;
                vicerpf::Diff(diff).apply(&src, size)?
            }
        };
        if multivia::sha(&made) != l.sha256 {
            return Err(Error::NotListed(l.path));
        }
        out.insert(l.path, made);
    }
    Ok(out)
}

/// Makes each waiting car-copy component's vicerpf mod files and add-on files (`addon/`, staged
/// by the package) into `cache/carcopy/<key>`; each becomes ready, or refused with the reason.
/// Lines for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    title_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut log = Vec::new();
    let mut game: Option<Game> = None;
    for pack in packs.iter_mut() {
        for c in &mut pack.components {
            let mut copy = c.copy.clone();
            if (copy.is_none() && !no_car_mod(c)) || !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let key = hash::name_hash(&c.path.to_string_lossy());
            let out = cache.join("carcopy").join(format!("{key:016x}"));
            let mut paths = title_paths(title_dir);
            paths.extend(if host.is_dir(&c.path) {
                scan::files_under(host, &c.path)
            } else {
                vec![c.path.clone()]
            });
            if c.format == Format::CzftAddon {
                paths.extend(czft::tables(host, &c.path).paths());
            }
            let inputs = stamp(host, &paths);
            if host
                .read_string(&out.join(STAMP))
                .is_ok_and(|s| s == inputs)
            {
                log.push(format!("{} / {}: car copy made earlier", pack.id, c.label));
                c.records = own_names(host, &out);
                c.support = Support::Ready;
                c.built = Some(out);
                continue;
            }
            let mut left = Vec::new();
            let made = (|| -> R<usize> {
                let g = match &mut game {
                    Some(g) => g,
                    None => game.insert(Game::open(host, title_dir)?),
                };
                // PROJECT OASIS names no donor: its vehicleinfostr says which car it was made from
                if let Some(copy) = copy.as_mut()
                    && copy.donor.is_none()
                    && c.format == Format::OasisAddon
                {
                    let donor = oasis::donor(g, &c.path.join(oasis::RESOURCES), &copy.name)
                        .map_err(Error::Oasis)?;
                    copy.donor = Some(donor);
                    c.copy = Some(copy.clone());
                }
                let mut files = match &copy {
                    Some(copy) => mod_files(g, c, copy, &mut left)?,
                    None => folder_files(host, &c.path)?,
                };
                let own = [PIECE, RECORDS].map(|k| files.remove(k));
                // the shared tables are patched once, for all cars, in `shared`
                let addons = carcopy::addons(g, &files)?;
                write_built(host, &out, [&files, &addons], &own, &inputs)?;
                Ok(addons.len())
            })();
            log.extend(
                left.iter()
                    .map(|l| format!("{} / {}: {l}", pack.id, c.label)),
            );
            match made {
                Ok(n) => {
                    log.push(format!(
                        "{} / {}: car copy of {}: {n} add-on files",
                        pack.id,
                        c.label,
                        copy.as_ref()
                            .and_then(|c| c.donor.as_deref())
                            .unwrap_or("a vicerpf mod")
                    ));
                    c.support = Support::Ready;
                    c.records = own_names(host, &out);
                    c.built = Some(out);
                }
                Err(e) => {
                    log.push(format!("{} / {}: no car copy: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                }
            }
        }
    }
    log
}

/// A built copy into `out`, in place of what was there: its mod files, add-on files, own
/// catalogue records, and the stamp of its inputs last.
fn write_built(
    host: &dyn Host,
    out: &Path,
    [files, addons]: [&Files; 2],
    own: &[Option<Vec<u8>>; 2],
    inputs: &str,
) -> R<()> {
    let (mods, adds) = (out.join(MOD), out.join(ADDON));
    let mut ops = vec![Op::Remove(out.to_path_buf())];
    ops.extend(write_files(&mods, files));
    ops.extend(write_files(&adds, addons));
    for (name, b) in [PIECE, RECORDS].iter().zip(own) {
        if let Some(b) = b {
            ops.push(Op::Write {
                at: out.join(name),
                bytes: b.clone().into(),
            });
        }
    }
    ops.push(Op::Write {
        at: out.join(STAMP),
        bytes: bytes::Bytes::copy_from_slice(inputs.as_bytes()),
    });
    Ok(crate::files::apply(host, out, ops)?)
}

/// The folder of a built copy with its add-on files.
const ADDON: &str = "addon";
/// A built copy's own records of the vehicle catalogue (a Czft add-on's), as an `S21REG01`
/// piece: merged into the catalogue in place of rows cloned from its donor.
const PIECE: &str = ".catalogue.s21reg";
/// The names of those records, one number a line.
const RECORDS: &str = ".catalogue.records";

/// The names of a built copy's own catalogue records ([`RECORDS`]); none when it has none.
fn own_names(fs: &dyn crate::files::Files, out: &Path) -> Vec<u32> {
    let text = fs.read_string(&out.join(RECORDS)).unwrap_or_default();
    text.lines().filter_map(|l| l.parse().ok()).collect()
}

/// Each kept car copy's catalogue inputs into `stock`, from its [`built_car`].
///
/// The donor of rows it clones, whether it has its own handling row to link ([`catalogue::AddOn::handling`]), and
/// its own catalogue values ([`catalogue::AddOn::sets`]).
pub fn catalogue_inputs(
    fs: &dyn crate::files::Files,
    packs: &[Pack],
    plan: &Plan,
    stock: &mut catalogue::Stock,
) {
    for at in &plan.kept {
        let c = &packs[at.pack].components[at.component];
        let (Some(copy), Some(built)) = (&c.copy, &c.built) else {
            continue;
        };
        let Ok(car) = built_car(fs, c, built) else {
            continue;
        };
        if let (Kind::AddOn { donor: Some(d) }, Base::CloneDonor) = (&car.kind, &car.catalogue.base)
        {
            stock
                .donors
                .entry(copy.name.clone())
                .or_insert_with(|| d.to_string());
        }
        if own_handling_info(fs, built, copy) {
            stock.handling.insert(copy.name.clone());
        }
        if !car.catalogue.fields.is_empty() {
            stock.sets.insert(copy.name.clone(), car.catalogue.fields);
        }
    }
}

/// What every kept new car shares: the title's tables with all of them, and the room for them.
#[derive(Debug, Default)]
pub struct Shared {
    /// Files for the VISE package.
    pub staged: Vec<Staged>,
    /// The same tables as byte ranges of the title's files, for hosts without vise-vfs (only
    /// tables whose decoded size stays the same; `rechunk.rs`).
    pub serve: Vec<Serve>,
    pub log: Vec<String>,
    /// The vehicle catalogue decoded, when s21 cars changed it: the package builds car copies'
    /// rows over it, so both go in one table ([`catalogue::Stock::over`]).
    pub catalogue: Option<Vec<u8>>,
    /// Title files rebuilt whole, their table changed: staged and served in place of their byte
    /// ranges only when the host turned the title's signature check off
    /// ([`crate::session::Session::unsigned`]).
    pub unsigned: Vec<Unsigned>,
}

/// A title file rebuilt whole ([`crate::read::title::Title::rebuild_file`]).
#[derive(Debug, Clone)]
pub struct Unsigned {
    /// The title file (`common.rpf`).
    pub file: String,
    /// Where it is, and its path in the package (`overrides/g/common.rpf`).
    pub staged: Staged,
}

/// The package folder the shared files go in.
const FOLDER: &str = "_shared";

/// The models the kept components add (sorted, once each), and the components that are new cars.
fn new_cars<'a>(packs: &'a [Pack], plan: &Plan) -> (Vec<&'a str>, NewCars<'a>) {
    let kept: Vec<&Component> = plan
        .kept
        .iter()
        .map(|at| &packs[at.pack].components[at.component])
        .collect();
    let mut added: Vec<&str> = kept
        .iter()
        .flat_map(|c| c.adds.iter().map(String::as_str))
        .collect();
    added.sort_unstable();
    added.dedup();
    let cars = NewCars {
        copies: kept
            .iter()
            .copied()
            .filter(|c| (c.copy.is_some() || no_car_mod(c)) && c.built.is_some())
            .collect(),
        s21: kept
            .iter()
            .copied()
            .filter(|c| s21cars::is_s21(c))
            .collect(),
    };
    (added, cars)
}

/// Puts the kept car-copy components in the title's tables together, and raises the vehicle model
/// pool to the stock size plus every model kept components add. Written to `cache/carcopy/shared`.
#[must_use]
pub fn shared(
    host: &dyn Host,
    packs: &[Pack],
    plan: &Plan,
    title_dir: &Path,
    cache: Cache<'_>,
) -> Shared {
    let mut out = Shared::default();
    let (added, cars) = new_cars(packs, plan);
    if added.is_empty() && cars.copies.is_empty() && cars.s21.is_empty() {
        return out;
    }
    let dir = cache.join("carcopy").join("shared");
    let inputs = shared_inputs(host, title_dir, &added, &cars);
    if host
        .read_string(&dir.join(STAMP))
        .is_ok_and(|s| s == inputs)
        && let Ok(cached) = cached(host, &dir)
    {
        out = cached;
        out.log
            .push("new cars' shared tables made earlier".to_owned());
        return out;
    }
    let done = (|| -> R<()> {
        let mut game = Game::open(host, title_dir)?;
        let (mut files, changed) = tables(&mut game, &cars, added.len(), &mut out.log)?;
        out.catalogue = register(&changed);
        let rebuilt = ranges(&game, title_dir, changed, &mut out, &mut files);
        let ranges: Files = out
            .serve
            .iter()
            .map(|s| (format!("{}@{:x}", s.file, s.offset), s.bytes.to_vec()))
            .collect();
        let (rebuilt_dir, serve_dir) = (dir.join(UNSIGNED), dir.join(SERVE));
        let mut ops = vec![Op::Remove(dir.clone())];
        ops.extend(write_files(&dir, &files));
        ops.extend(write_files(&rebuilt_dir, &rebuilt));
        ops.extend(write_files(&serve_dir, &ranges));
        ops.push(Op::Write {
            at: dir.join(LOG),
            bytes: out.log.join("\n").into_bytes().into(),
        });
        if let Some(b) = &out.catalogue {
            ops.push(Op::Write {
                at: dir.join(CATALOGUE),
                bytes: b.clone().into(),
            });
        }
        ops.push(Op::Write {
            at: dir.join(STAMP),
            bytes: bytes::Bytes::copy_from_slice(inputs.as_bytes()),
        });
        crate::files::apply(host, &dir, ops)?;
        out.unsigned = unsigned(host, &rebuilt_dir);
        out.staged = files
            .keys()
            .map(|rel| Staged {
                src: dir.join(rel),
                rel: rel.clone(),
            })
            .collect();
        Ok(())
    })();
    if let Err(e) = done {
        out.log.push(format!("new cars' shared tables: {e}"));
        out.staged.clear();
        out.serve.clear();
        out.unsigned.clear();
    }
    out
}

/// The kept components with new cars: car copies (and packs of models with no car mod), and s21
/// cars.
struct NewCars<'a> {
    copies: Vec<&'a Component>,
    s21: Vec<&'a Component>,
}

/// What [`shared`] is made from, to tell whether its cache is current.
fn shared_inputs(
    fs: &dyn crate::files::Files,
    title_dir: &Path,
    added: &[&str],
    cars: &NewCars<'_>,
) -> String {
    let NewCars { copies, s21 } = cars;
    let mut inputs = format!(
        "{}added {}\n",
        stamp(fs, &title_paths(title_dir)),
        added.join(" ")
    );
    inputs.push_str(&crate::read::memo::file_stamps(
        fs,
        s21cars::title_files().map(|f| title_dir.join(f)),
    ));
    for b in copies.iter().filter_map(|c| c.built.as_deref()) {
        inputs.push_str(&fs.read_string(&b.join(STAMP)).unwrap_or_default());
    }
    inputs.push_str(&s21cars::stamps(fs, s21));
    inputs
}

/// The vehicle catalogue among `changed`, decoded.
fn register(changed: &[Changed]) -> Option<Vec<u8>> {
    let key = hash::name_hash(catalogue::NAME);
    changed
        .iter()
        .find(|(_, e, _)| e.name == key)
        .map(|(_, _, b)| b.clone())
}

/// Where [`shared`] keeps the byte ranges (`<file>@<offset hex>`) and its log lines.
const SERVE: &str = ".serve";
const LOG: &str = ".log";
/// Where [`shared`] keeps the title files rebuilt whole ([`Shared::unsigned`]), by their path in
/// the package.
const UNSIGNED: &str = ".unsigned";

/// The title files rebuilt whole under `dir`, by their path in the package.
fn unsigned(fs: &dyn crate::files::Files, dir: &Path) -> Vec<Unsigned> {
    scan::files_under(fs, dir)
        .into_iter()
        .filter_map(|src| {
            let rel = src.strip_prefix(dir).ok()?;
            let rel = rel.to_string_lossy().replace('\\', "/");
            let file = whole_file(&rel)?.to_owned();
            Some(Unsigned {
                file,
                staged: Staged { src, rel },
            })
        })
        .collect()
}
/// Where [`shared`] keeps [`Shared::catalogue`].
const CATALOGUE: &str = ".catalogue";

/// What [`shared`] wrote to `dir` before.
fn cached(fs: &dyn crate::files::Files, dir: &Path) -> R<Shared> {
    let mut out = Shared::default();
    for f in scan::files_under(fs, dir) {
        let Ok(rel) = f.strip_prefix(dir) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !rel.starts_with('.') {
            out.staged.push(Staged { src: f, rel });
        }
    }
    for (name, bytes) in read_files(fs, &dir.join(SERVE))? {
        let (file, offset) = name.rsplit_once('@').ok_or(Error::RangeName)?;
        let offset = u64::from_str_radix(offset, crate::read::formats::text::HEX)
            .map_err(Error::RangeOffset)?;
        out.serve.push(Serve {
            file: file.to_owned(),
            offset,
            bytes: bytes.into(),
        });
    }
    // s21's table staged: its decoded copy too (a cache from before it was kept is made again)
    if out
        .staged
        .iter()
        .any(|s| s.rel == crate::write::package::CATALOGUE)
    {
        out.catalogue = Some(Vec::from(fs.read(&dir.join(CATALOGUE))?));
    }
    out.unsigned = unsigned(fs, &dir.join(UNSIGNED));
    out.log = fs
        .read_string(&dir.join(LOG))?
        .lines()
        .map(str::to_owned)
        .collect();
    Ok(out)
}

/// `changed` as byte ranges into `out`, or a log line why not; and each title file they fall in, up
/// to [`WHOLE_MAX`], whole with them laid over into `files` (vise-vfs `overrides/g/`). Returns the
/// title files, up to [`WHOLE_MAX`], with an entry that does not fit its room rebuilt whole with
/// all of theirs, by their path in the package ([`Shared::unsigned`]).
fn ranges(
    game: &Game,
    title_dir: &Path,
    changed: Vec<Changed>,
    out: &mut Shared,
    files: &mut Files,
) -> Files {
    let mut by_file: BTreeMap<String, title::Patches> = BTreeMap::new();
    // each top-level archive's changes, and whether one of them does not fit its room
    let mut by_archive = ByArchive::new();
    // files with a change in a nested archive, which a rebuild of the top one would lose
    let mut nested = Vec::new();
    for (a, e, bytes) in changed {
        let rewritten = game.title().rewrite_entry(a, &e, &bytes);
        if let Some((file, _)) = game.title().label(a).split_once('/') {
            nested.push(file.to_owned());
        } else {
            let (all, outgrown) = by_archive.entry(a).or_default();
            *outgrown |= rewritten.is_err();
            all.push((e.clone(), bytes));
        }
        match rewritten {
            Ok((file, patches)) => {
                out.log.push(format!(
                    "{}/{:016x}: {} byte ranges",
                    game.title().label(a),
                    e.name,
                    patches.len()
                ));
                by_file
                    .entry(file.clone())
                    .or_default()
                    .extend(patches.iter().cloned());
                out.serve
                    .extend(patches.into_iter().map(|(offset, bytes)| Serve {
                        file: file.clone(),
                        offset,
                        bytes: bytes.into(),
                    }));
            }
            Err(err) => out.log.push(format!("not served as byte ranges: {err}")),
        }
    }
    for (file, patches) in by_file {
        match whole(game.files(), &title_dir.join(&file), &patches) {
            Ok(Some(b)) => {
                let rel = format!("{}/{TITLE_MOUNT}/{file}", crate::write::package::OVERRIDES);
                out.log.push(format!("{file}: staged whole as {rel}"));
                files.insert(rel, b);
            }
            Ok(None) => {}
            Err(err) => out.log.push(format!("{file}: not staged whole: {err}")),
        }
    }
    by_archive.retain(|a, (_, outgrown)| {
        let file = game.title().label(*a);
        let keep = !*outgrown || !nested.iter().any(|n| n == file);
        if !keep {
            out.log.push(format!(
                "{file}: not rebuilt whole: a nested archive of it changes too"
            ));
        }
        keep
    });
    rebuilt(game, title_dir, by_archive, &mut out.log)
}

/// Each top-level archive's changed entries with their new bytes, and whether one of them does
/// not fit its room.
type ByArchive = BTreeMap<usize, (Vec<(Entry, Vec<u8>)>, bool)>;

/// The title files of the archives in `by_archive` with a change that does not fit its room, up to
/// [`WHOLE_MAX`], rebuilt whole with all their changes, by their path in the package.
fn rebuilt(game: &Game, title_dir: &Path, by_archive: ByArchive, log: &mut Vec<String>) -> Files {
    let mut out = Files::new();
    for (a, (all, outgrown)) in by_archive {
        let file = game.title().label(a).to_owned();
        let small = game
            .files()
            .meta(&title_dir.join(&file))
            .is_ok_and(|m| m.len <= WHOLE_MAX);
        if !outgrown || !small {
            continue;
        }
        let n = all.len();
        match game.title().rebuild_file(a, all) {
            Ok((file, bytes)) => {
                log.push(format!(
                    "{file}: rebuilt whole with {n} changed entries, loaded only with the title's signature check off"
                ));
                out.insert(
                    format!("{}/{TITLE_MOUNT}/{file}", crate::write::package::OVERRIDES),
                    bytes,
                );
            }
            Err(e) => log.push(format!("{file}: not rebuilt whole: {e}")),
        }
    }
    out
}

/// The title file at `path` with `patches` laid over it, when it is at most [`WHOLE_MAX`].
fn whole(
    fs: &dyn crate::files::Files,
    path: &Path,
    patches: &title::Patches,
) -> io::Result<Option<Vec<u8>>> {
    let size = fs.meta(path)?.len;
    if size > WHOLE_MAX {
        return Ok(None);
    }
    let mut b = Vec::from(fs.read(path)?);
    for (at, p) in patches {
        let range = usize::try_from(*at)
            .ok()
            .and_then(|at| Some(at..at.checked_add(p.len())?));
        let Some(to) = range.and_then(|r| b.get_mut(r)) else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a byte range past the file's end",
            ));
        };
        to.copy_from_slice(p);
    }
    Ok(Some(b))
}

/// A title entry changed: (archive, entry, new decoded bytes).
type Changed = (usize, Entry, Vec<u8>);

/// The file name of copy `copy`'s own handling info (`<car>_handlinginfo.zmt`).
fn handling_info(copy: &CarCopy) -> String {
    format!(
        "{}.zmt",
        CarFile {
            car: &copy.name,
            file: "handlinginfo"
        }
        .loose_name()
    )
}

/// Whether the built copy in `built` has a `handlinginfo` of its own among its add-on files, so
/// a handling row cloned from its donor's.
fn own_handling_info(fs: &dyn crate::files::Files, built: &Path, copy: &CarCopy) -> bool {
    fs.is_file(&built.join(ADDON).join(handling_info(copy)))
}

/// A built copy's car. Its catalogue rows: its own records ([`PIECE`]) when it has them, else
/// its donor's cloned, with an installed Vehicle Forge add-on's own values set over them. Its
/// handling row: cloned from the donor's by `car copy` when a `handlinginfo` is among its add-on
/// files, else the donor's own; a PROJECT OASIS add-on's own handling file given whole
/// (`rows::oasis_handling`). A vicerpf mod with no car is held as a car by its label.
///
/// # Errors
/// Its records do not read.
fn built_car(fs: &dyn crate::files::Files, c: &Component, built: &Path) -> R<Car> {
    let mut car = Car::of(c)
        .into_iter()
        .next()
        .unwrap_or_else(|| Car::added(&c.label, c));
    let piece = built.join(PIECE);
    if fs.is_file(&piece) {
        let rows = Vec::from(fs.read(&piece).map_err(error::at(&piece))?);
        car.catalogue = Rows::from(Base::Given(RowSet::Register(rows)));
    }
    if let Some(copy) = &c.copy {
        if !own_handling_info(fs, built, copy) {
            car.handling.base = Base::Stock;
        }
        let own = c.path.join(oasis::RESOURCES).join(handling_info(copy));
        if c.format == Format::OasisAddon && fs.is_file(&own) {
            let file = Vec::from(fs.read(&own).map_err(error::at(&own))?);
            rows::oasis_handling(&mut car, file);
        }
    }
    // read when scanned, which refuses a manifest whose values don't read
    // (`read_forge_installed`)
    let manifest = c.path.join(crate::read::forge::MANIFEST);
    let sets = fs
        .read(&manifest)
        .ok()
        .and_then(|m| crate::read::forge::Manifest::read(&m).ok())
        .and_then(|m| crate::read::forge::catalogue(&m).ok());
    car.catalogue.fields = sets.unwrap_or_default();
    Ok(car)
}

/// A built copy's car ([`built_car`]) with its vicerpf mod's files ([`MOD`]) as its assets and
/// their patches as its rows.
fn copy_car(fs: &dyn crate::files::Files, c: &Component, built: &Path) -> R<Car> {
    let mut car = built_car(fs, c, built)?;
    car.assets = mod_assets(fs, &built.join(MOD))?;
    // its streamed files (models) are no rows
    let wanted: Vec<Named> = car
        .assets
        .iter()
        .filter(|n| !n.name.starts_with(rows::STREAM))
        .cloned()
        .collect();
    let files = carcopy::read_assets(fs, &wanted)?;
    rows::vicerpf(&mut car, &files).map_err(|e| Error::Car(e.into()))?;
    Ok(car)
}

/// The files under `root` (a vicerpf mod folder) as assets, by their path in it.
fn mod_assets(fs: &dyn crate::files::Files, root: &Path) -> R<Vec<Named>> {
    let mut out = Vec::new();
    for f in scan::files_under(fs, root) {
        let Ok(rel) = f.strip_prefix(root) else {
            continue;
        };
        let name = rel.to_string_lossy().replace('\\', "/");
        let len = fs.meta(&f).map_err(error::at(&f))?.len;
        out.push(Named {
            name,
            asset: Asset::File {
                path: f,
                offset: 0,
                len,
            },
        });
    }
    Ok(out)
}

/// The shared files by their path in the package, and the title entries they change.
fn tables(
    game: &mut Game,
    new: &NewCars<'_>,
    added: usize,
    log: &mut Vec<String>,
) -> R<(Files, Vec<Changed>)> {
    let NewCars { copies, s21 } = new;
    let mut files = BTreeMap::new();
    let mut cars = s21cars::cars(game, s21, log)?;
    // car copies after the s21 cars
    let mut own = 0;
    for c in copies {
        let Some(built) = c.built.as_deref() else {
            continue;
        };
        let car = copy_car(game.files(), c, built)?;
        own += usize::from(matches!(car.catalogue.base, Base::Given(_)));
        if matches!(car.handling.base, Base::Given(_)) {
            log.push(format!(
                "{}: its own handling file left out; the car copy's row, its donor's, is used",
                car.id
            ));
        }
        cars.push(car);
    }
    if own > 0 {
        log.push(format!(
            "{}: {own} car copies' own records",
            catalogue::NAME
        ));
    }
    let mut changed = if cars.is_empty() {
        Vec::new()
    } else {
        if let Err(e) = crate::ir::vise::tables(&cars) {
            log.push(e.to_string());
        }
        let merged = shared::merge(&cars, log);
        let i = carcopy::install_merged(game, &cars, merged)?;
        log.extend(i.left_out);
        for (name, b) in i.tables {
            files.insert(format!("stream/{FOLDER}/{name}"), b);
        }
        for (rel, b) in i.overrides {
            files.insert(format!("{}/{rel}", crate::write::package::OVERRIDES), b);
        }
        i.changed
    };
    if added > 0 {
        let (path, a, e, raised, from) = pool(game, added)?;
        log.push(format!(
            "{}: {} pool {from} -> {}, for {added} added models",
            gameconfig::NAME,
            gameconfig::VEHICLE_POOL,
            from.saturating_add(u32::try_from(added).unwrap_or(u32::MAX)),
        ));
        let loose = title::loose(&e, &raised)?;
        let name = path.rsplit('/').next().unwrap_or(&path);
        files.insert(format!("stream/{FOLDER}/{name}"), loose.clone());
        files.insert(
            format!("{}/platform/{path}", crate::write::package::OVERRIDES),
            loose,
        );
        changed.push((a, e, raised));
    }
    Ok((files, changed))
}

/// The title's `data/gameconfig` with the vehicle model pool raised by `added`: (its path in
/// `data.rpf` with the extension, archive, entry, raised bytes, stock size).
fn pool(game: &mut Game, added: usize) -> R<(String, usize, Entry, Vec<u8>, u32)> {
    let t = game.title_mut();
    let (a, e) = t.find(gameconfig::ARCHIVE, hash::name_hash(gameconfig::NAME))?;
    let ext = e.ty.and_then(|ty| t.ext(ty)).unwrap_or("zmt").to_owned();
    let mut bytes = t.read_entry(a, &e)?;
    let (_, stock) = gameconfig::vehicle_pool(&bytes)?;
    let size = stock.saturating_add(u32::try_from(added).unwrap_or(u32::MAX));
    gameconfig::raise_vehicle_pool(&mut bytes, size)?;
    Ok((format!("{}.{ext}", gameconfig::NAME), a, e, bytes, stock))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Memory;

    #[test]
    fn own_files_are_the_models_and_the_texture_dictionary() {
        for f in ["Mine.zft", "mine_mid.zft", "mine_HI.zft", "mine.ztd"] {
            assert_eq!(
                own_model(CarFile {
                    car: "mine",
                    file: f
                }),
                Some(f.to_ascii_lowercase())
            );
        }
        for f in ["mine_hi.ztd", "other.zft", "mine.zmt", "mine_lo.zft"] {
            assert_eq!(
                own_model(CarFile {
                    car: "mine",
                    file: f
                }),
                None
            );
        }
    }
    use crate::model::Format;
    use vicerpf_cars::texttable;
    use vicerpf_core::hash::joaat;

    /// Kept car copies give the catalogue their donors, a handling row when they have a
    /// `handlinginfo` of their own, and a Vehicle Forge add-on's catalogue values.
    #[test]
    fn copies_give_the_catalogue_donors_and_handling() {
        let host = Memory::new();
        let dir = PathBuf::from("catin");
        let comp = |name: &str| {
            let built = dir.join(name);
            host.put_dir(&built.join(ADDON));
            let mut c = Component::new(Format::BikePack, dir.join(name), name);
            c.copy = Some(CarCopy {
                name: name.into(),
                shown: name.into(),
                donor: Some("donor1".into()),
                source: CopySource::ZipModels,
            });
            c.built = Some(built);
            c
        };
        let (with, without, own) = (comp("withrow"), comp("norow"), comp("ownrows"));
        host.put(&dir.join("ownrows").join(PIECE), *b"S21REG01");
        host.put(&dir.join("ownrows").join(RECORDS), "42\nnot a name\n7");
        assert_eq!(own_names(&host, &dir.join("ownrows")), [0x2a, 7]);
        assert_eq!(own_names(&host, &dir.join("norow")), Vec::<u32>::new());
        let info = dir
            .join("withrow")
            .join(ADDON)
            .join("withrow_handlinginfo.zmt");
        host.put(&info, *b"h");
        let manifest = dir.join("withrow").join(crate::read::forge::MANIFEST);
        host.put(&manifest, br#"{"vehicleClass": "SPORT"}"#.as_slice());
        let packs = vec![Pack {
            id: "p".into(),
            root: dir.clone(),
            components: vec![with, without, own],
            skipped: Vec::new(),
            errors: Vec::new(),
        }];
        let plan = Plan {
            kept: (0..3)
                .map(|component| crate::plan::At { pack: 0, component })
                .collect(),
            ..Plan::default()
        };
        let mut stock = catalogue::Stock::synthetic(&[]);
        catalogue_inputs(&host, &packs, &plan, &mut stock);
        assert_eq!(stock.donors["withrow"], "donor1");
        assert_eq!(stock.donors["norow"], "donor1");
        // its own records go in the catalogue, not a clone of its donor's
        assert!(!stock.donors.contains_key("ownrows"));
        assert_eq!(stock.handling.iter().collect::<Vec<_>>(), ["withrow"]);
        assert_eq!(stock.sets.keys().collect::<Vec<_>>(), ["withrow"]);
    }

    /// A `.bikepack`'s models and data files, in its `bike/` folder, over `car copy` of its `base`,
    /// and its handling values in the copied record.
    #[test]
    fn a_bikepack_s_models_over_the_copy() {
        use vicerpf_cars::newcar::tests::MASS;
        let host = Memory::new();
        let dir = crate::fixture::title(&host, "bikepack_models");
        let mut game = Game::fixture(&host, &dir);
        let zip = dir.join("bike.bikepack");
        let mass = format!(
            r#"{{"handling": {{"{}/{}": [1234.5]}}}}"#,
            &MASS[0][3..],
            &MASS[1][3..]
        );
        host.put(
            &zip,
            unpack::tests::zip(&[
                (b"pack.json", mass.as_bytes()),
                (b"bike/mybike.zft", b"own model"),
                (b"bike/MyBike_hi.zft", b"own hi model"),
                (b"bike/other.zft", b"not this car's"),
                (b"bike/vehicleinfo.zmt", b"own record"),
                (b"bike/nothing.zmt", b"no record of a car"),
            ]),
        );
        let mut c = Component::new(Format::BikePack, zip, "My Bike");
        let copy = CarCopy {
            name: "mybike".into(),
            shown: "My Bike".into(),
            donor: Some(crate::fixture::CAR.into()),
            source: CopySource::ZipModels,
        };
        c.copy = Some(copy.clone());
        let files = mod_files(&mut game, &c, &copy, &mut Vec::new()).unwrap();
        assert_eq!(files["stream/mybike.zft"], b"own model");
        assert_eq!(files["stream/mybike_hi.zft"], b"own hi model");
        // the copy's own `_mid` stays, and nothing of another car comes in
        assert!(files.contains_key("stream/mybike_mid.zft"));
        assert!(
            !files
                .keys()
                .any(|k| k.contains("other") || k.contains("nothing"))
        );
        assert_eq!(
            files[&carcopy::record_path(CarFile {
                car: "mybike",
                file: "vehicleinfo"
            })],
            b"own record"
        );
        let handling = String::from_utf8_lossy(&files[&bikepack::patch_path()]).into_owned();
        assert!(handling.contains(">1234.5<"), "{handling}");
    }

    /// A vicerpf mod with no new car: its patch put in the title's table, staged as the car
    /// copies' tables are; an entry the title doesn't have is logged.
    #[test]
    fn a_vicerpf_mod_with_no_car_changes_the_title_s_tables() {
        let host = Memory::new();
        let dir = crate::fixture::title(&host, "nocar_mod");
        let mut game = Game::fixture(&host, &dir);
        let made = carcopy::copy(
            &mut game,
            Renaming {
                donor: crate::fixture::CAR,
                name: "nocarx",
            },
            None,
        )
        .unwrap();
        let packs_dir = dir.join("packs");
        let m = packs_dir.join("nocar");
        let patch = bikepack::patch_path();
        let files = [
            ("vicerpf-mod.json", br#"{"name": "nocar"}"#.to_vec()),
            (patch.as_str(), made.files[&patch].clone()),
            ("data.rpf/data/nothing.zmt", b"no such entry".to_vec()),
        ];
        for (rel, bytes) in files {
            host.put(&m.join(rel), bytes);
        }
        let packs = [scan::scan(&host, "nocar", &m)];
        let c = &packs[0].components[0];
        assert!(c.copy.is_none() && no_car_mod(c), "{c:?}");
        let files = folder_files(&host, &c.path).unwrap();
        let i = carcopy::install(&mut game, &[&files], Vec::new()).unwrap();
        assert!(i.tables.contains_key("vehiclehandling.zmt"));
        assert!(
            i.left_out
                .iter()
                .any(|l| l.starts_with("data.rpf/data/nothing.zmt: ")),
            "{:?}",
            i.left_out
        );
    }

    /// A Czft add-on's own handling row, from the installer's whole table, in the copied record.
    #[test]
    fn a_czft_add_on_s_own_handling_row() {
        use vicerpf_cars::newcar::tests::{MASS, handled};
        let host = Memory::new();
        let dir = crate::fixture::title(&host, "czft_handling");
        let mut game = Game::fixture(&host, &dir);
        let car = dir.join("car").join("czcar");
        host.put_dir(&car);
        let own: &[_] = &[(MASS, 1000.0)];
        let mine: &[_] = &[(MASS, 1234.5)];
        let table = handled(&[
            ("fast", 11, "", own),
            ("other", 12, "", own),
            ("fast", 13, "", own),
            ("czcar", 14, "", mine),
        ]);
        host.put(&dir.join("car").join("vehiclehandling.zmt"), table);
        let mut c = Component::new(Format::CzftAddon, car, "czcar");
        let copy = CarCopy {
            name: "czcar".into(),
            shown: "czcar".into(),
            donor: Some(crate::fixture::CAR.into()),
            source: CopySource::Models,
        };
        c.copy = Some(copy.clone());
        let mut log = Vec::new();
        let files = mod_files(&mut game, &c, &copy, &mut log).unwrap();
        let handling = String::from_utf8_lossy(&files[&bikepack::patch_path()]).into_owned();
        assert!(handling.contains(">1234.5<"), "{handling}");
        assert_eq!(
            log,
            [
                // the row's own number (the fixture's second field) and its mass
                "vehiclehandling.zmt: 1 values and 1 fields of its own"
            ]
        );
    }

    /// An installed Vehicle Forge add-on's `handlingOverrides`, in the copied record, and its own
    /// name among the copy's labels.
    #[test]
    fn a_forge_add_on_s_handling_overrides() {
        let host = Memory::new();
        let dir = crate::fixture::title(&host, "forge_overrides");
        let mut game = Game::fixture(&host, &dir);
        let car = dir.join("forgecar");
        host.put_dir(&car);
        let key = |k: &str| format!("{:08x}", hash::joaat_exact(k));
        let manifest = serde_json::json!({"modelId": "forgecar",
            "handlingOverrides": {"fMass": 1234.5}, "labelVersion": 1,
            "identity": {"name": "Forge Car", "manufacturer": ""},
            "localization": {key("vsdk_name_forgecar"): "Forge Car", key("vsdk_make_forgecar"): ""}});
        host.put(
            &car.join(crate::read::forge::MANIFEST),
            manifest.to_string(),
        );
        let mut c = Component::new(Format::ViseStream, car, "forgecar");
        let copy = CarCopy {
            name: "forgecar".into(),
            shown: "forgecar".into(),
            donor: Some(crate::fixture::CAR.into()),
            source: CopySource::Models,
        };
        c.copy = Some(copy.clone());
        let files = mod_files(&mut game, &c, &copy, &mut Vec::new()).unwrap();
        let handling = String::from_utf8_lossy(&files[&bikepack::patch_path()]).into_owned();
        assert!(handling.contains(">1234.5<"), "{handling}");
        let labels = &files[&carcopy::labels::english()];
        let labels = texttable::from_json(labels).unwrap();
        let name = joaat("vsdk_name_forgecar");
        assert!(labels.contains(&(name, "Forge Car".into())), "{labels:?}");
    }
}
