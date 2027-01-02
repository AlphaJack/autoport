//! s21carloader cars' own files, decoded.
//!
//! A car's `s21car.json` (or its DLL's) and the files it names, its `S21PTCH1` texture patches
//! checked against the game's bytes, and what a build of it left in the cache. `write/s21cars.rs`
//! builds the cars from them; `load/s21cars.rs` runs both. FORMATS.md -> "s21carloader car".

use std::path::{Path, PathBuf};

use crate::model::Component;
use crate::read::cars::{CarOf, valet_of};
use crate::read::formats::valet_lights;
use crate::read::formats::{hzsound, s21};
use crate::read::rows;
use autoport_ir::cache::s21::{RECORDS, REQUESTS, STAMP};
use autoport_ir::error::{self, FileError};
use autoport_ir::files;
use autoport_ir::files::{Files, Shared as FilesOf, file_stamps};
use autoport_ir::game;
use autoport_ir::hash::{fnv, sha256};
use autoport_ir::ir::hzsound::{OFF, Reference, Sound};
use autoport_ir::ir::lamps::FILE as PRESETS;
use autoport_ir::ir::s21::{DIFF_MAGIC, Fragment};
use autoport_ir::ir::s21car::Car as S21Car;
use autoport_ir::ir::s21car::{GraftFile, Over, Whole};
use autoport_ir::ir::valet::{Error as ValetError, Found};
use autoport_ir::ir::{Aspects, Car, DataRef, FileStock, Format, Range};
use autoport_ir::text::hex64;

type R<T> = Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Read(#[from] s21::Error),
    #[error("{0}")]
    File(#[from] FileError),
    /// A key of the build's cache is not hex.
    #[error("{0:?} is not a hex key")]
    Hex(String),
    /// A file the car names is not one of its own (outside its folder, or not in its DLL).
    #[error("{0}: not a file of the car")]
    NotInCar(String),
    /// The car's own sound in the game's audio (`native_sound`) does not read.
    #[error("{path}: {source}")]
    Sound {
        path: String,
        source: hzsound::Error,
    },
    /// A texture patch's game file is not the one it was made for.
    #[error("{0} does not hold the bytes the texture patch was made for (another game version?)")]
    PatchStock(String),
}

/// Bumped when the output for the same inputs changes.
const VERSION: &str = "s21 6";
/// The car's description in its folder or DLL.
pub const JSON: &str = "s21car.json";

/// Where a car's files are.
#[doc(hidden)]
pub enum Source {
    /// A folder of the host's files.
    Dir(FilesOf, PathBuf),
    /// A DLL's bytes and its files' places in them.
    Dll(bytes::Bytes, Vec<(String, std::ops::Range<usize>)>),
}

impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dir(_, dir) => f.debug_tuple("Dir").field(dir).finish_non_exhaustive(),
            Self::Dll(_, files) => f.debug_tuple("Dll").field(files).finish_non_exhaustive(),
        }
    }
}

impl Source {
    fn of(fs: &dyn Files, c: &Component) -> R<Self> {
        if c.format == Format::S21Dll {
            let bytes = fs.read(&c.path).map_err(error::at(&c.path))?;
            let files = s21::dll_files(&bytes)?;
            Ok(Self::Dll(bytes, files))
        } else {
            Ok(Self::Dir(fs.shared(), c.path.clone()))
        }
    }

    /// The car's file `name` (s21build: a file of the car's own folder only).
    ///
    /// # Errors
    /// `name` is not one of the car's files, or it does not read.
    #[doc(hidden)]
    pub fn read(&self, name: &str) -> R<Vec<u8>> {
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
            Self::Dir(fs, d) => files::files_under(&**fs, d),
            Self::Dll(..) => vec![c.path.clone()],
        }
    }
}

