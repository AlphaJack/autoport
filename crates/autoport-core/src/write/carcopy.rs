//! New cars copied from stock donors: vicerpf's `car copy` (`vicerpf_cars::newcar`) on the
//! game's own files, and the whole tables that put the copies in the game.
//!
//! [`copy`] gives what `vicerpf car copy <donor> <new>` writes: a vicerpf mod folder (the new car's
//! own data files, patches of `vehiclecontent` and `vehiclehandling`, its label, its models).
//! [`install`] applies the patches of one or more such cars to the game's stock tables and names
//! the files for the VISE package. Layout and delivery: FORMATS.md -> "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::fmt;

use vicerpf_cars::newcar::{self, Donor, Package};
use vicerpf_cars::write::{loose_resource, read_loose};
use vicerpf_cars::{patch, texttable};
use vicerpf_core::hash::joaat;
use vicerpf_core::rpf::Entry;

use crate::error::{self, FileError};
use crate::files::Files;
use crate::hash::name_hash;
use crate::ir::{Asset, Car, Named, Patch, RowSet, TableId, TableRows};
use crate::read::changeset::{CarFile, rename_paths};
use crate::read::game::{self, Archives, OpenError};
use crate::read::register::Renaming;
use crate::read::rows;
use crate::span::Span;

pub mod labels;

type R<T> = Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Open(OpenError),
    Archives(game::Error),
    /// vicerpf can't read, copy or patch a table.
    Vicerpf(anyhow::Error),
    Dir(FileError),
    /// The game has no nested archive of that name.
    NoNested(String),
    NoContent,
    /// `name` is not one of the game's `cars` cars.
    NotStock {
        name: String,
        cars: usize,
    },
    /// The donor has no `vehicleinfo` of its own.
    NoOwnFile(String),
    /// A model of the donor is not beside its class file.
    NoModel(String),
    NoHandling,
    NoTextTable,
    /// The new name is a stock car's.
    CarTaken(String),
    /// The new name is a model's in `file`.
    ModelTaken {
        name: String,
        file: String,
    },
    /// The new name is taken in a metadata table.
    Taken {
        archive: String,
        table: u64,
        why: String,
    },
    /// The new name's text label is taken.
    LabelTaken(String),
    /// A mod path names no archive.
    NoArchive(String),
    /// An archive has no entries of its own.
    NoEntries(String),
    /// A mod path or file name has no extension.
    NoExtension(String),
    /// The game has no entry by that path or name.
    NoEntry(String),
    /// A patch file is not UTF-8.
    NotUtf8(String),
    /// An s21 car's change of a shared table does not apply.
    S21 {
        path: String,
        error: crate::write::s21build::Error,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e) => write!(f, "{e}"),
            Self::Archives(e) => write!(f, "{e}"),
            Self::Vicerpf(e) => write!(f, "{e:#}"),
            Self::Dir(e) => write!(f, "{e}"),
            Self::NoNested(nested) => write!(f, "the game has no {nested}.rpf"),
            Self::NoContent => f.write_str("the vehicle metadata has no vehiclecontent.zmt"),
            Self::NotStock { name, cars } => {
                write!(f, "{name} is not one of the game's {cars} cars")
            }
            Self::NoOwnFile(name) => write!(f, "{name} has no file of its own to copy"),
            Self::NoModel(model) => write!(f, "no {model}.zft beside its class file"),
            Self::NoHandling => f.write_str("data.rpf has no vehiclehandling.zmt"),
            Self::NoTextTable => f.write_str("the English text archive has no global table"),
            Self::CarTaken(name) => write!(f, "the game has a car named {name}"),
            Self::ModelTaken { name, file } => {
                write!(f, "the game has a model named {name} ({file})")
            }
            Self::Taken {
                archive,
                table,
                why,
            } => write!(f, "{archive}/{table:016x}: {why}"),
            Self::LabelTaken(label) => {
                write!(f, "the game's text table already has the label {label}")
            }
            Self::NoArchive(path) => write!(f, "{path}: no archive"),
            Self::NoEntries(file) => write!(f, "{file} has no entries"),
            Self::NoExtension(path) => write!(f, "{path}: no extension"),
            Self::NoEntry(path) => write!(f, "the game has no {path}"),
            Self::NotUtf8(path) => write!(f, "{path}: not UTF-8"),
            Self::S21 { path, error } => write!(f, "{path}: {error}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<OpenError> for Error {
    fn from(e: OpenError) -> Self {
        Self::Open(e)
    }
}

impl From<game::Error> for Error {
    fn from(e: game::Error) -> Self {
        Self::Archives(e)
    }
}

impl From<anyhow::Error> for Error {
    fn from(e: anyhow::Error) -> Self {
        Self::Vicerpf(e)
    }
}

impl From<rows::Error> for Error {
    fn from(e: rows::Error) -> Self {
        match e {
            rows::Error::NotText(path) => Self::NotUtf8(path),
            labels @ rows::Error::Labels { .. } => Self::Vicerpf(anyhow::anyhow!("{labels}")),
        }
    }
}

/// The nested archive with every car's records, as `packs.rpf` names it.
const METADATA: &str = "packs/base/data/vehicles/vehicle_metadata";
/// The handling table, in `data.rpf`.
const HANDLING: &str = "data/vehiclehandling";
/// The English text archive, in `data.rpf`.
const TEXTS: &str = "data/lang/american_final";
/// The text table the new labels go into.
const TEXT_TABLE: &str = "global";
const TABLE_TYPE: u8 = game::TABLE;
/// Hex digits of an entry's name key.
const KEY_DIGITS: usize = 16;
/// What ends an archive's name in a path into it.
const INNER: &str = ".rpf/";

/// The entries of the game's archives, read once.
#[derive(Debug, Default)]
struct Index {
    /// game file -> (archive, entry), nested archives' entries included
    files: BTreeMap<String, Vec<(usize, Entry)>>,
}

impl Index {
    fn of<'a>(&'a mut self, t: &mut Archives, file: &str) -> R<&'a [(usize, Entry)]> {
        if !self.files.contains_key(file) {
            let all = t.entries(file)?;
            self.files.insert(file.to_owned(), all);
        }
        Ok(self.files.get(file).map_or(&[], Vec::as_slice))
    }
}

