//! New cars' own files, read.
//!
//! What a car copy is made from (a mod folder, a pack's models and records, a zipped bike pack, an
//! `OpenSix` vehicle pack's models, a set's own sheet), the stamp of those inputs, and what a build
//! of it, or of the new cars' shared tables, left in the cache, as a car of the IR.
//! `write/copies.rs` and `write/shared.rs` make them; `load/copies.rs` runs both. FORMATS.md ->
//! "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::io::{self, Read as _};
use std::num::ParseIntError;
use std::path::{Path, PathBuf};

use crate::model::{CarCopy, Component, CopySource};
use crate::read::cars::CarOf;
use crate::read::formats::opensix_pack::{self, Place};
use crate::read::formats::{lncar, s21};
use crate::read::{rows, scan, unpack};
use autoport_ir::cache::copy::{ADDON, MOD, PIECE, RECORDS, STAMP};
use autoport_ir::cache::shared::{BY_PACK, CATALOGUE, LOG, PACK_ID, SERVE};
use autoport_ir::error::{self, FileError};
use autoport_ir::files;
use autoport_ir::files::{Files, file_stamps};
use autoport_ir::ir;
use autoport_ir::ir::class_shape::ClassShape;
use autoport_ir::ir::copy::{Files as Placed, Records, own_at};
use autoport_ir::ir::parts::SHARED;
use autoport_ir::ir::shared::{Cached, Serve};
use autoport_ir::ir::{Asset, Base, Car, Format, Named, RowSet, Rows};
use autoport_ir::names;
use autoport_ir::names::FORGE_MANIFEST;
use autoport_ir::names::{BIKEPACK_MANIFEST, OASIS_RESOURCES};
use autoport_ir::text;
use autoport_ir::vise::{CATALOGUE as PACKAGE_CATALOGUE, Staged, changeset::CarFile};

