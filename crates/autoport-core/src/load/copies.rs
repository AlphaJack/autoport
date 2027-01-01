//! New cars from packs, put in the game with vicerpf's `car copy` (`carcopy.rs`) and as s21build
//! does (`s21cars.rs`), and room for every added model (`gameconfig.rs`).
//!
//! Before planning, [`build`] makes each waiting car-copy component's vicerpf mod files (a vicerpf
//! mod folder; an installer's `liste.txt` over `car copy`; the models and own records of a Czft
//! add-on, a `.bikepack`, a Vehicle Forge or an `LNcarLoader` add-on, over `car copy` of its
//! donor) and its add-on files. After planning, [`shared()`] puts the kept ones into the game's tables together and
//! raises the vehicle model pool. FORMATS.md -> "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::num::ParseIntError;
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;
use vicerpf_core::rpf::Entry;

use crate::cache::Cache;
use crate::error::{self, FileError};
use crate::files::{Host, Op};
use crate::ir::Format;
use crate::ir::Renaming;
use crate::ir::vise::{self, Located};
use crate::ir::{Asset, Base, Car, Kind, Named, Origin, RowSet, Rows, TableRows};
use crate::model::{CarCopy, Component, CopySource, Pack, StagedCopy, Support};
use crate::read::formats::{opensix_pack, s21};
use crate::read::rows;
use crate::vise::{Staged, changeset::CarFile};
use crate::write::apply::Serve;
use crate::write::bikepack;
use crate::write::carcopy::{self, Game};
use crate::write::catalogue;
use crate::write::czft;
use crate::write::lncar;
use crate::write::multivia;
use crate::write::oasis;
use crate::write::s21build::psin_diff::Against;
use crate::write::valet;
use crate::{
    game, hash, load::independent, load::s21cars, read::scan, read::unpack, write::gameconfig,
    write::shared,
};

mod sources;
use sources::{folder_files, mod_files, no_car_mod, read_files, write_files};