/// The archive of `file` whose label ends with the name key of `nested`.
fn archive_of(t: &Archives, entries: &[(usize, Entry)], nested: &str) -> R<usize> {
    let want = format!("/{:016x}", name_hash(nested));
    entries
        .iter()
        .map(|(a, _)| *a)
        .find(|a| t.label(*a).ends_with(&want))
        .ok_or_else(|| Error::NoNested(nested.to_owned()))
}

/// An entry's name: its stem and its extension.
#[derive(Clone, Copy)]
struct FileName<'a> {
    stem: &'a str,
    ext: &'a str,
}

/// The one entry of `archive` named `file`.
fn find<'a>(
    t: &Archives,
    entries: &'a [(usize, Entry)],
    archive: usize,
    file: FileName<'_>,
) -> Option<&'a Entry> {
    let FileName { stem: name, ext } = file;
    // a vicerpf mod names an entry whose name is not known by its key, 16 hex digits
    let key = Some(name)
        .filter(|n| n.len() == KEY_DIGITS)
        .and_then(|n| u64::from_str_radix(n, crate::read::formats::text::HEX).ok())
        .unwrap_or_else(|| name_hash(name));
    entries
        .iter()
        .find(|(a, e)| *a == archive && e.name == key && e.ty.and_then(|ty| t.ext(ty)) == Some(ext))
        .map(|(_, e)| e)
}

/// An entry as `vicerpf cat --loose` gives it: a resource under its `RSC8` header, else as is.
fn load(t: &Archives, archive: usize, e: &Entry) -> R<Vec<u8>> {
    let data = t.read_entry(archive, e)?;
    Ok(game::loose(e, &data)?)
}

/// A table of the game the copies change, read once and changed in turn.
#[derive(Debug, Clone)]
struct Stock {
    archive: usize,
    entry: Entry,
    bytes: Vec<u8>,
    /// the virtual block's size (0: not a resource)
    virt: u64,
    rsc: Option<[u32; 2]>,
    /// Where an untyped audio metadata entry is opened by path ([`Archives::rel_path`]): staged there
    /// under vise-vfs `overrides/`.
    rel: Option<String>,
}

impl Stock {
    fn read(t: &Archives, archive: usize, e: &Entry) -> R<Self> {
        let bytes = t.read_entry(archive, e)?;
        let rel =
            e.ty.is_none()
                .then(|| t.rel_path(archive, e, &bytes))
                .flatten();
        Ok(Self {
            archive,
            entry: e.clone(),
            bytes,
            virt: e.virt,
            rsc: e.rsc,
            rel,
        })
    }

    /// The bytes as a loose file for vise-vfs.
    fn loose(&self) -> R<Vec<u8>> {
        match self.rsc {
            None => Ok(self.bytes.clone()),
            Some([sys, gfx]) => {
                let words = [sys.to_le_bytes(), gfx.to_le_bytes()].concat();
                let virt = (self.virt > 0).then_some(self.virt);
                loose_resource(&words, &self.bytes, virt).map_err(Error::Vicerpf)
            }
        }
    }

    /// Applies the vicerpf patch `p` (`*.patch.json`) to the entry `name`.
    fn patch(&mut self, p: PatchText<'_>, name: &str) -> R<()> {
        let (bytes, virt) = patch::apply_text(
            p.text,
            p.at,
            &self.bytes,
            self.bytes.clone(),
            self.virt,
            name,
        )?;
        (self.bytes, self.virt) = (bytes, virt);
        Ok(())
    }
}

/// A stock car's `vehicleinfo`, and its other metadata files by name.
type OwnFiles = (Vec<u8>, Vec<(String, Vec<u8>)>);

/// The game's files a car is copied from, and the checks of a new name.
#[derive(Debug)]
pub struct Game {
    archives: Archives,
    index: Index,
    dir: std::path::PathBuf,
}

impl Game {
    /// The game in `dir`.
    ///
    /// # Errors
    /// No executable there, or vicerpf cannot read its keys.
    pub fn open(fs: &dyn Files, dir: &std::path::Path) -> R<Self> {
        Ok(Self {
            archives: Archives::open(fs, dir)?,
            index: Index::default(),
            dir: dir.to_path_buf(),
        })
    }

    /// The test game of [`crate::fixture`].
    #[cfg(test)]
    pub(crate) fn fixture(fs: &dyn Files, dir: &std::path::Path) -> Self {
        Self {
            archives: Archives::with_exe(fs, dir, crate::fixture::exe()),
            index: Index::default(),
            dir: dir.to_path_buf(),
        }
    }

    #[must_use]
    pub const fn archives(&self) -> &Archives {
        &self.archives
    }

    /// The files the game is read from; a car's files are read through them too.
    #[must_use]
    pub fn files(&self) -> &dyn Files {
        self.archives.files()
    }

    pub const fn archives_mut(&mut self) -> &mut Archives {
        &mut self.archives
    }

    fn metadata_archive(&mut self) -> R<(usize, Vec<(usize, Entry)>)> {
        let all = self.index.of(&mut self.archives, "packs.rpf")?.to_vec();
        Ok((archive_of(&self.archives, &all, METADATA)?, all))
    }

    fn content(&mut self) -> R<(usize, Entry)> {
        let (a, all) = self.metadata_archive()?;
        let e = find(
            &self.archives,
            &all,
            a,
            FileName {
                stem: "vehiclecontent",
                ext: "zmt",
            },
        )
        .ok_or(Error::NoContent)?;
        Ok((a, e.clone()))
    }

    /// The names of the game's own cars (`vehiclecontent`).
    ///
    /// # Errors
    /// The table is not there or does not read.
    pub fn cars(&mut self) -> R<Vec<String>> {
        let (a, e) = self.content()?;
        let content = load(&self.archives, a, &e)?;
        newcar::stock_cars(&content).map_err(Error::Vicerpf)
    }

    /// The stock car `name`'s `vehicleinfostr`, as a loose file, if it has one.
    ///
    /// # Errors
    /// The game's metadata archive or the entry does not read.
    pub fn info_strings(&mut self, name: &str) -> R<Option<Vec<u8>>> {
        let (meta, all) = self.metadata_archive()?;
        let t = &self.archives;
        find(
            t,
            &all,
            meta,
            FileName {
                stem: &format!("{name}/vehicleinfostr"),
                ext: "zmt",
            },
        )
        .map(|e| load(t, meta, e))
        .transpose()
    }

