//! A car copy's files (vicerpf's `car copy` mod folder), by their path in it.
//!
//! And where a pack's own files go over them. `write/copies.rs` makes the copies;
//! `read/copies.rs` reads the pack's files that go over them.

use std::collections::BTreeMap;

use vicerpf_cars::newcar;

use crate::vise::changeset::{CAR_FILES, CarFile};

/// Files by their path in a folder.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The path of a new car's data file `file` (`vehicleinfo`, ...) in its `car copy` mod folder.
#[must_use]
pub fn record_path(of: CarFile<'_>) -> String {
    let CarFile { car, file } = of;
    format!("{}/{car}/{file}.zmt", newcar::METADATA)
}

/// `file` (any case) when it is one of car `car`'s models (`<car>.zft`, `_mid`, `_hi`) or its texture
/// dictionary (`<car>.ztd`, the name car copy gives the copy's textures), in lower case.
#[must_use]
pub fn own_model(of: CarFile<'_>) -> Option<String> {
    let CarFile { car, file } = of;
    let name = file.to_ascii_lowercase();
    ["", "_mid", "_hi"]
        .iter()
        .map(|m| format!("{car}{m}.zft"))
        .chain([format!("{car}.ztd")])
        .any(|n| name == n)
        .then_some(name)
}

/// Where a car copy of `car` has the data file `file` names, when the copy has it.
///
/// `<file>.zmt` as a `.bikepack` names it, `<car>_<file>.zmt` as Vehicle Forge does, any case: the
/// pack's own goes there in its place.
#[must_use]
pub fn own_record(of: CarFile<'_>, files: &Files) -> Option<String> {
    let CarFile { car, file } = of;
    let lower = file.to_ascii_lowercase();
    let stem = lower.strip_suffix(".zmt")?;
    let stem = stem
        .strip_prefix(car)
        .and_then(|s| s.strip_prefix('_'))
        .unwrap_or(stem);
    let at = record_path(CarFile { car, file: stem });
    (CAR_FILES.contains(&stem) && files.contains_key(&at)).then_some(at)
}

/// Where file `of` of a pack goes over the copy's `files`: a model of the car under `stream/`,
/// else, when `records`, in place of the copy's record it is; `None` for the pack's other files.
#[must_use]
pub fn own_at(of: CarFile<'_>, files: &Files, records: Records) -> Option<String> {
    own_model(of)
        .map(|m| format!("stream/{m}"))
        .or_else(|| own_record(of, files).filter(|_| records == Records::Own))
}

/// Whether a pack's records go over a copy's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Records {
    /// The pack's own records take the place of the copy's.
    Own,
    /// The copy's are used (PROJECT OASIS's data files are its donor's with a link cleared).
    Copy,
}