/// The car of an s21 component, and where its files are. A loader's shared grafts are a car with
/// no name and nothing but its grafts.
///
/// # Errors
/// Its `s21car.json` (or `shared.json`) does not read or is not one.
#[doc(hidden)]
pub fn car_of(fs: &dyn Files, c: &Component) -> R<(S21Car, Source)> {
    let src = Source::of(fs, c)?;
    let car = if c.format == Format::S21Grafts {
        let json = src.read(s21::SHARED_JSON)?;
        S21Car {
            name: String::new(),
            grafts: s21::read_grafts(&String::from_utf8_lossy(&json))?,
            parts: Vec::new(),
            unknown_parts: Vec::new(),
            register: None,
            patches: Vec::new(),
            content: false,
            live_dials: false,
            sound: None,
            native_sound: None,
        }
    } else {
        let json = src.read(JSON)?;
        s21::read(&String::from_utf8_lossy(&json))?
    };
    Ok((car, src))
}

/// Where a car is built from and into: the game's folder, and the car's own under the cache.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Folders<'a> {
    pub game: &'a Path,
    pub out: &'a Path,
}

/// An s21 car as a build takes it: its description and files, its lamps (`valet_lights.txt`), and
/// the stamp of every file it is built from.
#[doc(hidden)]
#[derive(Debug)]
pub struct Inputs {
    pub car: S21Car,
    pub src: Source,
    pub lamps: Option<valet_lights::Found>,
    pub stamp: String,
}

/// What the build of the s21 component `c` from the game in `game_dir` reads.
///
/// # Errors
/// The car does not read.
#[doc(hidden)]
pub fn inputs(fs: &dyn Files, c: &Component, game_dir: &Path) -> R<Inputs> {
    let (car, src) = car_of(fs, c)?;
    let mut paths = game_paths(game_dir, &car);
    paths.extend(src.paths(c));
    let lamps = lamps_of(fs, c, game_dir, &mut paths);
    let stamp = format!("{VERSION}\n{}", file_stamps(fs, &paths));
    Ok(Inputs {
        car,
        src,
        lamps,
        stamp,
    })
}

/// The stamp of the files under `dir`, as a build stamps its inputs.
#[doc(hidden)]
pub fn stamp_of(fs: &dyn Files, dir: &Path) -> String {
    let paths = files::files_under(fs, dir);
    format!("{VERSION}\n{}", file_stamps(fs, &paths))
}

