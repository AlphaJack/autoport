//! The files of the mods the copies are built from: a mod folder or `modifs.zip`, a pack's models
//! with their records, a Czft add-on's rows, a build recipe, an installer's `liste.txt`.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::Path;

use vicerpf_cars::newcar;

use super::{Error, Files, PIECE, R, RECORDS};
use crate::error;
use crate::files::Op;
use crate::ir::Format;
use crate::model::{CarCopy, Component, CopySource};
use crate::read::formats::mvp1;
use crate::read::formats::opensix_pack::{self, Place};
use crate::read::formats::vicerpf;
use crate::read::register::Renaming;
use crate::vise::changeset::{CAR_FILES, CarFile};
use crate::write::bikepack;
use crate::write::carcopy::{self, Game, Keyed};
use crate::write::czft;
use crate::write::multivia;
use crate::write::oasis;
use crate::write::s21build::psin_diff::Against;
use crate::{read::unpack, write::s21cars};

/// Largest `modifs.zip` entry read.
const MAX_ENTRY: u64 = 256 << 20;

/// `files` written under `root`, by their path in it.
pub(super) fn write_files<'a>(root: &'a Path, files: &'a Files) -> impl Iterator<Item = Op> + 'a {
    files.iter().map(|(rel, bytes)| Op::Write {
        at: root.join(rel),
        bytes: bytes.clone().into(),
    })
}

pub(super) fn read_files(
    fs: &dyn crate::files::Files,
    root: &Path,
) -> R<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for f in crate::files::files_under(fs, root) {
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
pub(super) fn folder_files(
    fs: &dyn crate::files::Files,
    dir: &Path,
) -> R<BTreeMap<String, Vec<u8>>> {
    Ok(read_files(fs, dir)?
        .into_iter()
        .filter(|(rel, _)| !rel.split('/').any(|p| p.starts_with('.')))
        .collect())
}

/// A vicerpf mod with no new car but entries of the game's archives: put in the game's tables
/// with the car copies.
pub(super) fn no_car_mod(c: &Component) -> bool {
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
pub(super) fn mod_files(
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
    match &copy.source {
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
            for f in crate::files::files_under(game.files(), dir) {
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
                let edits = crate::read::forge::edits(&m).map_err(Error::Forge)?;
                crate::write::forge::apply(&mut files, &edits).map_err(Error::ForgeEdits)?;
            }
            if c.format == Format::CzftAddon {
                log.extend(czft_rows(game, &mut files, &c.path, copy)?);
            }
            Ok(files)
        }
        CopySource::ZipModels => {
            let files = made(game)?;
            zip_files(game.files(), c, copy, files)
        }
        CopySource::Recipe => recipe_files(game, &c.path, copy),
        CopySource::OpenSix(item) => {
            let files = made(game)?;
            let place = Place {
                file: &c.path,
                item: item.as_deref(),
            };
            opensix_files(game.files(), place, files)
        }
        CopySource::Lncar => {
            let mut files = made(game)?;
            super::lncar::over_copy(game.files(), &c.path, copy, &mut files, log)?;
            Ok(files)
        }
        CopySource::Liste => {
            let copied = made(game)?;
            liste_files(game, &c.path, &copied)
        }
    }
}

/// An `OpenSix` vehicle pack's models (at `place`) over the copy's `files`.
fn opensix_files(fs: &dyn crate::files::Files, place: Place<'_>, mut files: Files) -> R<Files> {
    let (_, models) = opensix_pack::models(fs, place).map_err(Error::OpenSix)?;
    files.extend(models.into_iter().map(|(m, b)| (format!("stream/{m}"), b)));
    Ok(files)
}

/// A Czft add-on's own handling row and class items, from the installer's tables next to its
/// folder `dir`, over those of its copy `copy`.
fn czft_rows(game: &mut Game, files: &mut Files, dir: &Path, copy: &CarCopy) -> R<Vec<String>> {
    let car = copy.name.as_str();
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
        let own = czft::catalogue(catalogues, czft::CATALOGUE).map_err(Error::Czft)?;
        log.extend(own.log);
        if let Some(p) = own.piece {
            files.insert(PIECE.to_owned(), p.encode());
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
        let names = Renaming {
            donor: copy.donor.as_deref().unwrap_or_default(),
            name: car,
        };
        log.extend(czft::class(files, &pack, names).map_err(Error::Czft)?);
    }
    Ok(log)
}

/// `file` (any case) when it is one of car `car`'s models (`<car>.zft`, `_mid`, `_hi`) or its texture
/// dictionary (`<car>.ztd`, the name car copy gives the copy's textures), in lower case.
pub(super) fn own_model(of: CarFile<'_>) -> Option<String> {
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
    // the game's entries it builds from as they are, as vicerpf's `extract` writes them: their
    // decoded bytes, with no loose header
    for part in &recipe.stock {
        let (a, e) = game.keyed(
            Keyed {
                file: &part.file,
                archive: part.archive,
                key: part.key,
            },
            None,
        )?;
        sources.insert(part.path.clone(), game.archives().read_entry(a, &e)?);
    }
    let decoded = mvp1::decode(&bytes)?;
    let mut files = multivia::build(&decoded, &sources).map_err(Error::Multivia)?;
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
                    .ok_or_else(|| Error::NotGameBytes(l.path.clone()))?;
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