    /// The stock car `name`'s own metadata files: its `vehicleinfo` and those of
    /// [`newcar::OTHER_FILES`] it has.
    fn own_files(&mut self, name: &str) -> R<OwnFiles> {
        let (meta, all) = self.metadata_archive()?;
        let t = &self.archives;
        let file = |f: &str| {
            find(
                t,
                &all,
                meta,
                FileName {
                    stem: &format!("{name}/{f}"),
                    ext: "zmt",
                },
            )
        };
        let info = file("vehicleinfo").ok_or_else(|| Error::NoOwnFile(name.to_owned()))?;
        let info = load(t, meta, info)?;
        let mut other = Vec::new();
        for f in newcar::OTHER_FILES {
            if let Some(e) = file(f) {
                other.push((f.to_owned(), load(t, meta, e)?));
            }
        }
        Ok((info, other))
    }

    /// Everything the stock car `name` is made of (vicerpf's `Game::donor`).
    ///
    /// # Errors
    /// Not a stock car, or one of its files is missing or does not read.
    pub fn donor(&mut self, name: &str) -> R<Donor> {
        let name = name.to_ascii_lowercase();
        let cars = self.cars()?;
        if !cars.contains(&name) {
            return Err(Error::NotStock {
                name,
                cars: cars.len(),
            });
        }
        let (info, other) = self.own_files(&name)?;
        let (ca, ce) = self.content()?;
        let content = load(&self.archives, ca, &ce)?;
        let lists = newcar::named_in(&content, &name)?;
        // the class archive: a vehicle archive of levels.rpf with the car's model; its class file
        // is one of its tables (vicerpf takes the one named as the archive, whose name the game
        // does not store)
        let levels = self.index.of(&mut self.archives, "levels.rpf")?.to_vec();
        let t = &self.archives;
        let homes: Vec<usize> = levels
            .iter()
            .filter(|(a, e)| {
                e.name == name_hash(&name)
                    && e.ty.and_then(|ty| t.ext(ty)) == Some("zft")
                    && t.label(*a).starts_with("levels.rpf/")
            })
            .map(|(a, _)| *a)
            .collect();
        let tables = homes.iter().flat_map(|h| {
            levels
                .iter()
                .filter(move |(a, e)| a == h && e.ty == Some(TABLE_TYPE) && e.rsc.is_none())
                .map(|(a, e)| {
                    let d = t.read_entry(*a, e).map_err(anyhow::Error::msg);
                    (*a, format!("{}/{:016x}.zmt", t.label(*a), e.name), d)
                })
        });
        let (home, class) = newcar::first_class(&name, tables)?;
        let mut models = Vec::new();
        for part in ["", "_mid", "_hi"] {
            let e = find(
                t,
                &levels,
                home,
                FileName {
                    stem: &format!("{name}{part}"),
                    ext: "zft",
                },
            )
            .ok_or_else(|| Error::NoModel(format!("{name}{part}")))?;
            models.push((format!("{part}.zft"), load(t, home, e)?));
        }
        let handling = self.handling()?;
        let handling = handling.loose()?;
        Ok(Donor {
            name,
            info,
            class,
            other,
            lists,
            handling,
            models,
        })
    }

    fn handling(&mut self) -> R<Stock> {
        let all = self.index.of(&mut self.archives, "data.rpf")?.to_vec();
        let t = &self.archives;
        let (a, e) = all
            .iter()
            .find(|(a, e)| {
                e.name == name_hash(HANDLING)
                    && e.ty == Some(TABLE_TYPE)
                    && !t.label(*a).contains('/')
            })
            .or_else(|| {
                all.iter()
                    .find(|(_, e)| e.name == name_hash(HANDLING) && e.ty == Some(TABLE_TYPE))
            })
            .ok_or(Error::NoHandling)?;
        Stock::read(t, *a, e)
    }

    fn text_table(&mut self) -> R<(Stock, String)> {
        let all = self.index.of(&mut self.archives, "data.rpf")?.to_vec();
        let a = archive_of(&self.archives, &all, TEXTS)?;
        let t = &self.archives;
        let (_, e) = all
            .iter()
            .find(|(x, e)| *x == a && e.name == name_hash(TEXT_TABLE))
            .ok_or(Error::NoTextTable)?;
        let ext = e.ty.and_then(|ty| t.ext(ty)).unwrap_or("bin");
        Ok((Stock::read(t, a, e)?, format!("{TEXT_TABLE}.{ext}")))
    }

    /// Refuses a new name the game already uses for a car, a model, an item of the vehicle
    /// metadata or a text label (vicerpf's `Game::check_new`).
    ///
    /// # Errors
    /// Why the name can't be used, or a table that does not read.
    pub fn check_new(&mut self, new: &str) -> R<()> {
        newcar::check_name(new)?;
        if self.cars()?.iter().any(|c| c == new) {
            return Err(Error::CarTaken(new.to_owned()));
        }
        for file in ["levels.rpf", "packs.rpf"] {
            let all = self.index.of(&mut self.archives, file)?;
            let models: Vec<u64> = ["", "_mid", "_hi"]
                .iter()
                .map(|p| name_hash(&format!("{new}{p}")))
                .collect();
            if all
                .iter()
                .any(|(_, e)| models.contains(&e.name) && e.ty != Some(TABLE_TYPE))
            {
                return Err(Error::ModelTaken {
                    name: new.to_owned(),
                    file: file.to_owned(),
                });
            }
        }
        let (meta, all) = self.metadata_archive()?;
        for (a, e) in all
            .iter()
            .filter(|(a, e)| *a == meta && e.ty == Some(TABLE_TYPE))
        {
            let d = load(&self.archives, *a, e)?;
            if let Some(why) = newcar::taken_in(&d, new)? {
                return Err(Error::Taken {
                    archive: self.archives.label(*a).to_owned(),
                    table: e.name,
                    why,
                });
            }
        }
        let (texts, _) = self.text_table()?;
        let label = joaat(&newcar::label(new));
        if texttable::entries(&texts.bytes)?.is_some_and(|all| all.iter().any(|(k, _)| *k == label))
        {
            return Err(Error::LabelTaken(newcar::label(new)));
        }
        Ok(())
    }
}

