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
use vicerpf_cars::write::loose_resource;
use vicerpf_cars::{patch, texttable};
use vicerpf_core::hash::joaat;
use vicerpf_core::rpf::Entry;

use crate::error::{self, FileError};
use crate::files::Files;
use crate::hash::name_hash;
use crate::ir::{Patch, RowSet, TableId, TableRows};
use crate::read::changeset::CarFile;
use crate::read::game::{self, Archives, OpenError};
use crate::read::register::Renaming;
use crate::read::rows;

pub mod labels;
mod staging;

pub use staging::{Apply, Edit, Keyed, Target, Virt, addons, install, install_merged, read_assets};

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
    /// A raw resource's pointer, at `at` in its virtual block, points past the end of its block.
    StrayPointer {
        at: usize,
        target: u64,
    },
    /// A raw resource's part lies across two of the game's memory blocks (vicerpf's `cut`).
    Cut(String),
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
            Self::StrayPointer { at, target } => write!(
                f,
                "the pointer at 0x{at:x} (0x{target:x}) is past the end of its block"
            ),
            Self::Cut(why) => f.write_str(why),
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
        .and_then(crate::read::formats::text::hex64)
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
        for part in MODEL_PARTS {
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

/// The models `car copy` copies from its donor, by their suffix: `<car>.zft`, `_mid`, `_hi`.
const MODEL_PARTS: [&str; 3] = ["", "_mid", "_hi"];

/// A `.like` sidecar beside each of the copy's models among `addons` (`<name><part>.zft.like`).
///
/// Each names the donor's model it was copied from: vise-vfs gives the new model that model's
/// texture list (VISE 1.2.5, `crate::vise::LIKE`).
#[must_use]
pub fn likes(car: Renaming<'_>, addons: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>> {
    let Renaming { donor, name } = car;
    let donor = donor.to_ascii_lowercase();
    MODEL_PARTS
        .iter()
        .map(|part| (format!("{name}{part}.zft"), format!("{donor}{part}\n")))
        .filter(|(model, _)| addons.contains_key(model))
        .map(|(model, line)| (format!("{model}.{}", crate::vise::LIKE), line.into_bytes()))
        .collect()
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

#[cfg(test)]
mod tests {
    use vicerpf_cars::modpack::resource_file;
    use vicerpf_cars::write::read_loose;

    use super::staging::{Place, StripExt as _, headless, refused, stock_model};
    use super::*;
    use crate::files::Memory;
    use crate::ir::{Asset, Named};
    use crate::read::changeset::rename_paths;

    /// Each model the copy has names the donor's it was copied from.
    #[test]
    fn a_copy_s_models_name_their_donor_s() {
        let addons: BTreeMap<String, Vec<u8>> = ["mine.zft", "mine_hi.zft", "mine_vehicleinfo.zmt"]
            .into_iter()
            .map(|n| (n.to_owned(), Vec::new()))
            .collect();
        let got = likes(
            Renaming {
                donor: "Fast",
                name: "mine",
            },
            &addons,
        );
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            [
                ("mine.zft.like".to_owned(), b"fast\n".to_vec()),
                ("mine_hi.zft.like".to_owned(), b"fast_hi\n".to_vec()),
            ]
        );
    }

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

    /// A stock entry of `virt` bytes of virtual block and `phys` of physical, as a resource.
    fn stock_resource(virt: u32, phys: u32) -> Stock {
        Stock {
            archive: 0,
            entry: Entry {
                name: 0,
                hash32: None,
                ty: None,
                offset: 0,
                stored: 0,
                size: u64::from(virt + phys),
                cipher: None,
                chunks: Vec::new(),
                chunk_fmt: 0,
                digest: None,
                virt: u64::from(virt),
                rsc: Some([virt | 0x8000_0005, phys | 3]),
            },
            bytes: Vec::new(),
            virt: u64::from(virt),
            rsc: Some([virt | 0x8000_0005, phys | 3]),
            rel: None,
        }
    }

    /// A loose resource's block sizes: (virtual, both).
    fn loose_sizes(f: &[u8]) -> (u64, usize) {
        let (virt, body) = read_loose(f).unwrap();
        (virt, body.len())
    }

    /// A new resource with no RSC8 head takes its sizes from the stock entry it is made like: its
    /// own, when sized (VRES); the stock entry's when raw, of its length or with no physical block.
    #[test]
    fn headless_resources_take_sizes() {
        let stock = stock_resource;
        // raw, of the stock entry's length: its sizes and flags
        let raw = headless(stock(0x20, 0x30), &[7; 0x50], "a.zmt").unwrap();
        assert_eq!(loose_sizes(&raw), (0x20, 0x50));
        let words = |f: &[u8]| {
            let w = |o: usize| u32::from_le_bytes(f[o..o + 4].try_into().unwrap());
            (w(8), w(12))
        };
        assert_eq!(words(&raw), (0x8000_0025, 0x33));
        // raw, no physical block: any length is its virtual block
        assert_eq!(
            loose_sizes(&headless(stock(0x20, 0), &[7; 0x40], "a.zmt").unwrap()),
            (0x40, 0x40)
        );
        // sized: its own blocks, the stock entry's flags
        let vres = [
            &b"VRES"[..],
            &1u32.to_le_bytes(),
            &0x40u32.to_le_bytes(),
            &0x10u32.to_le_bytes(),
            &[7; 0x50],
        ]
        .concat();
        let made = headless(stock(0x20, 0x30), &vres, "a.zmt").unwrap();
        assert_eq!(loose_sizes(&made), (0x40, 0x50));
        assert_eq!(words(&made), (0x8000_0045, 0x13));
    }

    /// A raw resource of another length over a stock entry with a physical block keeps that block's
    /// length and gives the rest to the virtual block (vicerpf's `virt_of`), when its pointers stay
    /// inside their blocks and its parts can be checked.
    #[test]
    fn raw_resources_of_another_length_keep_the_physical_block() {
        let stock = stock_resource;
        let with = |pointers: &[(usize, u64)]| {
            let mut body = vec![7; 0x60];
            for (at, p) in pointers {
                body[*at..at + 8].copy_from_slice(&p.to_le_bytes());
            }
            body
        };
        // longer and shorter: the physical block is the stock entry's 0x30 bytes
        let longer = headless(stock(0x20, 0x30), &with(&[]), "a.zmt").unwrap();
        assert_eq!(loose_sizes(&longer), (0x30, 0x60));
        let shorter = headless(stock(0x40, 0x30), &[7; 0x40], "a.zmt").unwrap();
        assert_eq!(loose_sizes(&shorter), (0x10, 0x40));
        // pointers to the last bytes of each block are fine
        let inside = with(&[(0, 0x5000_002F), (8, 0x6000_002F)]);
        assert!(headless(stock(0x20, 0x30), &inside, "a.zmt").is_ok());
        // a pointer past the end of its block is not
        for (at, p) in [(0x10, 0x5000_0030), (0x28, 0x6000_0030)] {
            let made = headless(stock(0x20, 0x30), &with(&[(at, p)]), "a.zmt");
            assert!(
                matches!(made, Err(Error::StrayPointer { at: a, target }) if a == at && target == p),
                "{made:?}"
            );
        }
        // in the physical block, words that look like pointers are data
        assert!(headless(stock(0x20, 0x30), &with(&[(0x30, 0x5000_0FFF)]), "a.zmt").is_ok());
        // too short for the physical block
        assert!(headless(stock(0x20, 0x30), &[7; 0x30], "a.zmt").is_err());
        // a model's parts are not read here: refused
        let model = headless(stock(0x20, 0x30), &with(&[]), "a.zft");
        assert!(matches!(model, Err(Error::Cut(_))), "{model:?}");
        // of the stock entry's length, unchecked as before
        assert!(headless(stock(0x20, 0x30), &[7; 0x50], "a.zft").is_ok());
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