type R<T> = Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Car(carcopy::Error),
    Archives(game::Error),
    Unpack(unpack::Error),
    Pool(gameconfig::Error),
    S21(s21cars::Error),
    Oasis(oasis::Error),
    Bikepack(bikepack::Error),
    ForgeEdits(crate::write::forge::Error),
    Czft(czft::Error),
    Multivia(multivia::Error),
    OpenSix(opensix_pack::Error),
    Lncar(lncar::Error),
    Catalogue(catalogue::Error),
    Rows(rows::Error),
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
    /// A `liste.txt` diff reaches outside its source.
    Diff,
    /// `car copy` did not make a file the list names.
    NotMade(String),
    /// `car copy` made other bytes than the list's diff is for.
    OtherBytes(String),
    /// Neither form of the game's entry is the one the list's diff is for.
    NotGameBytes(String),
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
            Self::Archives(e) => write!(f, "{e}"),
            Self::Unpack(e) => write!(f, "{e}"),
            Self::Pool(e) => write!(f, "{e}"),
            Self::S21(e) => write!(f, "{e}"),
            Self::Oasis(e) => write!(f, "{e}"),
            Self::Bikepack(e) => write!(f, "{e}"),
            Self::ForgeEdits(e) => write!(f, "{e}"),
            Self::Czft(e) => write!(f, "{e}"),
            Self::Multivia(e) => write!(f, "{e}"),
            Self::OpenSix(e) => write!(f, "{e}"),
            Self::Lncar(e) => write!(f, "{e}"),
            Self::Catalogue(e) => write!(f, "{e}"),
            Self::Rows(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::Io(e) => write!(f, "{e}"),
            Self::NoDonor => f.write_str("no donor"),
            Self::ZipEntry { name, source } => write!(f, "{name}: {source}"),
            Self::Diff => f.write_str("a diff reaches outside its source"),
            Self::NotMade(path) => write!(f, "{path}: car copy did not make it"),
            Self::OtherBytes(path) => write!(f, "{path}: car copy made other bytes"),
            Self::NotGameBytes(path) => {
                write!(f, "{path}: not the game's bytes the diff is for")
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

impl From<game::Error> for Error {
    fn from(e: game::Error) -> Self {
        Self::Archives(e)
    }
}

impl From<unpack::Error> for Error {
    fn from(e: unpack::Error) -> Self {
        Self::Unpack(e)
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

impl From<lncar::Error> for Error {
    fn from(e: lncar::Error) -> Self {
        Self::Lncar(e)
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
const VERSION: &str = "carcopy 9";
/// Game files a copy is made from.
const GAME_FILES: [&str; 3] = ["packs.rpf", "levels.rpf", "data.rpf"];
/// Largest game file rebuilt whole when entries in it outgrow their room (`common.rpf`, with the
/// tints list that has no name to stage it by, is 6.6 MB).
const WHOLE_MAX: u64 = 64 << 20;
/// The game folder's mount under vise-vfs `overrides/` (`g:/common.rpf`).
const GAME_MOUNT: &str = "g";

/// The game file a package path stages whole, rebuilt (`overrides/g/common.rpf`: `common.rpf`).
#[must_use]
pub fn whole_file(rel: &str) -> Option<&str> {
    rel.strip_prefix(crate::write::package::OVERRIDES)?
        .strip_prefix('/')?
        .strip_prefix(GAME_MOUNT)?
        .strip_prefix('/')
}

fn stamp(fs: &dyn crate::files::Files, paths: &[PathBuf]) -> String {
    format!("{VERSION}\n{}", crate::files::file_stamps(fs, paths))
}

fn game_paths(game_dir: &Path) -> Vec<PathBuf> {
    GAME_FILES.iter().map(|f| game_dir.join(f)).collect()
}

/// The files of its pack that `c`'s copy is made from: its own, a Czft add-on's installer tables
/// and the models of a package update read over its car's.
fn own_inputs(host: &dyn Host, c: &Component) -> Vec<PathBuf> {
    let mut paths = if host.is_dir(&c.path) {
        crate::files::files_under(host, &c.path)
    } else {
        vec![c.path.clone()]
    };
    if c.format == Format::CzftAddon {
        paths.extend(crate::read::czft::tables(host, &c.path).paths());
    }
    if let Some(over) = &c.updated {
        paths.extend(crate::files::files_under(host, over));
    }
    paths
}

/// Makes each waiting car-copy component's vicerpf mod files and add-on files (`addon/`, staged
/// by the package) into `cache/carcopy/<key>`; each becomes ready, or refused with the reason.
/// Lines for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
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
            let key = hash::name_hash(&built_name(c));
            let out = cache.join("carcopy").join(format!("{key:016x}"));
            let mut paths = game_paths(game_dir);
            paths.extend(own_inputs(host, c));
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
                    None => game.insert(Game::open(host, game_dir)?),
                };
                if let Some(copy) = copy.as_mut() {
                    find_donor(host, g, c, copy)?;
                    c.copy = Some(copy.clone());
                }
                let mut files = match &copy {
                    Some(copy) => mod_files(g, c, copy, &mut left)?,
                    None => folder_files(host, &c.path)?,
                };
                let own = [PIECE, RECORDS].map(|k| files.remove(k));
                // the shared tables are patched once, for all cars, in `shared`
                let addons = addons_of(g, &files, copy.as_ref())?;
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

/// The donor of a copy that names none, from the car's own `vehicleinfostr`, made from its
/// donor's: PROJECT OASIS's (in its `resources/`), and a loose add-on set's.
fn find_donor(host: &dyn Host, g: &mut Game, c: &Component, copy: &mut CarCopy) -> R<()> {
    if copy.donor.is_some() {
        return Ok(());
    }
    let donor = match c.format {
        Format::OasisAddon => oasis::donor(g, &c.path.join(oasis::RESOURCES), &copy.name),
        Format::ViseStream => {
            let sheet = set_sheet(host, &c.path, &copy.name).ok_or(Error::NoDonor)?;
            oasis::nearest(g, &sheet)
        }
        _ => return Ok(()),
    };
    copy.donor = Some(donor.map_err(Error::Oasis)?);
    Ok(())
}

/// A loose add-on set's own `<car>_vehicleinfostr.zmt` in `dir`, whatever its case.
fn set_sheet(fs: &dyn crate::files::Files, dir: &Path, car: &str) -> Option<PathBuf> {
    let want = format!("{car}{}", scan::SET_SHEET);
    crate::files::files_under(fs, dir).into_iter().find(|f| {
        f.parent() == Some(dir)
            && f.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&want))
    })
}

/// What a component's copy is cached by: its path, and the vehicle pack in it when it is one of a
/// package's (a package may hold several).
fn built_name(c: &Component) -> String {
    let path = c.path.to_string_lossy();
    match c.copy.as_ref().map(|k| &k.source) {
        Some(CopySource::OpenSix(Some(item))) => format!("{path}#{item}"),
        _ => path.into_owned(),
    }
}

/// A copy's add-on files ([`carcopy::addons`]), with a `.like` beside each of its models naming the
/// donor's model it was copied from ([`carcopy::likes`]).
fn addons_of(g: &mut Game, files: &Files, copy: Option<&CarCopy>) -> R<Files> {
    let mut addons = carcopy::addons(g, files)?;
    if let Some(c) = copy
        && let Some(donor) = c.donor.as_deref()
    {
        let likes = carcopy::likes(
            Renaming {
                donor,
                name: &c.name,
            },
            &addons,
        );
        addons.extend(likes);
    }
    Ok(addons)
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

/// Each kept (load order) car copy's catalogue inputs into `stock`, from its built car (`built_car`).
///
/// The donor of rows it clones, whether it has its own handling row to link ([`catalogue::AddOn::handling`]), and
/// its own catalogue values ([`catalogue::AddOn::sets`]).
pub fn catalogue_inputs(
    fs: &dyn crate::files::Files,
    kept: &[&Component],
    stock: &mut catalogue::Stock,
) {
    for c in kept {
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

/// What every kept new car shares: the game's tables with all of them, and the room for them.
#[derive(Debug, Default)]
pub struct Shared {
    /// Files for the VISE package.
    pub staged: Vec<Staged>,
    /// The same tables as byte ranges of the game's files (only tables whose decoded size stays
    /// the same; `rechunk.rs`), for the package's `ranges/` (`Session::ranges_in_package`): no
    /// game file is staged whole with them.
    pub serve: Vec<Serve>,
    pub log: Vec<String>,
    /// The vehicle catalogue decoded, when s21 cars changed it: the package builds car copies'
    /// rows over it, so both go in one table ([`catalogue::Stock::over`]).
    pub catalogue: Option<Vec<u8>>,
    /// Game files rebuilt whole, their table changed: staged in place of their byte ranges only
    /// when the host turned the game's signature check off
    /// ([`crate::session::Session::unsigned`]).
    pub unsigned: Vec<Unsigned>,
    /// The add-ons whose catalogue rows these tables hold: the s21 cars'.
    pub rows: Vec<String>,
}

/// A game file rebuilt whole ([`crate::game::Archives::rebuild_file`]).
#[derive(Debug, Clone)]
pub struct Unsigned {
    /// The game file (`common.rpf`).
    pub file: String,
    /// Where it is, and its path in the package (`overrides/g/common.rpf`).
    pub staged: Staged,
}

/// The package folder the shared files go in.
const FOLDER: &str = "_shared";

/// The models the `kept` components add (sorted, once each), and the components that are new cars.
fn new_cars<'a>(kept: &[&'a Component]) -> (Vec<&'a str>, NewCars<'a>) {
    let mut added: Vec<&str> = kept.iter().flat_map(|c| c.add_names()).collect();
    added.sort_unstable();
    added.dedup();
    let chosen = StagedCopy::chosen(kept.iter().copied().filter(|c| c.support == Support::Ready));
    let cars = NewCars {
        staged: chosen.and_then(|s| kept.iter().copied().find(|c| c.staged.as_ref() == Some(s))),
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
        independent: kept
            .iter()
            .copied()
            .filter(|c| c.format == Format::OasisIndependent && c.support == Support::Ready)
            .collect(),
    };
    (added, cars)
}

/// Puts the kept car-copy components in the game's tables together.
///
/// Raises the vehicle model pool to the stock size plus every model the `kept` components (load
/// order) add. Written to `cache/carcopy/shared`.
#[must_use]
pub fn shared(host: &dyn Host, kept: &[&Component], game_dir: &Path, cache: Cache<'_>) -> Shared {
    let mut out = Shared::default();
    let (added, cars) = new_cars(kept);
    if added.is_empty() && cars.copies.is_empty() && cars.s21.is_empty() {
        return out;
    }
    let dir = cache.join("carcopy").join("shared");
    let inputs = shared_inputs(host, game_dir, &added, &cars);
    let rows: Vec<String> = cars
        .s21
        .iter()
        .flat_map(|c| c.add_names())
        .map(str::to_owned)
        .collect();
    if host
        .read_string(&dir.join(STAMP))
        .is_ok_and(|s| s == inputs)
        && let Ok(cached) = cached(host, &dir)
    {
        out = cached;
        out.log
            .push("new cars' shared tables made earlier".to_owned());
        out.rows = rows;
        return out;
    }
    let done = (|| -> R<()> {
        let mut game = Game::open(host, game_dir)?;
        let (files, changed) = tables(&mut game, &cars, added.len(), &mut out.log)?;
        out.catalogue = register(&changed);
        let rebuilt = ranges(&game, game_dir, changed, &mut out);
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
    } else {
        out.rows = rows;
    }
    out
}

/// The kept components with new cars: car copies (and packs of models with no car mod), s21
/// cars, the one whose pack's plugin's copy of its shared files is used
/// ([`StagedCopy::chosen`]), and OASIS's independent cars.
struct NewCars<'a> {
    copies: Vec<&'a Component>,
    s21: Vec<&'a Component>,
    staged: Option<&'a Component>,
    independent: Vec<&'a Component>,
}

/// What [`shared`] is made from, to tell whether its cache is current.
fn shared_inputs(
    fs: &dyn crate::files::Files,
    game_dir: &Path,
    added: &[&str],
    cars: &NewCars<'_>,
) -> String {
    let NewCars {
        copies,
        s21,
        staged,
        independent,
    } = cars;
    let mut inputs = format!(
        "{}added {}\n",
        stamp(fs, &game_paths(game_dir)),
        added.join(" ")
    );
    inputs.push_str(&crate::files::file_stamps(
        fs,
        s21cars::game_files().map(|f| game_dir.join(f)),
    ));
    for b in copies.iter().filter_map(|c| c.built.as_deref()) {
        inputs.push_str(&fs.read_string(&b.join(STAMP)).unwrap_or_default());
    }
    inputs.push_str(&s21cars::stamps(fs, s21));
    let handling = (staged.iter()).filter_map(|c| c.staged.as_ref().map(scan::staged::handling));
    inputs.push_str(&crate::files::file_stamps(fs, handling));
    // an independent car's tables and record, and the plugin that gives it its layout
    let own = (independent.iter()).flat_map(|c| {
        let mut paths = crate::files::files_under(fs, &c.path);
        paths.extend(scan::independent::boot_plugin(fs, c));
        paths
    });
    inputs.push_str(&crate::files::file_stamps(fs, own));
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
/// Where [`shared`] keeps the game files rebuilt whole ([`Shared::unsigned`]), by their path in
/// the package.
const UNSIGNED: &str = ".unsigned";

/// The game files rebuilt whole under `dir`, by their path in the package.
fn unsigned(fs: &dyn crate::files::Files, dir: &Path) -> Vec<Unsigned> {
    crate::files::files_under(fs, dir)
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
    for f in crate::files::files_under(fs, dir) {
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
        let offset = u64::from_str_radix(offset, crate::text::HEX).map_err(Error::RangeOffset)?;
        out.serve.push(Serve {
            file: file.to_owned(),
            offset,
            bytes: bytes.into(),
        });
    }
    // s21's table staged: its decoded copy too (a cache from before it was kept is made again);
    // handed to vise-vfs as a fragment, the copy the package builds its fragment over, if kept
    if out
        .staged
        .iter()
        .any(|s| s.rel == crate::write::package::CATALOGUE)
    {
        out.catalogue = Some(Vec::from(fs.read(&dir.join(CATALOGUE))?));
    } else {
        out.catalogue = fs.read(&dir.join(CATALOGUE)).ok().map(Vec::from);
    }
    out.unsigned = unsigned(fs, &dir.join(UNSIGNED));
    out.log = fs
        .read_string(&dir.join(LOG))?
        .lines()
        .map(str::to_owned)
        .collect();
    Ok(out)
}

/// `changed` as byte ranges into `out` (vise-vfs `ranges/`, over the stock bytes: no game file is
/// staged whole with them), or a log line why not. Returns the game files, up to [`WHOLE_MAX`],
/// with an entry that does not fit its room rebuilt whole with all of theirs, by their path in the
/// package ([`Shared::unsigned`]).
fn ranges(game: &Game, game_dir: &Path, changed: Vec<Changed>, out: &mut Shared) -> Files {
    // each top-level archive's changes, and whether one of them does not fit its room
    let mut by_archive = ByArchive::new();
    // files with a change in a nested archive, which a rebuild of the top one would lose
    let mut nested = Vec::new();
    for (a, e, bytes) in changed {
        let rewritten = game.archives().rewrite_entry(a, &e, &bytes);
        if let Some((file, _)) = game.archives().label(a).split_once('/') {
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
                    game.archives().label(a),
                    e.name,
                    patches.len()
                ));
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
    by_archive.retain(|a, (_, outgrown)| {
        let file = game.archives().label(*a);
        let keep = !*outgrown || !nested.iter().any(|n| n == file);
        if !keep {
            out.log.push(format!(
                "{file}: not rebuilt whole: a nested archive of it changes too"
            ));
        }
        keep
    });
    rebuilt(game, game_dir, by_archive, &mut out.log)
}

/// Each top-level archive's changed entries with their new bytes, and whether one of them does
/// not fit its room.
type ByArchive = BTreeMap<usize, (Vec<(Entry, Vec<u8>)>, bool)>;

/// The game files of the archives in `by_archive` with a change that does not fit its room, up to
/// [`WHOLE_MAX`], rebuilt whole with all their changes, by their path in the package.
fn rebuilt(game: &Game, game_dir: &Path, by_archive: ByArchive, log: &mut Vec<String>) -> Files {
    let mut out = Files::new();
    for (a, (all, outgrown)) in by_archive {
        let file = game.archives().label(a).to_owned();
        let small = game
            .files()
            .meta(&game_dir.join(&file))
            .is_ok_and(|m| m.len <= WHOLE_MAX);
        if !outgrown || !small {
            continue;
        }
        let n = all.len();
        match game.archives().rebuild_file(a, all) {
            Ok((file, bytes)) => {
                log.push(format!(
                    "{file}: rebuilt whole with {n} changed entries, loaded only with the game's signature check off"
                ));
                out.insert(
                    format!("{}/{GAME_MOUNT}/{file}", crate::write::package::OVERRIDES),
                    bytes,
                );
            }
            Err(e) => log.push(format!("{file}: not rebuilt whole: {e}")),
        }
    }
    out
}

/// A game entry changed: (archive, entry, new decoded bytes).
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
        let rows = fs.read(&piece).map_err(error::at(&piece))?;
        let fragment = s21::fragment(&rows).map_err(s21cars::Error::from)?;
        car.catalogue = Rows::from(Base::Given(RowSet::Register(fragment)));
    }
    if let Some(copy) = &c.copy {
        if !own_handling_info(fs, built, copy) {
            car.handling.base = Base::Stock;
        }
        let own = c.path.join(oasis::RESOURCES).join(handling_info(copy));
        if c.format == Format::OasisAddon && fs.is_file(&own) {
            let file = fs.read(&own).map_err(error::at(&own))?;
            rows::oasis_handling(&mut car, &file);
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
    if c.format == Format::Lncar {
        car.catalogue.fields = match c.copy.as_ref().map(|k| &k.source) {
            Some(CopySource::Lncar(manifest)) => lncar::catalogue_sets(manifest),
            _ => Vec::new(),
        };
    }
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
        .filter(|n| !n.name.starts_with(crate::names::STREAM))
        .cloned()
        .collect();
    let files = carcopy::read_assets(fs, &wanted)?;
    rows::vicerpf(&mut car, &files).map_err(Error::Rows)?;
    Ok(car)
}

/// The files under `root` (a vicerpf mod folder) as assets, by their path in it.
fn mod_assets(fs: &dyn crate::files::Files, root: &Path) -> R<Vec<Named>> {
    let mut out = Vec::new();
    for f in crate::files::files_under(fs, root) {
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

/// The tables vise-vfs merges at its start, as rows rather than whole; the register as one fragment.
fn to_vise(game: &mut Game, cars: &[Car], log: &mut Vec<String>) -> vise::Tables {
    let mut handed = vise::tables(cars, &mut |at: Located<'_>| entry_ext(game, at));
    log.append(&mut handed.left);
    if let Some(frags) = handed.register.take() {
        let one = if frags.is_empty() {
            Ok(None)
        } else {
            crate::write::s21build::register::combine(&frags).map(Some)
        };
        match one {
            Ok(fragment) => handed.hand_register(fragment.as_ref()),
            Err(e) => log.push(format!(
                "shared tables: register not merged by vise-vfs; {e}"
            )),
        }
    }
    if !handed.merged.is_empty() {
        log.push(format!(
            "shared tables: {} merged by vise-vfs from {}/{}",
            handed.merged.join(", "),
            vise::DIR,
            vise::MANIFEST
        ));
    }
    handed
}

/// The rows of the handling table in the copy of a pack's shared files its plugin puts in place
/// (the V Cars packs': the game's with every car of the packs appended), as the `S21PSIN1`
/// fragment that appends them, held by a car of no name of the component `c` with that copy.
/// `None` when the copy has none; logged and left out when it is not the game's with rows
/// appended.
fn staged_handling(game: &mut Game, c: &Component, log: &mut Vec<String>) -> Option<Car> {
    let path = scan::staged::handling(c.staged.as_ref()?);
    if !game.files().is_file(&path) {
        return None;
    }
    let rows = (|| -> R<TableRows> {
        let pack = game.files().read(&path).map_err(error::at(&path))?;
        let (_, stock) = game.stock_forms(newcar::HANDLING)?;
        let table = Against {
            stock: &stock,
            pack: &pack,
        };
        czft::handling_rows(table).map_err(Error::Czft)
    })();
    match rows {
        Ok(rows) => {
            log.push(format!(
                "{}: the handling rows of its pack's shared files merged with the other cars'",
                c.label
            ));
            let mut car = Car::new(&c.label, Kind::Unnamed, Origin::of(c));
            car.shared.push(rows);
            Some(car)
        }
        Err(e) => {
            log.push(format!("{}: left out; {e}", path.display()));
            None
        }
    }
}

/// OASIS's independent cars of `oasis` ([`independent::car`]), each one's own record with the
/// values set in it put in `files` ([`independent::record`]).
fn oasis_cars(game: &mut Game, oasis: &[&Component], files: &mut Files) -> Vec<Car> {
    let mut out = Vec::new();
    for c in oasis {
        let Some(car) = independent::car(game, c) else {
            continue;
        };
        if let Some((name, b)) = independent::record(game.files(), c, &car) {
            files.insert(
                format!("stream/{FOLDER}/{}/{name}", scan::independent::ADDON),
                b,
            );
        }
        out.push(car);
    }
    out
}

/// The shared files by their path in the package, and the game entries they change.
fn tables(
    game: &mut Game,
    new: &NewCars<'_>,
    added: usize,
    log: &mut Vec<String>,
) -> R<(Files, Vec<Changed>)> {
    let NewCars {
        copies,
        s21,
        staged,
        independent: oasis,
    } = new;
    let mut files = BTreeMap::new();
    let mut cars = s21cars::cars(game, s21, log)?;
    cars.extend(staged.and_then(|c| staged_handling(game, c, log)));
    cars.extend(oasis_cars(game, oasis, &mut files));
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
        let merged = shared::merge(&cars, log);
        let i = carcopy::install_merged(game, &cars, merged)?;
        log.extend(i.left_out);
        let mut handed = to_vise(game, &cars, log);
        for (name, b) in i.tables {
            if !handed.serves(&name) {
                files.insert(format!("stream/{FOLDER}/{name}"), b);
            }
        }
        files.append(&mut handed.files);
        files.append(&mut by_path(&handed, i.overrides, log));
        i.changed
    };
    let roofs = crate::read::cars::valet_roofs(game.files(), s21);
    if added > 0 || roofs {
        let (path, a, e, mut raised, from) = pool(game, added)?;
        if added > 0 {
            log.push(format!(
                "{}: {} pool {from} -> {}, for {added} added models",
                gameconfig::NAME,
                gameconfig::VEHICLE_POOL,
                from.saturating_add(u32::try_from(added).unwrap_or(u32::MAX)),
            ));
            log.push(gameconfig::raise_fragments(&mut raised));
        }
        if roofs {
            log.push(valet::raise_roofs(&mut raised));
        }
        let loose = game::loose(&e, &raised)?;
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

/// The tables staged by their path under the package's `overrides/`, but for those vise-vfs merges:
/// it serves its merged table at the same path (`handling`: `platform/data/vehiclehandling.zmt`,
/// from `mods/.vise_cache/table-paths/`, the first `overrides/` root; VISE 1.2.5, #686), so a
/// whole copy there is not shipped.
///
/// The language tables (`<language>_final.rpf/global`) stay whole, with one log line: VISE has no
/// merge of text labels (`VISE::_SET_TEXT_LABEL` changes only labels a table has), so of two
/// packages' copies of one, one is read.
fn by_path(handed: &vise::Tables, overrides: Files, log: &mut Vec<String>) -> Files {
    let mut out = Files::new();
    let mut languages = 0;
    for (rel, b) in overrides {
        let nested = rel.contains(".rpf/");
        languages += usize::from(nested);
        if !nested && handed.serves(&rel) {
            log.push(format!(
                "{rel}: not staged whole by its path; vise-vfs serves its merge there"
            ));
        } else {
            out.insert(format!("{}/{rel}", crate::write::package::OVERRIDES), b);
        }
    }
    if languages > 0 {
        log.push(format!(
            "text tables of {languages} languages: staged whole; VISE merges no text labels, so another package's copy of one replaces these names"
        ));
    }
    out
}

/// The type (extension) of the game's entry `at`, when its file has one entry by that key and it is
/// in the nested archive `at` names.
fn entry_ext(game: &mut Game, at: Located<'_>) -> Option<String> {
    let t = game.archives_mut();
    let (a, e) = t.find(at.file, at.key).ok()?;
    let label = t.label(a);
    let inside = if at.archive == 0 {
        !label.contains('/')
    } else {
        label.ends_with(&format!("/{:016x}", at.archive))
    };
    if !inside {
        return None;
    }
    let ty = e.ty?;
    t.ext(ty).map(str::to_owned)
}

/// The game's `data/gameconfig` with the vehicle model pool raised by `added`: (its path in
/// `data.rpf` with the extension, archive, entry, raised bytes, stock size).
fn pool(game: &mut Game, added: usize) -> R<(String, usize, Entry, Vec<u8>, u32)> {
    let t = game.archives_mut();
    let (a, e) = t.find(gameconfig::ARCHIVE, hash::name_hash(gameconfig::NAME))?;
    let ext = e.ty.and_then(|ty| t.ext(ty)).unwrap_or("zmt").to_owned();
    let mut bytes = t.read_entry(a, &e)?;
    let (_, stock) = gameconfig::vehicle_pool(&bytes)?;
    let size = stock.saturating_add(u32::try_from(added).unwrap_or(u32::MAX));
    gameconfig::raise_vehicle_pool(&mut bytes, size)?;
    Ok((format!("{}.{ext}", gameconfig::NAME), a, e, bytes, stock))
}

#[cfg(test)]
mod tests;