/// A vicerpf patch's text, and the path it came at, for messages.
#[derive(Clone, Copy)]
struct PatchText<'a> {
    text: &'a str,
    at: &'a str,
}

/// `vicerpf car copy <donor> <new> --shown <shown>` for `car`: the mod folder's files, by their paths in it.
///
/// # Errors
/// The name is taken, or the donor can't be copied (the message says why).
pub fn copy(game: &mut Game, car: Renaming<'_>, shown: Option<&str>) -> R<Package> {
    let Renaming { donor, name: new } = car;
    newcar::check_name(new)?;
    let from = game.donor(donor)?;
    game.check_new(new)?;
    let own = newcar::Own {
        wraps: true,
        ..newcar::Own::default()
    };
    newcar::package(&from, new, shown.unwrap_or(new), Some(&own)).map_err(Error::Vicerpf)
}

/// The cars' rows merged (`shared::merge`): the edits, and the vicerpf patches applied after them.
#[derive(Debug, Default)]
pub struct Merged {
    pub edits: Vec<Edit>,
    pub patches: Vec<Patch>,
    /// Stock entries replaced whole, in the cars' order: (their path in a vicerpf mod, decoded
    /// bytes, virtual size or 0 for the stock's). The first car's is kept.
    pub whole: Vec<(String, bytes::Bytes, u64)>,
    /// Each car's labels in turn.
    pub labels: Vec<Vec<TableLabels>>,
}

/// One text table's labels of a car: (language, text table, labels by key).
pub type TableLabels = (String, String, Vec<(u32, String)>);

impl Merged {
    /// Adds a car's `rows` after those of the cars added before: its vicerpf patches, the
    /// entries it replaces whole by their path, and its labels.
    pub fn add(&mut self, rows: &[TableRows]) {
        let mut labels = Vec::new();
        for t in rows {
            match (&t.table, &t.rows) {
                (TableId::Text { language, table }, RowSet::Labels(l)) => {
                    labels.push((language.clone(), table.clone(), l.clone()));
                }
                (table, RowSet::Whole { bytes, virt }) => {
                    if let Some(path) = table.path() {
                        self.whole.push((path.to_owned(), bytes.clone(), *virt));
                    }
                }
                _ => self.patches.extend(t.patch()),
            }
        }
        self.labels.push(labels);
    }
}

/// The files that put new cars in the game through VISE.
#[derive(Debug, Default, Clone)]
pub struct Install {
    /// New streamed files (vise-vfs `stream/addon/`) of each input in turn, by file name: each
    /// car's data files and models.
    pub addons: Vec<BTreeMap<String, Vec<u8>>>,
    /// Stock entries replaced whole (vise-vfs `stream/`, by name), by file name: the shared tables
    /// the cars' patches change, and the stock files a mod replaces.
    pub tables: BTreeMap<String, Vec<u8>>,
    /// The tables of `data.rpf` again, by their path under its mount (vise-vfs `overrides/`): the
    /// game may open them by path (`$(target)/data/vehiclehandling` in its changeset).
    pub overrides: BTreeMap<String, Vec<u8>>,
    /// Files left out of the package or of byte ranges, with why.
    pub left_out: Vec<String>,
    /// The game's entries changed, with their new decoded bytes: (archive, entry, bytes), for
    /// [`Archives::rewrite_entry`]. A resource whose virtual block changes size is not among them.
    pub changed: Vec<(usize, Entry, Vec<u8>)>,
}

/// The path of a new car's data file `file` (`vehicleinfo`, ...) in its `car copy` mod folder.
#[must_use]
pub fn record_path(of: CarFile<'_>) -> String {
    let CarFile { car, file } = of;
    format!("{}/{car}/{file}.zmt", newcar::METADATA)
}

/// A path whose extension may be taken off.
trait StripExt {
    /// The path with its extension `ext` (any case) taken off.
    fn strip_ext(&self, ext: &str) -> Option<&str>;
}

impl StripExt for str {
    fn strip_ext(&self, ext: &str) -> Option<&str> {
        let path = self;
        let n = path.len().checked_sub(ext.len())?;
        path.get(n..)?.eq_ignore_ascii_case(ext).then(|| &path[..n])
    }
}

/// A model of the game: `<stock car>[_hi|_mid].<ext>`.
fn stock_model(file: &str) -> bool {
    let stem = file.split('.').next().unwrap_or(file);
    let car = stem
        .strip_suffix("_hi")
        .or_else(|| stem.strip_suffix("_mid"))
        .unwrap_or(stem);
    crate::read::stock::is_stock(car)
}

impl Game {
    /// The stock entry a vicerpf mod path names (`data.rpf/data/vehiclehandling.zmt`,
    /// `packs.rpf/.../vehicle_metadata.rpf/vehiclecontent.zmt`).
    fn stock(&mut self, path: &str) -> R<Stock> {
        if let Some(name) = path.strip_prefix(rows::STREAM) {
            return self.streamed(name);
        }
        let (top, rest) = path
            .split_once('/')
            .ok_or_else(|| Error::NoArchive(path.to_owned()))?;
        let all = self.index.of(&mut self.archives, top)?.to_vec();
        let t = &self.archives;
        let (archive, entry) = if let Some(at) = rest.rfind(INNER) {
            (archive_of(t, &all, &rest[..at])?, &rest[at + INNER.len()..])
        } else {
            let a = all
                .iter()
                .map(|(a, _)| *a)
                .find(|a| !t.label(*a).contains('/'))
                .ok_or_else(|| Error::NoEntries(top.to_owned()))?;
            (a, rest)
        };
        let (stem, ext) = entry
            .rsplit_once('.')
            .ok_or_else(|| Error::NoExtension(path.to_owned()))?;
        let e = find(t, &all, archive, FileName { stem, ext })
            .ok_or_else(|| Error::NoEntry(path.to_owned()))?;
        Stock::read(t, archive, e)
    }
}

