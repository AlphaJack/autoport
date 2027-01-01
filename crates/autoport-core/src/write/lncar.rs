//! An `LNcarLoader` add-on (`lncar.json`) over the car copy of its `baseCar`.
//!
//! The models it names go over the copy's, and the sound it names is its model definition's
//! `audioNameHash`, in its `vehicleinfo` record and its catalogue row. As `LNbuild`
//! (`src/builder/src/main.rs`) does, but for what FORMATS.md -> "`LNcarLoader` (`lncar.json`)" says
//! is left out.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use vicerpf_cars::write::{loose_resource, read_loose};

use crate::error::{self, FileError};
use crate::ir::lncar::{FILE, Lncar, Model, Tier};
use crate::vise::changeset::CarFile;
use crate::write::carcopy;
use crate::write::catalogue::{self, Set, Value};

/// The model definition's field of the sound the car plays.
const AUDIO_FIELD: &str = "audioNameHash";
/// The car copy's record holding its model definition.
const VEHICLEINFO: &str = "vehicleinfo";
/// The size words of a loose resource's `RSC8` header (vicerpf-cars `loose_header`).
const SIZE_WORDS: std::ops::Range<usize> = 8..16;

/// The car copy's files, by path.
type Files = BTreeMap<String, Vec<u8>>;

type R<T> = Result<T, Error>;

/// Why a model of the manifest can't go over the copy's.
#[derive(Debug)]
pub enum Error {
    /// A model with no `RSC8` header and no `virt` to make one.
    NoVirt(Tier),
    /// The car copy has no model of this tier to take the header of.
    NoStockModel(Tier),
    /// The model does not fit the header made for it.
    Header { tier: Tier, why: String },
    /// A model of the add-on does not read.
    File(FileError),
    /// The sound does not go in the model definition.
    Catalogue(catalogue::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoVirt(t) => write!(
                f,
                "{FILE}: model `{t}`: no RSC8 header and no `virt`; the loader needs one of them"
            ),
            Self::NoStockModel(t) => {
                write!(
                    f,
                    "model `{t}`: the car copy has none to take the header of"
                )
            }
            Self::Header { tier, why } => write!(f, "model `{tier}`: {why}"),
            Self::File(e) => write!(f, "{e}"),
            Self::Catalogue(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<FileError> for Error {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

/// The catalogue value of the add-on `car`: its sound.
#[must_use]
pub fn catalogue_sets(car: &Lncar) -> Vec<Set> {
    car.audio_hash()
        .map(|h| Set {
            rows: catalogue::Rows::Model,
            field: AUDIO_FIELD.to_owned(),
            value: Value::Hash(h),
        })
        .into_iter()
        .collect()
}

/// The add-on `car` in `dir` over its car copy's `files`: its models in place of the copy's, and
/// its sound in the copy's `vehicleinfo`. What is left out goes in `log`.
///
/// # Errors
/// A model does not read or takes no header, or the sound does not go in the model definition.
pub fn over_copy(
    fs: &dyn crate::files::Files,
    dir: &Path,
    car: &Lncar,
    files: &mut Files,
    log: &mut Vec<String>,
) -> R<()> {
    let own = crate::files::files_under(fs, dir);
    for m in &car.models {
        let at = format!(
            "{}{}{}.zft",
            crate::names::STREAM,
            car.name,
            m.tier.suffix()
        );
        let path = own
            .iter()
            .find(|f| f.strip_prefix(dir).is_ok_and(|rel| same_path(rel, &m.path)))
            .cloned()
            .unwrap_or_else(|| m.path.iter().fold(dir.to_path_buf(), |p, c| p.join(c)));
        let bytes = fs.read(&path).map_err(error::at(&path))?;
        let model = if read_loose(&bytes).is_ok() {
            Vec::from(bytes)
        } else {
            headed(files.get(&at).map(Vec::as_slice), m, &bytes)?
        };
        files.insert(at, model);
    }
    if let Some(h) = car.audio_hash() {
        let at = carcopy::record_path(CarFile {
            car: &car.name,
            file: VEHICLEINFO,
        });
        let set = files.get_mut(&at).map(|r| set_audio(r, h)).transpose()?;
        if set.unwrap_or(0) == 0 {
            log.push(format!(
                "{VEHICLEINFO}: no model definition to set the sound in; the catalogue's has it"
            ));
        }
    }
    log.extend(car.left_out_lines());
    log.push(format!(
        "models: the textures they name are looked up in {}'s list only (`.like`)",
        car.donor.as_deref().unwrap_or_default()
    ));
    Ok(())
}

/// Whether `rel`, a path in the car's folder, is `path`, any case.
fn same_path(rel: &Path, path: &[String]) -> bool {
    let parts: Vec<String> = rel
        .iter()
        .map(|c| c.to_string_lossy().into_owned())
        .collect();
    parts.len() == path.len()
        && parts
            .iter()
            .zip(path)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// A model with no `RSC8` header, `body`, under one made from the copy's model of its tier
/// (`stock`) with its own sizes: its `virt` and the rest.
fn headed(stock: Option<&[u8]>, m: &Model, body: &[u8]) -> R<Vec<u8>> {
    let virt = m.virt.ok_or(Error::NoVirt(m.tier))?;
    let words = stock
        .and_then(|s| s.get(SIZE_WORDS))
        .ok_or(Error::NoStockModel(m.tier))?;
    loose_resource(words, body, Some(virt)).map_err(|e| Error::Header {
        tier: m.tier,
        why: e.to_string(),
    })
}

/// `hash` as the `audioNameHash` of the model definitions in `record`, a loose resource. The
/// number set.
fn set_audio(record: &mut [u8], hash: u32) -> R<usize> {
    let body = read_loose(record).map_or(record.len(), |(_, b)| b.len());
    let head = record.len() - body;
    catalogue::set_model_hash(&mut record[head..], AUDIO_FIELD, hash).map_err(Error::Catalogue)
}

#[cfg(test)]
mod tests;
