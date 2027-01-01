//! An `LNcarLoader` add-on (`lncar.json`) over the car copy of its `baseCar`: the models it names
//! over the copy's, and the sound it names as its model definition's `audioNameHash`, in its
//! `vehicleinfo` record and its catalogue row. As `LNbuild` (`src/builder/src/main.rs`) does, but
//! for what FORMATS.md -> "`LNcarLoader` (`lncar.json`)" says is left out.

use std::path::{Path, PathBuf};

use vicerpf_cars::write::{loose_resource, read_loose};

use super::{Error, Files, R};
use crate::error;
use crate::model::CarCopy;
use crate::read::formats::lncar::{self, Lncar, Model};
use crate::vise::changeset::CarFile;
use crate::write::carcopy;
use crate::write::catalogue::{self, Set, Value};

/// The model definition's field of the sound the car plays.
const AUDIO_FIELD: &str = "audioNameHash";
/// The car copy's record holding its model definition.
const VEHICLEINFO: &str = "vehicleinfo";
/// The size words of a loose resource's `RSC8` header (vicerpf-cars `loose_header`).
const SIZE_WORDS: std::ops::Range<usize> = 8..16;

/// The `lncar.json` of the folder `dir`, any case.
fn manifest_path(fs: &dyn crate::files::Files, dir: &Path) -> PathBuf {
    fs.list(dir)
        .ok()
        .into_iter()
        .flatten()
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(lncar::FILE))
        })
        .unwrap_or_else(|| dir.join(lncar::FILE))
}

/// The manifest of the add-on in `dir`.
fn manifest(fs: &dyn crate::files::Files, dir: &Path) -> R<Lncar> {
    let f = manifest_path(fs, dir);
    let bytes = fs.read(&f).map_err(error::at(&f))?;
    lncar::read(&bytes).map_err(Error::Lncar)
}

/// The catalogue value of the add-on in `dir`: its sound (none when its manifest does not read;
/// the build has refused it then).
pub(super) fn catalogue_sets(fs: &dyn crate::files::Files, dir: &Path) -> Vec<Set> {
    manifest(fs, dir)
        .ok()
        .and_then(|m| m.audio_hash())
        .map(|h| Set {
            rows: catalogue::Rows::Model,
            field: AUDIO_FIELD.to_owned(),
            value: Value::Hash(h),
        })
        .into_iter()
        .collect()
}

/// The add-on in `dir` over its car copy's `files`: its models in place of the copy's, and its
/// sound in the copy's `vehicleinfo`. What is left out goes in `log`.
pub(super) fn over_copy(
    fs: &dyn crate::files::Files,
    dir: &Path,
    copy: &CarCopy,
    files: &mut Files,
    log: &mut Vec<String>,
) -> R<()> {
    let car = manifest(fs, dir)?;
    let own = crate::files::files_under(fs, dir);
    for m in &car.models {
        let at = format!(
            "{}{}{}.zft",
            crate::names::STREAM,
            copy.name,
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
            car: &copy.name,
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
        copy.donor.as_deref().unwrap_or_default()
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
    let virt = m.virt.ok_or(Error::Lncar(lncar::Error::NoVirt(m.tier)))?;
    let words = stock
        .and_then(|s| s.get(SIZE_WORDS))
        .ok_or(Error::Lncar(lncar::Error::NoStockModel(m.tier)))?;
    loose_resource(words, body, Some(virt)).map_err(|e| {
        Error::Lncar(lncar::Error::Header {
            tier: m.tier,
            why: e.to_string(),
        })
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