impl Game {
    /// A stock entry by its file name (`stream/<name>.<ext>` in a vicerpf mod), in any archive of
    /// the game folder.
    fn streamed(&mut self, name: &str) -> R<Stock> {
        let (stem, ext) = name
            .rsplit_once('.')
            .ok_or_else(|| Error::NoExtension(name.to_owned()))?;
        let key = name_hash(stem);
        let mut files: Vec<String> = self
            .files()
            .list(&self.dir)
            .map_err(error::at(&self.dir))
            .map_err(Error::Dir)?
            .iter()
            .filter_map(|p| p.file_name()?.to_str().map(str::to_owned))
            .filter(|f| {
                std::path::Path::new(f)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("rpf"))
            })
            .collect();
        files.sort();
        // by extension; else the one entry of that name whose type the executable names no
        // extension for (`veh_core.zpt`)
        let mut untyped = Vec::new();
        for f in files {
            let Ok(all) = self.index.of(&mut self.archives, &f) else {
                continue;
            };
            let t = &self.archives;
            for (a, e) in all.iter().filter(|(_, e)| e.name == key) {
                match e.ty.and_then(|ty| t.ext(ty)) {
                    Some(x) if x == ext => return Stock::read(t, *a, e),
                    None => untyped.push((*a, e.clone())),
                    Some(_) => {}
                }
            }
        }
        match untyped.as_slice() {
            [(a, e)] => Stock::read(&self.archives, *a, e),
            _ => Err(Error::NoEntry(name.to_owned())),
        }
    }

    /// A stock entry a vicerpf mod path names, decoded and as a loose file (`liste.txt` diffs are
    /// made against one of the two).
    ///
    /// # Errors
    /// The game has no such entry.
    pub fn stock_forms(&mut self, path: &str) -> R<(Vec<u8>, Vec<u8>)> {
        let s = self.stock(path)?;
        let loose = s.loose()?;
        Ok((s.bytes, loose))
    }
}

/// A stock entry to change by other means than a vicerpf patch: s21 cars' shared tables
/// (`s21cars.rs`).
pub struct Edit {
    pub at: Target,
    /// The virtual block's size after the change.
    pub virt: Virt,
    /// The new decoded bytes from the old.
    pub apply: Apply,
}

/// How an [`Edit`] makes the new decoded bytes from the old.
pub type Apply = Box<dyn FnOnce(&[u8]) -> Result<Vec<u8>, crate::write::s21build::Error>>;

impl fmt::Debug for Edit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Edit")
            .field("at", &self.at)
            .field("virt", &self.virt)
            .finish_non_exhaustive()
    }
}

/// The entry an [`Edit`] changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Game file, nested archive's key (0: the file's own entries), entry key; of several entries
    /// by that key, the table (type 11) is taken.
    pub file: String,
    pub archive: u64,
    pub key: u64,
    /// Its path as a vicerpf mod names it (`data.rpf/data/vehiclehandling.zmt`), when its name is
    /// known; else `0x<key>` names it.
    pub path: Option<String>,
}

/// An [`Edit`]'s virtual block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Virt {
    Same,
    /// The whole entry (s21build's resources with `virt` = their length).
    All,
    Given(u64),
}

/// Puts `cars` (each a [`copy`], or a vicerpf mod's own files in the same layout) in the game:
/// their patches applied to the game's tables, in order, then `edits`, and every file named for
/// vise-vfs.
///
/// # Errors
/// A table is missing, or a patch or an edit does not apply.
pub fn install(
    game: &mut Game,
    cars: &[&BTreeMap<String, Vec<u8>>],
    edits: Vec<Edit>,
) -> R<Install> {
    let mut merged = Merged {
        edits,
        ..Merged::default()
    };
    for files in cars {
        merged.add(&rows::vicerpf_rows(files)?);
    }
    installed(game, cars, Tables::Changed, merged)
}

/// As [`install`], for `cars` with their rows merged already (`shared::merge`).
///
/// Their assets, as
/// a vicerpf mod's files by their path in it, give the rest (new cars' data files, streamed
/// files, stock or new by the game's names).
///
/// # Errors
/// As [`install`], or an asset does not read.
pub fn install_merged(game: &mut Game, cars: &[Car], merged: Merged) -> R<Install> {
    let files = cars
        .iter()
        .map(|c| read_assets(game.files(), &c.assets))
        .collect::<R<Vec<_>>>()?;
    installed(
        game,
        &files.iter().collect::<Vec<_>>(),
        Tables::Changed,
        merged,
    )
}

/// The bytes of `assets` that are files (`ir::Asset::File`), by name; the rest are no vicerpf
/// mod's files.
///
/// # Errors
/// A file does not read.
pub fn read_assets(fs: &dyn Files, assets: &[Named]) -> R<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for n in assets {
        if let Asset::File { path, offset, len } = &n.asset {
            let b = read_part(
                fs,
                path,
                Span {
                    at: *offset,
                    len: *len,
                },
            )
            .map_err(|e| Error::Dir(error::at(path)(e)))?;
            out.insert(n.name.clone(), b);
        }
    }
    Ok(out)
}

/// `len` bytes of the file at `path` from `offset`.
fn read_part(fs: &dyn Files, path: &std::path::Path, span: Span<u64>) -> std::io::Result<Vec<u8>> {
    let Span { at: offset, len } = span;
    let len = usize::try_from(len)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    fs.read_at(path, offset, len).map(Vec::from)
}

/// The add-on files of one car, as [`install`] gives them, without changing the game's tables
/// (their patches are the slow part, and the add-ons don't depend on them).
///
/// # Errors
/// As [`install`], but a patch is not checked.
pub fn addons(game: &mut Game, files: &BTreeMap<String, Vec<u8>>) -> R<BTreeMap<String, Vec<u8>>> {
    let mut i = installed(game, &[files], Tables::Untouched, Merged::default())?;
    Ok(i.addons.pop().unwrap_or_default())
}

/// Whether [`installed`] changes the game's tables.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tables {
    Changed,
    Untouched,
}

/// Where a streamed file `name` goes: a stock asset by name (models, `veh_core.zpt`) is replaced,
/// others, and those of the cars the mod adds (`added`), are new.
fn place_of(game: &mut Game, name: &str, added: &[String]) -> Place {
    let stem = name.split('.').next().unwrap_or(name);
    let car = stem
        .strip_suffix("_hi")
        .or_else(|| stem.strip_suffix("_mid"))
        .unwrap_or(stem);
    let new = added.iter().any(|c| c == car);
    let found = if new || stock_model(name) {
        None
    } else {
        game.streamed(name).ok()
    };
    match found {
        Some(s) if s.rsc.is_some() => Place::StockResource,
        Some(_) => Place::Stock,
        None if stock_model(name) => Place::Stock,
        None => Place::AddOn,
    }
}

