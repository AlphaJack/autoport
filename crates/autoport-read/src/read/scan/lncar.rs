//! `LNcarLoader`'s add-ons: `lncar.json` with `baseCar` is a car copy of that stock car with the
//! models the manifest names, built at start (`write/lncar.rs`).

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::COPY;
use super::names::lower_name;
use crate::model::{CarCopy, Component, CopySource, Pack, PackError, Refusal, Support};
use crate::read::formats::lncar::{self, Switches};
use autoport_ir::files::Files;
use autoport_ir::ir::Format;
use autoport_ir::ir::lncar::Lncar;

use autoport_ir::files;
use autoport_ir::le;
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
    // the game looks the sound up by the model's name, not `audioNameHash`: `autoport_runtime::sound`
    c.sound = car.audio.clone().filter(|a| !a.is_empty());
    c.notes.extend(car.left_out_lines());
    c.requests = model_textures(fs, dir, &car);
    if !c.requests.is_empty() {
        c.notes.push(format!(
            "models: textures of the game they name besides their own: {}; held with `.needs` beside the stock car's list",
            c.requests.len()
        ));
    }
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

/// A loose resource's header: its magic, and where its virtual block's size word is (the size
/// in all but its low 4 bits, `LNbuild`'s `inspect_zft`).
const RSC8: &[u8] = b"RSC8";
const HEADER: usize = 16;
const VIRT_WORD: usize = 8;
const VERSION_BITS: u32 = 0xF;

/// The textures of the game `car`'s models in `dir` name outside their own dictionaries, each
/// once (`LNbuild`'s `needs`; the stock car's list comes with `.like`). Only each model's virtual
/// block is read; a model that does not read names none here (the car copy then refuses it).
fn model_textures(fs: &dyn Files, dir: &Path, car: &Lncar) -> Vec<u64> {
    let own = files::files_under(fs, dir);
    let mut keys = Vec::new();
    for m in &car.models {
        let Ok(mut f) = fs.open(&m.file(dir, &own)) else {
            continue;
        };
        let mut head = vec![0u8; HEADER];
        if f.read_exact(&mut head).is_err() {
            continue;
        }
        let (mut block, virt) = if head.starts_with(RSC8) {
            let size = le::u32_at(&head, VIRT_WORD).map_or(0, |w| w & !VERSION_BITS);
            (Vec::new(), u64::from(size))
        } else {
            (head, m.virt.unwrap_or(0))
        };
        let more = virt.saturating_sub(block.len() as u64);
        if f.take(more).read_to_end(&mut block).is_err() {
            continue;
        }
        for k in lncar::external_textures(&block) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    keys
}