/// The game files a car reads: the executable and every file its grafts name.
fn game_paths(game_dir: &Path, car: &S21Car) -> Vec<PathBuf> {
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

/// The lamps of the s21 car `c` (`valet_lights.txt`, which Valet reads from a car folder only), if
/// any; the files its build then reads too go in `paths`.
fn lamps_of(
    fs: &dyn Files,
    c: &Component,
    game_dir: &Path,
    paths: &mut Vec<PathBuf>,
) -> Option<valet_lights::Found> {
    if c.format != Format::S21 {
        return None;
    }
    let found = valet_lights::find(fs, &c.path)?;
    paths.extend(found.files.iter().cloned());
    paths.push(game_dir.join(PRESETS));
    Some(found)
}

/// What a build of the car in `out` made for the same `stamp`: the texture names its new entries
/// need and the names of its register records; `None` when it was for other inputs.
///
/// # Errors
/// A name there is not hex.
#[doc(hidden)]
pub fn cached(fs: &dyn Files, out: &Path, stamp: &str) -> R<Option<(Vec<u64>, Vec<u32>)>> {
    if fs.read_string(&out.join(STAMP)).is_ok_and(|s| s == stamp)
        && let Ok(requests) = fs.read_string(&out.join(REQUESTS))
        && let Ok(records) = fs.read_string(&out.join(RECORDS))
    {
        let requests = numbers(&requests)?;
        let records = numbers(&records)?;
        return Ok(Some((requests, records)));
    }
    Ok(None)
}

/// The hex numbers of a list of the cache, one a line.
fn numbers<T: TryFrom<u64>>(text: &str) -> R<Vec<T>> {
    text.lines()
        .map(|l| {
            hex64(l)
                .and_then(|v| T::try_from(v).ok())
                .ok_or_else(|| Error::Hex(l.to_owned()))
        })
        .collect()
}

/// The files of `car`'s grafts that its new entries, built `over`, take ([`Over::takes`]),
/// decoded, in the order of its grafts; `None` for the others.
///
/// # Errors
/// A graft's file does not read or decode.
#[doc(hidden)]
pub fn graft_files(car: &S21Car, src: &Source, over: Over) -> R<Vec<Option<GraftFile>>> {
    let mut out = Vec::new();
    for g in &car.grafts {
        if over.takes(g) {
            let file = src.read(&g.path)?;
            out.push(Some(graft_file(file)?));
        } else {
            out.push(None);
        }
    }
    Ok(out)
}

/// A graft's file: an `S21DIFF1`, decoded, or the entry's bytes.
fn graft_file(file: Vec<u8>) -> R<GraftFile> {
    Ok(if file.starts_with(DIFF_MAGIC) {
        GraftFile::Diff(s21::diff(&file)?)
    } else {
        GraftFile::Bytes(file)
    })
}

/// The car's register fragment, decoded; `None` when it has none.
///
/// # Errors
/// The fragment does not read or decode.
#[doc(hidden)]
pub fn register(car: &S21Car, src: &Source) -> R<Option<Fragment>> {
    let Some(r) = &car.register else {
        return Ok(None);
    };
    let file = src.read(r)?;
    Ok(Some(s21::fragment(&file)?))
}

/// The car's `S21PTCH1` texture patches: same-length byte ranges of the game's files, each checked
/// against the game's own bytes (s21build `patch_build`), their data in the copies of the patch
/// files to write.
#[doc(hidden)]
#[derive(Debug)]
pub struct Patches {
    pub ranges: Vec<Range>,
    /// Each patch file's bytes, by where its copy goes.
    pub copies: Vec<(PathBuf, Vec<u8>)>,
    /// How many patch files the car has.
    pub files: usize,
}

/// The texture patches of the s21 component `c` over the game in `at.game`, their copies in
/// `at.out`; `None` when it has none.
///
/// # Errors
/// A patch does not read, or the game's file is not the one it was made for.
#[doc(hidden)]
pub fn patches(fs: &dyn Files, c: &Component, at: Folders<'_>) -> R<Option<Patches>> {
    let (car, src) = car_of(fs, c)?;
    patches_of(fs, &car.patches, &src, at)
}

/// The texture patches `names` of the `LNcarLoader` car in `dir` (`lncar.json` `patches`, the
/// same `S21PTCH1` files: `LNbuild`'s `patch_build`), as [`patches`] gives an s21 car's.
///
/// # Errors
/// As [`patches`].
#[doc(hidden)]
pub fn lncar_patches(
    fs: &dyn Files,
    dir: &Path,
    names: &[String],
    at: Folders<'_>,
) -> R<Option<Patches>> {
    patches_of(fs, names, &Source::Dir(fs.shared(), dir.to_path_buf()), at)
}

/// The texture patches `names` of the car whose files `src` holds.
fn patches_of(
    fs: &dyn Files,
    names: &[String],
    src: &Source,
    at: Folders<'_>,
) -> R<Option<Patches>> {
    let Folders {
        game: game_dir,
        out: dir,
    } = at;
    if names.is_empty() {
        return Ok(None);
    }
    let mut ranges = Vec::new();
    let mut copies = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let bytes = src.read(name)?;
        let p = s21::read_patch(&bytes)?;
        let stock = game::find_game_file(fs, game_dir, &p.file)
            .ok_or_else(|| Error::PatchStock(p.file.clone()))?;
        if fs.meta(&stock).map_err(error::at(&stock))?.len != p.size {
            return Err(Error::PatchStock(p.file));
        }
        let copy = dir.join(format!("{i}.s21patch"));
        for part in &p.parts {
            let old = fs
                .read_at(&stock, part.offset, part.len)
                .map_err(error::at(&stock))?;
            if fnv(&old) != part.old_fnv {
                return Err(Error::PatchStock(p.file));
            }
            ranges.push(Range {
                file: p.file.clone(),
                offset: part.offset,
                len: part.len as u64,
                raw: true,
                old_sha256: Some(sha256(&old)),
                new_sha256: None,
                file_stock: Some(FileStock {
                    size: p.size,
                    sha256: None,
                }),
                table: false,
                aspects: Aspects::ALL,
                data: DataRef {
                    path: copy.clone(),
                    offset: part.at as u64,
                    len: part.len as u64,
                    zlib: false,
                    xor: false,
                },
            });
        }
        copies.push((copy, bytes));
    }
    Ok(Some(Patches {
        ranges,
        copies,
        files: names.len(),
    }))
}