fn installed(
    game: &mut Game,
    cars: &[&BTreeMap<String, Vec<u8>>],
    tables: Tables,
    merged: Merged,
) -> R<Install> {
    let mut out = Install::default();
    // stock entries changed, by their path in the mod
    let mut stock: BTreeMap<String, Stock> = BTreeMap::new();
    let meta = format!("{}/", newcar::METADATA);
    for files in cars {
        let mut addons = BTreeMap::new();
        let added = files
            .get(&newcar::content_file())
            .map_or_else(Vec::new, |b| newcar::cars_added(b));
        for (path, bytes) in *files {
            if path.strip_ext(patch::SUFFIX).is_some() {
                // read into the cars' rows: `merged.patches`
            } else if path.starts_with(rows::LANG) {
                // read into the cars' rows: `merged.labels`
                if rows::text_table(path).is_none() {
                    out.left_out
                        .push(format!("{path}: {}", labels::ONLY_GLOBAL));
                }
            } else if let Some(rest) = path.strip_prefix(&meta)
                && let Some((car, file)) = rest.split_once('/')
            {
                // `.like` says which stock entry it is like; vise-vfs gets the type from the name
                if let Some(stem) = file.strip_ext(".zmt") {
                    let mut b = bytes.clone();
                    rename_paths(&mut b, car);
                    addons.insert(
                        format!("{}.zmt", CarFile { car, file: stem }.loose_name()),
                        b,
                    );
                }
            } else if let Some(name) = path.strip_prefix(rows::STREAM) {
                let name = name.rsplit('/').next().unwrap_or(name).to_owned();
                let place = place_of(game, &name, &added);
                if let Some(why) = refused(&name, bytes, place) {
                    out.left_out.push(format!("{path}: {why}"));
                    continue;
                }
                if place == Place::AddOn {
                    addons.insert(name, bytes.clone());
                } else {
                    out.tables.insert(name, bytes.clone());
                }
            } else if let Some(new) = path.strip_suffix(rows::LIKE)
                && let Some((name, b)) = like_entry(game, new, files, bytes, &mut out.left_out)
            {
                addons.insert(name, b);
            }
            // any other file: read into the cars' rows, `merged.whole`
        }
        out.addons.push(addons);
    }
    if tables == Tables::Changed {
        for (path, bytes, virt) in merged.whole {
            replace_whole(game, &mut stock, &path, &bytes, virt, &mut out.left_out);
        }
        let mut labels = labels::Labels::default();
        for (car, given) in merged.labels.into_iter().enumerate() {
            for (language, table, l) in given {
                labels.add(
                    car,
                    labels::Text {
                        language: &language,
                        table: &table,
                    },
                    l,
                    &mut out.left_out,
                );
            }
        }
        labels.apply(game, &mut stock, &mut out)?;
        for e in merged.edits {
            game.edit(&mut stock, e)?;
        }
        // after the edits, whose merges expect the stock layout
        game.patch(&mut stock, merged.patches)?;
        finish(&stock, &mut out)?;
    }
    Ok(out)
}

/// A stock entry replaced whole by a mod's file `path` (`bytes` decoded, `virt` its virtual size
/// or 0 for the stock's): the higher priority mod's (the first) is kept; a path the game doesn't
/// have is logged.
fn replace_whole(
    game: &mut Game,
    stock: &mut BTreeMap<String, Stock>,
    path: &str,
    bytes: &[u8],
    virt: u64,
    left_out: &mut Vec<String>,
) {
    if stock.contains_key(path) {
        left_out.push(format!(
            "{path}: replaced whole by a higher priority mod too, whose entry is kept"
        ));
        return;
    }
    // an entry the game doesn't have by that path is left out, not the other mods' entries
    let mut s = match game.stock(path) {
        Ok(s) => s,
        Err(e) => {
            left_out.push(format!("{path}: no entry of the game by that path: {e}"));
            return;
        }
    };
    s.bytes = bytes.to_vec();
    if virt > 0 {
        s.virt = virt;
    }
    stock.insert(path.to_owned(), s);
}

/// A vicerpf mod's new entry `new` among `files`, made like the stock entry its `<new>.like`
/// (`like`) names: an add-on file by its name. vise-vfs reads a resource's sizes from its `RSC8`
/// head, so a resource without one is left out, as is one the game has no `like` entry for, or of
/// another type.
fn like_entry(
    game: &mut Game,
    new: &str,
    files: &BTreeMap<String, Vec<u8>>,
    like: &[u8],
    left_out: &mut Vec<String>,
) -> Option<(String, Vec<u8>)> {
    let Some(bytes) = files.get(new) else {
        left_out.push(format!("{new}{}: left out; no {new} beside it", rows::LIKE));
        return None;
    };
    let like = String::from_utf8_lossy(like);
    let like = like.trim();
    let at = if like.contains('/') {
        like.to_owned()
    } else {
        let dir = new.rsplit_once('/').map_or("", |(d, _)| d);
        format!("{dir}/{like}")
    };
    let stock = match game.stock(&at) {
        Ok(s) => s,
        Err(e) => {
            left_out.push(format!("{new}: left out; made like {at}: {e}"));
            return None;
        }
    };
    let ext = |p: &str| p.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    if ext(new) != ext(&at) {
        left_out.push(format!(
            "{new}: left out; not of the type of {at}, which it is made like"
        ));
        return None;
    }
    if stock.rsc.is_some() && read_loose(bytes).is_err() {
        left_out.push(format!(
            "{new}: left out; a resource with no RSC8 head, from which vise-vfs reads its sizes"
        ));
        return None;
    }
    let name = new.rsplit('/').next().unwrap_or(new).to_owned();
    Some((name, bytes.clone()))
}

/// What a mod's `stream/` file is in place of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// A stock file that is a resource.
    StockResource,
    /// Another stock file.
    Stock,
    /// No stock file: it is new.
    AddOn,
}

/// Why vise-vfs refuses the mod's `stream/` file `name`, if it does: a raw `.zmt` (no RSC8
/// head) in place of a stock resource (VISE 53b3ba98), or a raw add-on `.ztyp` or `.zcd`, whose
/// resource header it reads (e8d2627b).
fn refused(name: &str, bytes: &[u8], place: Place) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    let raw = || read_loose(bytes).is_err();
    let ext = ext.to_ascii_lowercase();
    match ext.as_str() {
        "zmt" if place == Place::StockResource && raw() => {
            Some("raw (no RSC8 head) in place of a stock resource, which vise-vfs refuses")
        }
        "ztyp" | "zcd" if place == Place::AddOn && raw() => {
            Some("raw add-on (no RSC8 head), which vise-vfs can't read")
        }
        _ => None,
    }
}

