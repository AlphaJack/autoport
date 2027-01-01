//! `LNcarLoader`'s add-ons: `lncar.json` with `baseCar` is a car copy of that stock car with the
//! models the manifest names, built at start (`write/copies/lncar.rs`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::COPY;
use super::names::lower_name;
use crate::files::Files;
use crate::ir::Format;
use crate::model::{CarCopy, Component, CopySource, Pack, PackError, Refusal, Support};
use crate::read::formats::lncar::{self, Switches};

pub(super) use lncar::FILE;

/// The pack's `LNcarLoader/cars.json`, when it ships one that reads.
pub(super) fn switches(fs: &dyn Files, files: &[PathBuf]) -> Option<Switches> {
    let f = files.iter().find(|f| {
        lower_name(f) == lncar::SWITCHES
            && f.parent()
                .and_then(Path::file_name)
                .is_some_and(|d| d.eq_ignore_ascii_case(lncar::LOADER_DIR))
    })?;
    Switches::read(&fs.read(f).ok()?).ok()
}

/// The car of the `lncar.json` `f`; off when it or `switches` turns it off.
pub(super) fn read_lncar(fs: &dyn Files, pack: &mut Pack, f: &Path, switches: Option<&Switches>) {
    let Some(dir) = f.parent() else { return };
    let bytes = match fs.read(f) {
        Ok(b) => b,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let car = match lncar::read(&bytes) {
        Ok(car) => car,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let mut c = Component::new(Format::Lncar, dir.to_path_buf(), car.shown.clone());
    c.adds.push(car.name.clone());
    // the game looks the sound up by the model's name, not `audioNameHash`: `crate::sound`
    c.sound = car.audio.clone().filter(|a| !a.is_empty());
    c.notes.extend(car.left_out_lines());
    let on = car.enabled && switches.is_none_or(|s| s.on(&car.name));
    c.support = match car.donor.clone() {
        None => Support::Refused(Refusal::NoLncarDonor),
        Some(_) if !on => Support::Refused(Refusal::LncarOff),
        Some(donor) => {
            c.notes.push(format!("cloned from {donor}"));
            c.copy = Some(CarCopy {
                name: car.name.clone(),
                shown: car.shown.clone(),
                donor: Some(donor),
                source: CopySource::Lncar(Arc::new(car)),
            });
            Support::Planned(COPY)
        }
    };
    pack.components.push(c);
}
