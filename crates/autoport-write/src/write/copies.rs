//! New cars' vicerpf mod files and add-on files, made over vicerpf's `car copy` (`carcopy.rs`).
//!
//! A copy's files by its source: `car copy` of its donor with the pack's own models and records
//! put over it (read by `read/copies.rs`), a `.bikepack`'s handling and shape, a Czft add-on's own
//! records and rows, an `MVP1` recipe built, an installer's `liste.txt` made over the copy; then
//! its add-on files, and the built folder that keeps them all. `load/copies.rs` runs them.
//! FORMATS.md -> "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::path::Path;

use vicerpf_cars::newcar;

use crate::write::bikepack;
use crate::write::carcopy::{self, Game, Keyed};
use crate::write::class_shape;
use crate::write::czft;
use crate::write::multivia;
use crate::write::s21build::psin_diff::Against;
use crate::write::s21cars;
use crate::write::shared::write_files;
use autoport_ir::error::FileError;
use autoport_ir::files::Op;
use autoport_ir::game;
use autoport_ir::ir::Renaming;
use autoport_ir::ir::class_shape::ClassShape;
use autoport_ir::ir::installer::{Installer, Make, Patch, Piece};
use autoport_ir::ir::recipe::Build;

use autoport_ir::cache::copy::ADDON;
use autoport_ir::cache::copy::MOD;
use autoport_ir::cache::copy::PIECE;
use autoport_ir::cache::copy::RECORDS;
use autoport_ir::cache::copy::STAMP;
use autoport_ir::ir::copy::Files;
use autoport_ir::names::CZFT_CATALOGUE;