/// An entry of the game by its key: `key` of `file`'s nested archive `archive` (0: the file's own
/// entries).
#[derive(Debug, Clone, Copy)]
pub struct Keyed<'a> {
    pub file: &'a str,
    pub archive: u64,
    pub key: u64,
}

impl Game {
    /// The entry `key` of `file`'s nested archive `archive` (0: the file's own entries), of type
    /// `ty`, or with no type given the table (type 11) before others: (archive, entry).
    ///
    /// # Errors
    /// The game has no such archive or entry.
    pub fn keyed(&mut self, at: Keyed<'_>, ty: Option<u8>) -> R<(usize, Entry)> {
        let Keyed { file, archive, key } = at;
        let all = self.index.of(&mut self.archives, file)?;
        let archives = &self.archives;
        let want = format!("/{archive:016x}");
        let a = all
            .iter()
            .map(|(a, _)| *a)
            .find(|a| {
                let label = archives.label(*a);
                if archive == 0 {
                    !label.contains('/')
                } else {
                    label.ends_with(&want)
                }
            })
            .ok_or_else(|| Error::NoNested(format!("{file}/{archive:016x}")))?;
        let mut found: Vec<&Entry> = all
            .iter()
            .filter(|(x, e)| *x == a && e.name == key && ty.is_none_or(|t| e.ty == Some(t)))
            .map(|(_, e)| e)
            .collect();
        found.sort_by_key(|e| e.ty != Some(TABLE_TYPE));
        let e = found
            .first()
            .ok_or_else(|| Error::NoEntry(format!("{file}/{key:016x}")))?;
        Ok((a, (*e).clone()))
    }

    /// Applies vicerpf patches `(table, text, patch path)` to their tables in `stock`: the entry an
    /// edit changed already, else the stock one.
    fn patch(&mut self, stock: &mut BTreeMap<String, Stock>, patches: Vec<Patch>) -> R<()> {
        for (target, text, path) in patches {
            let s = self.stock(&target)?;
            let at = stock
                .iter()
                .find(|(_, x)| {
                    x.archive == s.archive
                        && x.entry.name == s.entry.name
                        && x.entry.ty == s.entry.ty
                })
                .map_or_else(|| target.clone(), |(p, _)| p.clone());
            let name = target.rsplit('/').next().unwrap_or(&target);
            stock.entry(at).or_insert(s).patch(
                PatchText {
                    text: &text,
                    at: &path,
                },
                name,
            )?;
        }
        Ok(())
    }

    /// Applies `e` to its entry in `stock` (read from the game the first time).
    fn edit(&mut self, stock: &mut BTreeMap<String, Stock>, e: Edit) -> R<()> {
        let t = &e.at;
        let (archive, entry) = self.keyed(
            Keyed {
                file: &t.file,
                archive: t.archive,
                key: t.key,
            },
            None,
        )?;
        let archives = &self.archives;
        let same = |s: &Stock| {
            s.archive == archive && s.entry.name == entry.name && s.entry.ty == entry.ty
        };
        let path = if let Some(p) = stock.iter().find(|(_, s)| same(s)).map(|(p, _)| p.clone()) {
            p
        } else {
            // an untyped entry of an archive without a type column has no extension
            let ext = entry
                .ty
                .and_then(|ty| archives.ext(ty))
                .map_or_else(String::new, |x| format!(".{x}"));
            let path = t
                .path
                .clone()
                .unwrap_or_else(|| format!("{}/{:016x}/0x{:016x}{ext}", t.file, t.archive, t.key));
            stock.insert(path.clone(), Stock::read(archives, archive, &entry)?);
            path
        };
        if let Some(s) = stock.get_mut(&path) {
            s.bytes = (e.apply)(&s.bytes).map_err(|error| Error::S21 {
                path: path.clone(),
                error,
            })?;
            // only a resource has a virtual block
            match e.virt {
                _ if s.rsc.is_none() => {}
                Virt::Same => {}
                Virt::All => s.virt = s.bytes.len() as u64,
                Virt::Given(v) => s.virt = v,
            }
        }
        Ok(())
    }
}

/// The changed stock tables of [`install`], named for the package and for byte ranges.
fn finish(stock: &BTreeMap<String, Stock>, out: &mut Install) -> R<()> {
    for (path, s) in stock {
        let name = path.rsplit('/').next().unwrap_or(path).to_owned();
        let bytes = s.loose()?;
        // every language's table has one name: each by its own path only
        if let Some(over) = labels::override_path(path) {
            out.overrides.insert(over, bytes);
        } else if name.contains('.') {
            tables(path, bytes, out);
        } else if let Some(rel) = &s.rel {
            out.overrides.insert(rel.clone(), bytes);
        } else {
            out.left_out.push(format!(
                "{path}: no name or type to stage it by: byte ranges, and its game file whole when small"
            ));
        }
        if s.virt == s.entry.virt {
            out.changed
                .push((s.archive, s.entry.clone(), s.bytes.clone()));
        } else {
            out.left_out.push(format!(
                "{path}: not as byte ranges, its virtual block changes size"
            ));
        }
    }
    Ok(())
}

/// A changed stock table `path` under its file name, and under its path in `data.rpf`.
fn tables(path: &str, bytes: Vec<u8>, out: &mut Install) {
    let name = path.rsplit('/').next().unwrap_or(path);
    // a path by name only: vise-vfs's loose mount opens files by path
    if let Some(rest) = path.strip_prefix("data.rpf/")
        && !rest.contains(".rpf/")
        && !name.starts_with("0x")
    {
        out.overrides
            .insert(format!("platform/{rest}"), bytes.clone());
    }
    out.tables.insert(name.to_owned(), bytes);
}

#[cfg(test)]
mod tests {
    use vicerpf_cars::modpack::resource_file;

    use super::*;
    use crate::files::Memory;