pub type R<T> = Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Unpack(#[from] unpack::Error),
    #[error("{0}")]
    S21(#[from] s21::Error),
    #[error("{0}")]
    OpenSix(#[source] opensix_pack::Error),
    #[error("{0}")]
    Rows(#[source] rows::Error),
    #[error("{0}")]
    File(#[from] FileError),
    /// A file of the cache can't be read.
    #[error("{0}")]
    Io(#[from] io::Error),
    /// A `modifs.zip` entry can't be read.
    #[error("{name}: {source}")]
    ZipEntry { name: String, source: io::Error },
    /// A cached range's name is not `<file>@<offset>`.
    #[error("bad range name")]
    RangeName,
    /// A cached range's offset is not hex.
    #[error("{0}")]
    RangeOffset(#[source] ParseIntError),
}

/// Bumped when the output for the same inputs changes.
const VERSION: &str = "carcopy 10";
/// Game files a copy is made from.
const GAME_FILES: [&str; 3] = ["packs.rpf", "levels.rpf", "data.rpf"];
/// Largest `modifs.zip` entry read.
const MAX_ENTRY: u64 = 256 << 20;

fn stamp(fs: &dyn Files, paths: &[PathBuf]) -> String {
    format!("{VERSION}\n{}", file_stamps(fs, paths))
}

fn game_paths(game_dir: &Path) -> Vec<PathBuf> {
    GAME_FILES.iter().map(|f| game_dir.join(f)).collect()
}

/// The stamp of what `c`'s copy is made from: the game's files in `game_dir`, its own, a Czft
/// add-on's installer tables and the models of a package update read over its car's.
#[doc(hidden)]
pub fn inputs(fs: &dyn Files, c: &Component, game_dir: &Path) -> String {
    let mut paths = game_paths(game_dir);
    paths.extend(own_inputs(fs, c));
    stamp(fs, &paths)
}

/// The files of its pack that `c`'s copy is made from.
fn own_inputs(fs: &dyn Files, c: &Component) -> Vec<PathBuf> {
    let mut paths = if fs.is_dir(&c.path) {
        files::files_under(fs, &c.path)
    } else {
        vec![c.path.clone()]
    };
    if c.format == Format::CzftAddon {
        paths.extend(crate::read::czft::tables(fs, &c.path).paths());
    }
    if let Some(over) = &c.updated {
        paths.extend(files::files_under(fs, over));
    }
    paths
}

/// The files under `root`, by their path in it.
fn read_files(fs: &dyn Files, root: &Path) -> R<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for f in files::files_under(fs, root) {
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
///
/// # Errors
/// A file does not read.
#[doc(hidden)]
pub fn folder_files(fs: &dyn Files, dir: &Path) -> R<BTreeMap<String, Vec<u8>>> {
    Ok(read_files(fs, dir)?
        .into_iter()
        .filter(|(rel, _)| !rel.split('/').any(|p| p.starts_with('.')))
        .collect())
}

/// A file of a pack, read whole.
///
/// # Errors
/// It does not read.
#[doc(hidden)]
pub fn file(fs: &dyn Files, path: &Path) -> R<Vec<u8>> {
    Ok(Vec::from(fs.read(path).map_err(error::at(path))?))
}

/// The own files of the folder `dir` that go over car `car`'s copy (`files`): its models, and its
/// records when `records` ([`own_at`]), by where they go, in the order they are found.
///
/// # Errors
/// A file does not read.
#[doc(hidden)]
pub fn own_files(
    fs: &dyn Files,
    dir: &Path,
    (car, records): (&str, Records),
    files: &Placed,
) -> R<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    for f in files::files_under(fs, dir) {
        let name = f
            .file_name()
            .map_or_else(Default::default, |n| n.to_string_lossy());
        let of = CarFile { car, file: &name };
        if let Some(at) = own_at(of, files, records)
            && f.parent() == Some(dir)
        {
            let b = fs.read(&f).map_err(error::at(&f))?;
            out.push((at, Vec::from(b)));
        }
    }
    Ok(out)
}

/// A zipped bike pack's (`c.path`) own models and records that go over the copy `copy`'s
/// `files`, by where they go, and its manifest.
///
/// # Errors
/// The zip or an entry does not read.
#[doc(hidden)]
pub fn zip_files(
    fs: &dyn Files,
    c: &Component,
    copy: &CarCopy,
    files: &Placed,
) -> R<(Placed, Option<Vec<u8>>)> {
    let mut own = Placed::new();
    let mut manifest = None;
    unpack::zip_entries(fs, &c.path, |name, is_dir, r| {
        let file = name.rsplit('/').next().unwrap_or(name);
        let of = CarFile {
            car: &copy.name,
            file,
        };
        let at = own_at(of, files, Records::Own);
        if is_dir || (at.is_none() && name != BIKEPACK_MANIFEST) {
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
                own.insert(at, b);
            }
            None => manifest = Some(b),
        }
        Ok::<_, Error>(true)
    })?;
    Ok((own, manifest))
}

/// Models by where they go in a copy's files.
#[doc(hidden)]
pub type Models = Vec<(String, Vec<u8>)>;

/// An `OpenSix` vehicle pack's models (at `place`), by where they go in a copy's files, and what
/// it sets of the copy's class file.
///
/// # Errors
/// The pack does not read.
#[doc(hidden)]
pub fn opensix_models(fs: &dyn Files, place: Place<'_>) -> R<(Models, ClassShape)> {
    let (v, models) = opensix_pack::models(fs, place).map_err(Error::OpenSix)?;
    let models = models
        .into_iter()
        .map(|(m, b)| (format!("stream/{m}"), b))
        .collect();
    Ok((models, v.shape))
}

/// A loose add-on set's own `<car>_vehicleinfostr.zmt` in `dir`, whatever its case.
#[doc(hidden)]
pub fn set_sheet(fs: &dyn Files, dir: &Path, car: &str) -> Option<PathBuf> {
    let want = format!("{car}{}", scan::SET_SHEET);
    files::files_under(fs, dir).into_iter().find(|f| {
        f.parent() == Some(dir)
            && f.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&want))
    })
}

/// The names of a built copy's own catalogue records ([`RECORDS`]); none when it has none.
#[doc(hidden)]
pub fn own_names(fs: &dyn Files, out: &Path) -> Vec<u32> {
    let text = fs.read_string(&out.join(RECORDS)).unwrap_or_default();
    text.lines().filter_map(|l| l.parse().ok()).collect()
}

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
#[doc(hidden)]
pub fn own_handling_info(fs: &dyn Files, built: &Path, copy: &CarCopy) -> bool {
    fs.is_file(&built.join(ADDON).join(handling_info(copy)))
}

/// A built copy's car.
///
/// Its catalogue rows: its own records ([`PIECE`]) when it has them, else
/// its donor's cloned, with an installed Vehicle Forge add-on's own values set over them. Its
/// handling row: cloned from the donor's by `car copy` when a `handlinginfo` is among its add-on
/// files, else the donor's own; a PROJECT OASIS add-on's own handling file given whole
/// (`rows::oasis_handling`). A vicerpf mod with no car is held as a car by its label.
///
/// # Errors
/// Its records do not read.
#[doc(hidden)]
pub fn built_car(fs: &dyn Files, c: &Component, built: &Path) -> R<Car> {
    let mut car = Car::of(c)
        .into_iter()
        .next()
        .unwrap_or_else(|| Car::added(&c.label, c));
    let piece = built.join(PIECE);
    if fs.is_file(&piece) {
        let rows = fs.read(&piece).map_err(error::at(&piece))?;
        let fragment = s21::fragment(&rows)?;
        car.catalogue = Rows::from(Base::Given(RowSet::Register(fragment)));
    }
    if let Some(copy) = &c.copy {
        if !own_handling_info(fs, built, copy) {
            car.handling.base = Base::Stock;
        }
        let own = c.path.join(OASIS_RESOURCES).join(handling_info(copy));
        if c.format == Format::OasisAddon && fs.is_file(&own) {
            let file = fs.read(&own).map_err(error::at(&own))?;
            rows::oasis_handling(&mut car, &file);
        }
    }
    // read when scanned, which refuses a manifest whose values don't read
    // (`read_forge_installed`)
    let manifest = c.path.join(FORGE_MANIFEST);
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
///
/// # Errors
/// Its records or files do not read.
#[doc(hidden)]
pub fn copy_car(fs: &dyn Files, c: &Component, built: &Path) -> R<Car> {
    let mut car = built_car(fs, c, built)?;
    car.assets = mod_assets(fs, &built.join(MOD))?;
    // its streamed files (models) are no rows
    let wanted: Vec<Named> = car
        .assets
        .iter()
        .filter(|n| !n.name.starts_with(names::STREAM))
        .cloned()
        .collect();
    let files = ir::asset_files(fs, &wanted)?;
    rows::vicerpf(&mut car, &files).map_err(Error::Rows)?;
    Ok(car)
}

/// The files under `root` (a vicerpf mod folder) as assets, by their path in it.
fn mod_assets(fs: &dyn Files, root: &Path) -> R<Vec<Named>> {
    let mut out = Vec::new();
    for f in files::files_under(fs, root) {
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

/// The pack's copy of the game's handling list that `c`'s plugin puts in place (the V Cars
/// packs'), when there is one.
#[doc(hidden)]
pub fn staged_handling(fs: &dyn Files, c: &Component) -> Option<PathBuf> {
    let path = scan::staged::handling(c.staged.as_ref()?);
    fs.is_file(&path).then_some(path)
}

/// The kept components with new cars.
///
/// Car copies (and packs of models with no car mod), s21 cars, the one whose pack's plugin's copy
/// of its shared files is used ([`crate::model::StagedCopy::chosen`]), and OASIS's independent
/// cars.
#[derive(Debug)]
pub struct NewCars<'a> {
    pub copies: Vec<&'a Component>,
    pub s21: Vec<&'a Component>,
    pub staged: Option<&'a Component>,
    pub independent: Vec<&'a Component>,
    /// The VISE packages in the packs with rows of the shared tables or stock entries.
    pub nested: Vec<&'a Component>,
}

/// The first line of the shared tables' stamp: how they are made. A cache made another way (byte
/// ranges of entries vise-vfs merges too, a pool without the VISE packages' models) is remade.
const SHARED_FORM: &str = "form 3: no byte ranges of entries vise-vfs merges; the VISE packages' models in the pool; each pack's rows vise-vfs merges in its package\n";

/// What the new cars' shared tables are made from, to tell whether their cache is current.
///
/// How they are made (`SHARED_FORM`), the game's files in `game_dir`, the models `added`, the stamps
/// of `cars`' builds and of the pack's copy of the handling list, and the files of the independent
/// cars with their boot plugins.
#[doc(hidden)]
pub fn shared_inputs(
    fs: &dyn Files,
    game_dir: &Path,
    added: &[&str],
    cars: &NewCars<'_>,
) -> String {
    let NewCars {
        copies,
        s21,
        staged,
        independent,
        nested,
    } = cars;
    let mut inputs = format!(
        "{SHARED_FORM}{}added {}\n",
        stamp(fs, &game_paths(game_dir)),
        added.join(" ")
    );
    inputs.push_str(&file_stamps(
        fs,
        SHARED.iter().map(|s| game_dir.join(s.file)),
    ));
    for b in copies.iter().filter_map(|c| c.built.as_deref()) {
        inputs.push_str(&fs.read_string(&b.join(STAMP)).unwrap_or_default());
    }
    inputs.push_str(&crate::read::s21cars::stamps(fs, s21));
    let handling = (staged.iter()).filter_map(|c| c.staged.as_ref().map(scan::staged::handling));
    inputs.push_str(&file_stamps(fs, handling));
    // an independent car's tables and record, and the plugin that gives it its layout
    let own = (independent.iter()).flat_map(|c| {
        let mut paths = files::files_under(fs, &c.path);
        paths.extend(scan::independent::boot_plugin(fs, c));
        paths
    });
    inputs.push_str(&file_stamps(fs, own));
    for c in nested {
        inputs.push_str(&file_stamps(fs, files::files_under(fs, &c.path)));
    }
    inputs
}

/// What the new cars' shared tables' cache in `dir` holds, but its log lines ([`cached_log`]).
///
/// # Errors
/// A file there does not read, or a byte range's name is not `<file>@<offset hex>`.
#[doc(hidden)]
pub fn cached(fs: &dyn Files, dir: &Path) -> R<Cached> {
    let mut out = Cached {
        staged: staged_under(fs, dir, None),
        ..Cached::default()
    };
    let packs = dir.join(BY_PACK);
    for n in 0.. {
        let Ok(pack) = fs.read_string(&packs.join(format!("{n}.{PACK_ID}"))) else {
            break;
        };
        out.staged
            .extend(staged_under(fs, &packs.join(n.to_string()), Some(pack)));
    }
    for (name, bytes) in read_files(fs, &dir.join(SERVE))? {
        let (file, offset) = name.rsplit_once('@').ok_or(Error::RangeName)?;
        let offset = u64::from_str_radix(offset, text::HEX).map_err(Error::RangeOffset)?;
        out.serve.push(Serve {
            file: file.to_owned(),
            offset,
            bytes: bytes.into(),
        });
    }
    // s21's table staged: its decoded copy too (a cache from before it was kept is made again);
    // handed to vise-vfs as a fragment, the copy the package builds its fragment over, if kept
    if out.staged.iter().any(|s| s.rel == PACKAGE_CATALOGUE) {
        out.catalogue = Some(Vec::from(fs.read(&dir.join(CATALOGUE))?));
    } else {
        out.catalogue = fs.read(&dir.join(CATALOGUE)).ok().map(Vec::from);
    }
    Ok(out)
}

/// The files cached under `dir` (none whose path starts with `.`), staged in the package of `pack`
/// (`None`: the shared one) by their path under `dir`.
fn staged_under(fs: &dyn Files, dir: &Path, pack: Option<String>) -> Vec<Staged> {
    let mut out = Vec::new();
    for f in files::files_under(fs, dir) {
        let Ok(rel) = f.strip_prefix(dir) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !rel.starts_with('.') {
            out.push(Staged {
                src: f,
                rel,
                pack: pack.clone(),
            });
        }
    }
    out
}

/// The log lines the new cars' shared tables' cache in `dir` keeps.
///
/// # Errors
/// They do not read.
#[doc(hidden)]
pub fn cached_log(fs: &dyn Files, dir: &Path) -> R<Vec<String>> {
    Ok(fs
        .read_string(&dir.join(LOG))?
        .lines()
        .map(str::to_owned)
        .collect())
}
