//! `OpenSix` packages (`.o6mod`) and vehicle packs (`.o6veh`): each vehicle a car copy of its donor
//! with the pack's models over it.

use std::path::Path;

use super::names::lower_name;
use crate::model::{CarCopy, Component, CopySource, Pack, PackError, Support};
use crate::read::formats::opensix_pack::{self, Place};
use autoport_ir::files::Files;
use autoport_ir::ir::Format;

/// A package: a component for each vehicle pack in it, the types of its other items in the
/// first's notes. One of a newer format, or with no vehicle, is refused.
pub(super) fn read_package(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let p = match opensix_pack::read_package(fs, f) {
        Ok(p) => p,
        Err(e @ opensix_pack::Error::Format(_)) => return refuse(pack, f, e),
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    if p.vehicles.is_empty() {
        return refuse(pack, f, opensix_pack::Error::NoVehicles(p.others));
    }
    let first = pack.components.len();
    for item in &p.vehicles {
        let place = Place {
            file: f,
            item: Some(item.as_str()),
        };
        read_vehicle(fs, pack, place);
    }
    if !p.others.is_empty()
        && let Some(c) = pack.components.get_mut(first)
    {
        c.notes.push(format!(
            "not loaded: the package's other items ({})",
            p.others.join(", ")
        ));
    }
}

/// `f` as a component of the pack that is not loaded, and why.
fn refuse(pack: &mut Pack, f: &Path, e: opensix_pack::Error) {
    let mut c = Component::new(Format::OpenSixVehicle, f.to_path_buf(), lower_name(f));
    c.support = Support::Refused(e.into());
    pack.components.push(c);
}

/// A vehicle pack, alone or in a package: a car copy of its donor, the pack's models over the
/// copy's. One that is not a model of its donor's is refused.
pub(super) fn read_vehicle(fs: &dyn Files, pack: &mut Pack, place: Place<'_>) {
    let v = match opensix_pack::read_vehicle(fs, place) {
        Ok(v) => v,
        Err(e) => return refuse(pack, place.file, e),
    };
    let shown = v.shown.clone().unwrap_or_else(|| v.name.clone());
    let mut c = Component::new(
        Format::OpenSixVehicle,
        place.file.to_path_buf(),
        shown.as_str(),
    );
    c.adds.push(v.name.clone());
    c.notes.push(format!(
        "cloned from {}: the pack's {} models over the copy's",
        v.donor,
        v.bodies.len()
    ));
    if !v.carried.is_empty() {
        c.notes.push(format!(
            "in the copy's class file: what the pack sets in {} ({})",
            opensix_pack::MANIFEST,
            v.carried.join(", ")
        ));
    }
    if !v.left_out.is_empty() {
        c.notes.push(format!(
            "left out: what the pack sets in {} ({})",
            opensix_pack::MANIFEST,
            v.left_out.join(", ")
        ));
    }
    c.copy = Some(CarCopy {
        name: v.name,
        shown,
        donor: Some(v.donor),
        source: CopySource::OpenSix(place.item.map(str::to_owned)),
    });
    c.support = Support::Planned(super::COPY);
    pack.components.push(c);
}