    /// File assets read by their range; other assets are no mod files.
    #[test]
    fn assets_read_by_range() {
        let host = Memory::new();
        let path = std::path::PathBuf::from("f");
        host.put(&path, *b"abcdef");
        let named = |name: &str, asset: Asset| Named {
            name: name.into(),
            asset,
        };
        let assets = [
            named(
                "part",
                Asset::File {
                    path: path.clone(),
                    offset: 2,
                    len: 3,
                },
            ),
            named(
                "zip",
                Asset::Zip {
                    zip: path,
                    entry: "e".into(),
                },
            ),
        ];
        let files = read_assets(&host, &assets).unwrap();
        assert_eq!(
            files.into_iter().collect::<Vec<_>>(),
            [("part".to_owned(), b"cde".to_vec())]
        );
    }

    #[test]
    fn raw_files_vise_vfs_refuses() {
        let head = b"RSC8\x26\0\0\0\0\0\0\0\0\0\0\0".as_slice();
        let raw = b"<CVehicleModelInfo/>".as_slice();
        assert!(refused("veh_core.zmt", raw, Place::StockResource).is_some());
        assert_eq!(refused("veh_core.zmt", raw, Place::Stock), None);
        assert_eq!(refused("veh_core.zmt", head, Place::StockResource), None);
        assert!(refused("mine.ZTYP", raw, Place::AddOn).is_some());
        assert!(refused("mine.zcd", raw, Place::AddOn).is_some());
        assert_eq!(refused("mine.zcd", raw, Place::Stock), None);
        assert_eq!(refused("mine.ztyp", head, Place::AddOn), None);
        assert_eq!(refused("mine.zft", raw, Place::AddOn), None);
    }

    /// Two cars' shown names in one table; a French one where a car gives it, else the English.
    #[test]
    fn shown_names_merge_per_language() {
        let host = Memory::new();
        let mut game = Game::fixture(&host, &crate::fixture::game(&host, "names_merge"));
        let a = copy(
            &mut game,
            Renaming {
                donor: crate::fixture::CAR,
                name: "alpha",
            },
            Some("Alpha"),
        )
        .unwrap();
        let mut b = copy(
            &mut game,
            Renaming {
                donor: crate::fixture::CAR,
                name: "beta",
            },
            Some("Beta"),
        )
        .unwrap();
        b.files.insert(
            "data.rpf/data/lang/french_final.rpf/global.json".to_owned(),
            br#"{"beta_name": "Bete"}"#.to_vec(),
        );
        let i = install(&mut game, &[&a.files, &b.files], Vec::new()).unwrap();
        let names = |lang: &str| {
            let t = &i.overrides[&format!("platform/data/lang/{lang}_final.rpf/global.zmt")];
            texttable::entries(t).unwrap().unwrap()
        };
        let (en, fr) = (names("american"), names("french"));
        for (all, beta) in [(&en, "Beta"), (&fr, "Bete")] {
            assert!(all.contains(&(joaat("alpha_name"), "Alpha".to_owned())));
            assert!(all.contains(&(joaat("beta_name"), beta.to_owned())));
        }
    }

    #[test]
    fn data_files_get_loose_names() {
        let mut b: Vec<u8> = [
            joaat("mycar/vehicleinfostr"),
            7,
            joaat("mycar/lights"),
            joaat("other/hullinfo"),
        ]
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
        b.push(0);
        rename_paths(&mut b, "mycar");
        let words: Vec<u32> = b
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        assert_eq!(
            words,
            [
                joaat("mycar_vehicleinfostr"),
                7,
                joaat("mycar_lights"),
                joaat("other/hullinfo")
            ]
        );
        assert_eq!(
            "a/b.ZMT.patch.json".strip_ext(".patch.json"),
            Some("a/b.ZMT")
        );
        assert_eq!("x".strip_ext(".patch.json"), None);
        assert!(
            stock_model("akane_hi.zft") && stock_model("akane.zft") && !stock_model("mycar.zft")
        );
    }

    /// A copy of the test game's car put in its tables (`crate::fixture`): its files under loose
    /// names, the content list naming them, a handling record of its own.
    #[test]
    fn game_copy_installs() {
        use vicerpf_cars::{psin::Dict, pso};
        let host = Memory::new();
        let mut game = Game::fixture(&host, &crate::fixture::game(&host, "copy_installs"));
        let p = copy(
            &mut game,
            Renaming {
                donor: crate::fixture::CAR,
                name: "alphatest",
            },
            Some("Alpha Test"),
        )
        .unwrap();
        let i = install(&mut game, &[&p.files], Vec::new()).unwrap();
        // the fixture's donor has these two files of its own (no `OTHER_FILES`)
        for f in ["vehicleinfo", "vehicleclass"] {
            assert!(
                i.addons[0].contains_key(&format!("alphatest_{f}.zmt")),
                "{f}"
            );
        }
        for m in ["alphatest.zft", "alphatest_mid.zft", "alphatest_hi.zft"] {
            assert!(i.addons[0].contains_key(m), "{m}");
        }
        let xml = |d: &[u8]| {
            let (virt, body) = resource_file(d.to_vec());
            let none = |_: u32| None;
            pso::to_xml(&body, virt.unwrap_or(0), &Dict(&none))
                .unwrap()
                .unwrap()
        };
        let content = xml(&i.tables["vehiclecontent.zmt"]);
        assert!(
            content.contains(">alphatest_vehicleinfo<")
                && content.contains(">alphatest_vehicleclass<")
        );
        let handling = xml(&i.tables["vehiclehandling.zmt"]);
        assert!(handling.contains(&format!("0x{:08X}", joaat("alphatest"))));
        assert_eq!(
            i.overrides["platform/data/vehiclehandling.zmt"],
            i.tables["vehiclehandling.zmt"]
        );
        // the shown name in each language's table, by its own path only
        for lang in ["american", "french"] {
            let t = &i.overrides[&format!("platform/data/lang/{lang}_final.rpf/global.zmt")];
            let all = texttable::entries(t).unwrap().unwrap();
            assert!(
                all.contains(&(joaat("alphatest_name"), "Alpha Test".to_owned())),
                "{lang}"
            );
        }
        assert!(!i.tables.contains_key("global.zmt"));
        assert!(
            !i.left_out.iter().any(|l| l.contains("_final")),
            "{:?}",
            i.left_out
        );
        assert!(game.check_new(crate::fixture::CAR).is_err());
    }
}