/// What the stamps of the built components `kept` say, for the shared tables' cache.
#[must_use]
pub fn stamps(fs: &dyn Files, kept: &[&Component]) -> String {
    kept.iter()
        .filter_map(|c| c.built.as_ref())
        .map(|b| fs.read_string(&b.join(STAMP)).unwrap_or_default())
        .collect()
}

/// An s21 car for the shared tables, as read: its rows, the `valet.ini` it has, and the entries it
/// replaces whole.
#[doc(hidden)]
#[derive(Debug)]
pub struct Read {
    pub car: Car,
    pub s21: S21Car,
    pub valet: Option<Result<Found, ValetError>>,
    pub wholes: Vec<Whole>,
    /// What of its rows is left out, for the log.
    pub left: Vec<String>,
    /// Its own sound in the game's audio (`native_sound`), when it names one.
    pub native: Option<(Reference, Native)>,
}

/// A car's own sound in the game's audio, as its files give it.
#[doc(hidden)]
#[derive(Debug)]
pub enum Native {
    /// The player switched it off ([`OFF`] in the car's folder, Hazey Car Loader 2.1's switch).
    Off,
    Read(Box<Sound>),
    /// Its file is missing or does not read.
    Unread(Error),
}

/// The car's own sound `r` in the game's audio, from the files of `src`.
fn native(fs: &dyn Files, src: &Source, r: &Reference) -> Native {
    if let Source::Dir(_, dir) = src
        && fs.exists(&dir.join(OFF))
    {
        return Native::Off;
    }
    let sound = src.read(&r.path).and_then(|b| {
        hzsound::read(&b).map_err(|source| Error::Sound {
            path: r.path.clone(),
            source,
        })
    });
    match sound {
        Ok(s) => Native::Read(Box::new(s)),
        Err(e) => Native::Unread(e),
    }
}

/// Car `c` with its register fragment, name and parts, and the entries it replaces whole.
///
/// A change file is that entry's diff; files of `overrides` (folders of shared lists for a car, by
/// the car they are for) take the place of the car's own.
///
/// # Errors
/// A file of the car does not read.
#[doc(hidden)]
pub fn car(fs: &dyn Files, c: &Component, overrides: &[(String, &Path)]) -> R<Read> {
    let (s, src) = car_of(fs, c)?;
    let name = s.name.to_ascii_lowercase();
    let mut car = Car::added(&name, c);
    let left = rows::s21(&mut car, &s, |p| src.read(p))?;
    let valet = valet_of(fs, c);
    let mut wholes = Vec::new();
    for g in s.grafts.iter().filter(|g| g.like.is_none()) {
        let over = overrides
            .iter()
            .filter(|(t, _)| *t == name)
            .map(|(_, d)| Source::Dir(fs.shared(), d.to_path_buf()))
            .find_map(|s| s.read(&g.path).ok());
        let file = match over {
            Some(f) => f,
            None => src.read(&g.path)?,
        };
        wholes.push(Whole {
            graft: g.clone(),
            rows: rows::s21_whole(file, g.virt)?,
        });
    }
    let sound = (s.native_sound.clone()).map(|r| {
        let n = native(fs, &src, &r);
        (r, n)
    });
    Ok(Read {
        car,
        s21: s,
        valet,
        wholes,
        left,
        native: sound,
    })
}