pub type R<T> = Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Car(#[from] carcopy::Error),
    #[error("{0}")]
    Archives(#[from] game::Error),
    #[error("{0}")]
    S21(#[from] s21cars::Error),
    #[error("{0}")]
    Bikepack(#[source] bikepack::Error),
    #[error("{0}")]
    Czft(#[source] czft::Error),
    #[error("{0}")]
    Multivia(#[source] multivia::Error),
    #[error("{0}")]
    ClassShape(#[source] class_shape::Error),
    #[error("{0}")]
    File(#[from] FileError),
    /// A `liste.txt` diff reaches outside its source.
    #[error("a diff reaches outside its source")]
    Diff,
    /// `car copy` did not make a file the list names.
    #[error("{0}: car copy did not make it")]
    NotMade(String),
    /// `car copy` made other bytes than the list's diff is for.
    #[error("{0}: car copy made other bytes")]
    OtherBytes(String),
    /// Neither form of the game's entry is the one the list's diff is for.
    #[error("{0}: not the game's bytes the diff is for")]
    NotGameBytes(String),
    /// A file made is not the one the list names.
    #[error("{0}: made other bytes than the pack lists")]
    NotListed(String),
}

/// A new car a copy makes: its name, and the name it is shown by.
#[derive(Debug, Clone, Copy)]
pub struct NewCar<'a> {
    pub name: &'a str,
    pub shown: &'a str,
}

/// `car copy` of `donor` to `car`: the copy's files.
///
/// # Errors
/// The donor can't be copied.
pub fn made(game: &mut Game, donor: &str, car: NewCar<'_>) -> R<Files> {
    let names = Renaming {
        donor,
        name: car.name,
    };
    Ok(carcopy::copy(game, names, Some(car.shown))?.files)
}

/// A zipped bike pack's own files (`own`, by where they go) and its manifest's handling and shape,
/// over the copy `car`'s `files`.
///
/// # Errors
/// The manifest's handling or shape does not go in.
pub fn over_bikepack(files: &mut Files, own: Files, manifest: Option<&[u8]>, car: &str) -> R<()> {
    files.extend(own);
    if let Some(m) = manifest {
        bikepack::handling(files, m).map_err(Error::Bikepack)?;
        bikepack::shape(files, car, m).map_err(Error::Bikepack)?;
    }
    Ok(())
}

/// An `OpenSix` vehicle pack's `models` over the copy's `files`, and its lamp glow points and
/// wheel sizes (`shape`) in the class file of the copy of `car`.
///
/// # Errors
/// The copy's class file does not take them.
pub fn over_opensix(
    files: &mut Files,
    models: Vec<(String, Vec<u8>)>,
    shape: &ClassShape,
    car: &str,
) -> R<()> {
    files.extend(models);
    class_shape::apply(files, car, shape).map_err(Error::ClassShape)
}

/// A Czft add-on's own catalogue records, from the installer's table `pack` over the game's, into
/// the copy's `files` as an `S21REG01` piece ([`PIECE`]) with their names ([`RECORDS`]); what is
/// left out, for the log.
///
/// # Errors
/// The game's register does not read, or the table is not the game's with records added.
pub fn czft_records(game: &mut Game, files: &mut Files, pack: &[u8]) -> R<Vec<String>> {
    let stock = s21cars::stock_register(game)?;
    let catalogues = Against {
        stock: &stock,
        pack,
    };
    let own = czft::catalogue(catalogues, CZFT_CATALOGUE).map_err(Error::Czft)?;
    if let Some(p) = own.piece {
        files.insert(PIECE.to_owned(), p.encode());
        let names: Vec<String> = own.names.iter().map(u32::to_string).collect();
        files.insert(RECORDS.to_owned(), names.join("\n").into_bytes());
    }
    Ok(own.log)
}

/// A Czft add-on's own handling row, from the installer's table `pack` over the game's, into the
/// copy `car`'s `files`; what it did, for the log.
///
/// # Errors
/// The game's handling list does not read, or the table is not it with rows changed.
pub fn czft_handling(game: &mut Game, files: &mut Files, pack: &[u8], car: &str) -> R<Vec<String>> {
    let (_, stock) = game.stock_forms(newcar::HANDLING)?;
    let table = Against {
        stock: &stock,
        pack,
    };
    czft::handling(files, table, car).map_err(Error::Czft)
}

/// A Czft add-on's own class items, from the installer's table `pack`, into the copy's `files`;
/// what it did, for the log.
///
/// # Errors
/// The table does not read.
pub fn czft_class(files: &mut Files, pack: &[u8], names: Renaming<'_>) -> R<Vec<String>> {
    czft::class(files, pack, names).map_err(Error::Czft)
}

/// An `MVP1` recipe's files (`recipe`, decoded when scanned), built from `car copy` of each of
/// its donors to `car`, but for the manifest (the car is named by the copy).
///
/// # Errors
/// A donor can't be copied, a stock part is not in the game, or the recipe does not build.
pub fn recipe_files(game: &mut Game, recipe: &Build, car: NewCar<'_>) -> R<Files> {
    let mut sources = Files::new();
    for donor in &recipe.donors {
        let files = made(game, donor, car)?;
        sources.extend(files.into_iter().map(|(p, b)| (format!("{donor}/{p}"), b)));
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
    let mut files = multivia::build(&recipe.recipe, &sources).map_err(Error::Multivia)?;
    files.remove(multivia::MANIFEST);
    Ok(files)
}

/// An installer's files, decoded from `liste.txt` of `modifs.zip`, over `car copy`'s.
///
/// # Errors
/// A file the list names is not made, or other bytes than it lists.
pub fn liste_files(game: &mut Game, installer: &Installer, copied: &Files) -> R<Files> {
    let mut out = BTreeMap::new();
    for l in &installer.files {
        let of_copy = || {
            copied
                .get(&l.path)
                .ok_or_else(|| Error::NotMade(l.path.clone()))
        };
        let made = match &l.make {
            Make::New(b) => b.clone(),
            Make::Copied => of_copy()?.clone(),
            Make::CopiedDiff(p) => {
                let src = of_copy()?;
                if multivia::sha(src) != p.source {
                    return Err(Error::OtherBytes(l.path.clone()));
                }
                patched(src, p, l.size)?
            }
            Make::StockDiff(p) => {
                let forms = game.stock_forms(&l.path)?;
                let src = <[Vec<u8>; 2]>::from(forms)
                    .into_iter()
                    .find(|s| multivia::sha(s) == p.source)
                    .ok_or_else(|| Error::NotGameBytes(l.path.clone()))?;
                patched(&src, p, l.size)?
            }
        };
        if multivia::sha(&made) != l.sha256 {
            return Err(Error::NotListed(l.path.clone()));
        }
        out.insert(l.path.clone(), made);
    }
    Ok(out)
}

/// `size` bytes made of `src` by the diff `p`.
fn patched(src: &[u8], p: &Patch, size: usize) -> R<Vec<u8>> {
    let mut out = Vec::with_capacity(size);
    for piece in &p.pieces {
        match piece {
            Piece::Own(b) => out.extend_from_slice(b),
            Piece::Source { at, len } => {
                out.extend_from_slice(src.get(*at..*at + *len).ok_or(Error::Diff)?);
            }
        }
    }
    Ok(out)
}

/// A copy's add-on files ([`carcopy::addons`]), with a `.like` beside each of its models naming the
/// donor's model it was copied from ([`carcopy::likes`]) when it has a donor (`names`).
///
/// # Errors
/// An add-on file can't be made.
pub fn addons_of(game: &mut Game, files: &Files, names: Option<Renaming<'_>>) -> R<Files> {
    let mut addons = carcopy::addons(game, files)?;
    if let Some(names) = names {
        let likes = carcopy::likes(names, &addons);
        addons.extend(likes);
    }
    Ok(addons)
}

/// The files of a built copy.
#[derive(Debug)]
pub struct Built<'a> {
    /// Its vicerpf mod files.
    pub files: &'a Files,
    /// Its add-on files.
    pub addons: &'a Files,
    /// Its own catalogue piece and records' names ([`PIECE`], [`RECORDS`]), if any.
    pub own: &'a [Option<Vec<u8>>; 2],
    /// The stamp of its inputs.
    pub inputs: &'a str,
}

/// A built copy into `out`, in place of what was there: its mod files, add-on files, own
/// catalogue records, and the stamp of its inputs last.
#[must_use]
pub fn built(out: &Path, b: &Built<'_>) -> Vec<Op> {
    let (mods, adds) = (out.join(MOD), out.join(ADDON));
    let mut ops = vec![Op::Remove(out.to_path_buf())];
    ops.extend(write_files(&mods, b.files));
    ops.extend(write_files(&adds, b.addons));
    for (name, own) in [PIECE, RECORDS].iter().zip(b.own) {
        if let Some(own) = own {
            ops.push(Op::Write {
                at: out.join(name),
                bytes: own.clone().into(),
            });
        }
    }
    ops.push(Op::Write {
        at: out.join(STAMP),
        bytes: bytes::Bytes::copy_from_slice(b.inputs.as_bytes()),
    });
    ops
}
