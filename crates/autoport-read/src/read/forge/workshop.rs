//! A Vehicle Workshop package: Vehicle Forge's layout with files of its own beside it.
//!
//! Written by Vehicle Workshop (joe85/vehicle-workshop): `rvr-package.ini`, `addon/` and more.
//! Its `rvr-package.ini` says `converter = rageconv`. The car is a car copy of its `template`,
//! as a Vehicle Forge package's; what Vehicle Workshop adds is read here
//! (`crates/rageconv/src/package/`, `c893f72`):
//! - `rvr-ground.txt` (`handling.rs` `create`): the car's handling values (`handling/tuning.rs`),
//!   set in the copy's handling record, as a Vehicle Forge add-on's `handlingOverrides` are
//! - `rvr-vtol.txt` (`handling.rs` `flight`): an aircraft's flight values of its two modes; the
//!   forward mode's and the landing gear's are set in the copy's records
//! - `rvr-wheels.txt` and `addon/rim_<car>.zdr`, ... (`wheels.rs`): its own wheels, staged as new
//!   drawables made like the stock wheel each names
//! - `body_lods` (`lod.rs`): a level of detail with no model of its own takes the model it names
//!
//! `FORMATS.md`, "Vehicle Workshop".

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::Value as Json;

use autoport_ir::files::Files;
use autoport_ir::hash::sha256;
use autoport_ir::ir::workshop::{self, FLYING, GEAR_RATIOS, Place, TRANSMISSION, Workshop};
use autoport_ir::ir::{ForgeEdits, HandlingField};
use autoport_ir::names::{HandlingName, LIKE, Name as _, STREAM, WorkshopKey};
use autoport_ir::text::hex_text;

/// The `converter` of a Vehicle Workshop package's `rvr-package.ini`.
const CONVERTER: &str = "rageconv";
/// The key that names it.
const CONVERTER_KEY: &str = "converter";
/// The section of `rvr-package.ini` that holds its settings.
const PACKAGE: &str = "package";
/// The folder of its models.
const ADDON: &str = "addon";
/// Its files, beside `rvr-package.ini`.
const INI: &str = "rvr-package.ini";
const GROUND: &str = "rvr-ground.txt";
const FLIGHT: &str = "rvr-vtol.txt";
/// The SHA-256 of the stock profile its flight values were read as, when they are the stock's.
const NATIVE_FLIGHT: &str = "rvr-native-handling.txt";
const WHEELS: &str = "rvr-wheels.txt";
const WRAP: &str = "rvr-wrap.bin";
const ENGINE: &str = "rvr-engine-source.bin";
/// The settings of `rvr-package.ini` the car copy takes: its name, donor and files, and those
/// that only say how Vehicle Workshop built it.
const TAKEN: [&str; 9] = [
    "name",
    "template",
    CONVERTER_KEY,
    "title_build",
    "class",
    "workshop_version",
    "handling",
    "family_handling",
    BODY_LODS,
];
/// The settings of its wrap livery (`livery.rs`), said once.
const WRAP_KEYS: [&str; 4] = [
    "selectable_wrap",
    "shop_wrap",
    "custom_wrap_layout",
    "tintable_wrap",
];
/// Which model each level of detail draws (`lod.rs` `LodMap::body`).
const BODY_LODS: &str = "body_lods";
/// The levels of detail by name and by the suffix of their model, in the order `body_lods` lists
/// them.
const LODS: [(&str, &str); 3] = [("hi", "_hi"), ("mid", "_mid"), ("base", "")];
/// The gear ratios of `rvr-ground.txt`, by their index after this.
const GEAR_RATIO: &str = "gearRatio.";
/// The parts of a vector value (`vecCentreOfMassOffset.x`), in order.
const AXES: [&str; 3] = ["x", "y", "z"];
/// The largest landing gear door angle Vehicle Workshop takes, in degrees.
const MAX_DOOR: f32 = 180.0;
/// The stock wheel files' model extension.
const WHEEL_EXT: &str = "zdr";

/// A package's `rvr-package.ini`, as text.
#[derive(Debug, Clone, Copy)]
pub struct Ini<'a>(pub &'a str);

/// Whether `ini`, an `rvr-package.ini`, is a Vehicle Workshop package's.
#[must_use]
pub fn is_workshop(ini: &str) -> bool {
    setting(Ini(ini), CONVERTER_KEY) == Some(CONVERTER)
}

/// The value of `key` in the `[package]` section of `ini`.
fn setting<'a>(ini: Ini<'a>, key: &str) -> Option<&'a str> {
    settings(ini).find(|(k, _)| *k == key).map(|(_, v)| v)
}

/// The settings of the `[package]` section of `ini`.
fn settings(ini: Ini<'_>) -> impl Iterator<Item = (&str, &str)> {
    let mut section = "";
    ini.0.lines().map(str::trim).filter_map(move |l| {
        if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s;
            return None;
        }
        let (k, v) = l.split_once('=')?;
        (section == PACKAGE).then(|| (k.trim(), v.trim()))
    })
}

/// What a package gives its car copy, and lines for the log.
#[derive(Debug, Default)]
pub struct Read {
    pub workshop: Workshop,
    pub edits: ForgeEdits,
    pub notes: Vec<String>,
}

/// The package of car `name` in `dir` (its `rvr-package.ini`: `ini`).
#[must_use]
pub fn read(fs: &dyn Files, dir: &Path, name: &str, ini: Ini<'_>) -> Read {
    let mut out = Read::default();
    out.workshop.inputs = [INI, GROUND, FLIGHT, NATIVE_FLIGHT, WHEELS]
        .iter()
        .map(|f| dir.join(f))
        .filter(|f| fs.is_file(f))
        .collect();
    lods(fs, dir, name, ini, &mut out);
    if let Ok(bytes) = fs.read(&dir.join(GROUND)) {
        ground(&bytes, &mut out);
    }
    if let Ok(bytes) = fs.read(&dir.join(FLIGHT)) {
        let native = fs.read_string(&dir.join(NATIVE_FLIGHT)).ok();
        if native.is_some_and(|n| n.trim() == hex_text(&sha256(&bytes))) {
            out.notes
                .push(format!("{FLIGHT}: the stock flight values, as they are"));
        } else {
            flight(&bytes, &mut out);
        }
    }
    if let Ok(bytes) = fs.read(&dir.join(WHEELS)) {
        wheels(fs, dir, name, &bytes, &mut out);
    }
    left_out(fs, dir, ini, &mut out.notes);
    out
}

/// What the car copy leaves out of the package: its wrap livery, its own engine sound and its
/// other catalogue edits, with why.
fn left_out(fs: &dyn Files, dir: &Path, ini: Ini<'_>, notes: &mut Vec<String>) {
    if fs.is_file(&dir.join(WRAP)) {
        notes.push(format!(
            "{WRAP}: its wrap livery left out; its texture has a key no stock model names, which vise-textures adds to no model, and its livery items are rows of the catalogue a copy does not clone"
        ));
    }
    if fs.is_file(&dir.join(ENGINE)) {
        notes.push(format!(
            "{ENGINE}: its own engine sound left out, it plays its donor's; Vehicle Workshop makes a sound bank and its sound objects from it with data of its own, which VISE serves no way to add"
        ));
    }
    let mut other: Vec<&str> = settings(ini)
        .map(|(k, _)| k)
        .filter(|k| !TAKEN.contains(k) && !WRAP_KEYS.contains(k))
        .collect();
    other.dedup();
    if !other.is_empty() {
        notes.push(format!(
            "Vehicle Workshop's own catalogue edits left out: {}",
            other.join(", ")
        ));
    }
}

/// The models of the levels of detail `body_lods` gives no model of their own: the model of the
/// level it names, under the level's name.
fn lods(fs: &dyn Files, dir: &Path, name: &str, ini: Ini<'_>, out: &mut Read) {
    let Some(value) = setting(ini, BODY_LODS) else {
        return;
    };
    let Some(map) = serde_json::from_str::<Vec<String>>(value)
        .ok()
        .and_then(|m| <[String; 3]>::try_from(m).ok())
    else {
        out.notes
            .push(format!("{BODY_LODS}: not three levels of detail, left out"));
        return;
    };
    for ((_, suffix), target) in LODS.iter().zip(&map) {
        let Some(at) = LODS.iter().position(|(n, _)| *n == target.as_str()) else {
            continue;
        };
        let (own, drawn) = (*suffix, LODS[at].1);
        let file = dir.join(ADDON).join(format!("{name}{drawn}.zft"));
        if own != drawn && map[at] == LODS[at].0 && fs.is_file(&file) {
            let place = format!("{STREAM}{name}{own}.zft");
            out.workshop.files.push((place, file));
        }
    }
}

/// The values of `rvr-ground.txt` (`bytes`): each set at its place, scaled.
fn ground(bytes: &[u8], out: &mut Read) {
    let Ok(values) = serde_json::from_slice::<BTreeMap<String, f32>>(bytes) else {
        out.notes.push(format!("{GROUND}: not read, left out"));
        return;
    };
    let hydraulics = values.contains_key(WorkshopKey::Hydraulics.as_str());
    let mut vectors: BTreeMap<HandlingName, [Option<f32>; 3]> = BTreeMap::new();
    let mut unknown = Vec::new();
    for (k, v) in &values {
        let (field, axis) = match k.split_once('.') {
            Some((f, a)) => (f, AXES.iter().position(|x| *x == a)),
            None => (k.as_str(), None),
        };
        let place = HandlingName::of(field).and_then(|n| workshop::ground(n).map(|p| (n, p)));
        match (place, axis) {
            (Some((n, _)), _) if workshop::suspension(n) && !hydraulics => {}
            (Some((n, _)), Some(i)) => vectors.entry(n).or_default()[i] = Some(*v),
            (Some((_, p)), None) => set(&mut out.edits.handling, p, vec![*v]),
            _ if k == WorkshopKey::Hydraulics.as_str() || is_gear(k) => {}
            _ => unknown.push(k.as_str()),
        }
    }
    for (n, parts) in vectors {
        let given: Vec<f32> = parts.iter().map_while(|p| *p).collect();
        if let Some(p) = workshop::ground(n).filter(|_| given.len() == parts.len()) {
            set(&mut out.edits.handling, p, given);
        } else {
            unknown.push(n.as_str());
        }
    }
    gearbox(&values, &mut out.edits.handling, &mut unknown);
    if !unknown.is_empty() {
        out.notes
            .push(format!("{GROUND}: left out: {}", unknown.join(", ")));
    }
}

/// `values` (`scale`d) at each path of `p`.
fn set(fields: &mut Vec<HandlingField>, p: Place, values: Vec<f32>) {
    let values: Vec<f32> = values.into_iter().map(|v| v * p.scale).collect();
    fields.extend(p.paths.iter().map(|path| HandlingField {
        record: p.record,
        path: (*path).to_owned(),
        values: values.clone(),
    }));
}

/// Whether `key` is one of the gearbox's.
fn is_gear(key: &str) -> bool {
    key == WorkshopKey::GearCount.as_str() || key.starts_with(GEAR_RATIO)
}

/// The gear ratios (`gearRatio.0`, reverse, to `gearRatio.<gearCount>`) of `values`, as the
/// transmission's list, when they are all there (`handling/tuning/transmission.rs`).
fn gearbox(values: &BTreeMap<String, f32>, fields: &mut Vec<HandlingField>, left: &mut Vec<&str>) {
    let Some(count) = values.get(WorkshopKey::GearCount.as_str()) else {
        return;
    };
    let ratios: Vec<f32> = (0..)
        .map_while(|i| values.get(&format!("{GEAR_RATIO}{i}")).copied())
        .collect();
    let given = values.keys().filter(|k| k.starts_with(GEAR_RATIO)).count();
    let forward = ratios
        .len()
        .checked_sub(1)
        .and_then(|n| u16::try_from(n).ok());
    if ratios.len() != given || forward.map(f32::from) != Some(*count) {
        left.push(WorkshopKey::GearCount.as_str());
        return;
    }
    fields.push(HandlingField {
        record: TRANSMISSION,
        path: GEAR_RATIOS.to_owned(),
        values: ratios,
    });
}

/// The flight values of `rvr-vtol.txt` (`bytes`): the forward mode's in the flying record, the
/// landing gear doors' in the gear record (the forward mode's first, as Vehicle Workshop).
fn flight(bytes: &[u8], out: &mut Read) {
    type Modes = BTreeMap<String, BTreeMap<String, Vec<f32>>>;
    let Ok(modes) = serde_json::from_slice::<Modes>(bytes) else {
        out.notes.push(format!("{FLIGHT}: not read, left out"));
        return;
    };
    let forward = modes.get(WorkshopKey::Flying.as_str());
    let vertical = modes.get(WorkshopKey::VerticalFlying.as_str());
    for (k, v) in forward.into_iter().flatten() {
        if let Some(path) = HandlingName::of(k).and_then(workshop::air) {
            out.edits.handling.push(HandlingField {
                record: FLYING,
                path: path.to_owned(),
                values: v.clone(),
            });
        }
    }
    // the forward mode's first
    let mut doors = BTreeMap::new();
    for (k, v) in forward.into_iter().chain(vertical).flatten() {
        if let Some(n) = HandlingName::of(k).filter(|n| workshop::gear_door(*n).is_some()) {
            doors.entry(n).or_insert_with(|| v.clone());
        }
    }
    for (n, v) in doors {
        if let (Some(p), [deg]) = (workshop::gear_door(n), v.as_slice())
            && deg.abs() <= MAX_DOOR
        {
            set(&mut out.edits.handling, p, vec![*deg]);
        }
    }
    if vertical.is_some() {
        out.notes.push(format!(
            "{FLIGHT}: its vertical flight mode left out; Vehicle Workshop gives the copy a stock aircraft's vertical flight record, which a copy's handling row has no way to take"
        ));
    }
}

/// Its own wheels (`rvr-wheels.txt`, `bytes`): each part's models of `addon/` that the file lists
/// with their SHA-256, staged as new drawables made like the stock wheel the part names.
fn wheels(fs: &dyn Files, dir: &Path, name: &str, bytes: &[u8], out: &mut Read) {
    let Ok(manifest) = serde_json::from_slice::<Json>(bytes) else {
        out.notes.push(format!("{WHEELS}: not read, left out"));
        return;
    };
    let resources = manifest.get(WorkshopKey::Resources.as_str());
    let hashes = manifest.get(WorkshopKey::Hashes.as_str());
    let mut staged = 0;
    for stem in [
        format!("rim_{name}"),
        format!("tyre_{name}"),
        format!("rim_{name}_rear"),
        format!("tyre_{name}_rear"),
    ] {
        let Some(part) = resources.and_then(|r| r.get(&stem)) else {
            continue;
        };
        let Some(like) = part
            .get(WorkshopKey::Reference.as_str())
            .and_then(Json::as_str)
        else {
            continue;
        };
        for suffix in wheel_lods(part) {
            let file = format!("{stem}{suffix}.{WHEEL_EXT}");
            let path = dir.join(ADDON).join(&file);
            let want = hashes.and_then(|h| h.get(&file)).and_then(Json::as_str);
            let same = fs
                .read(&path)
                .is_ok_and(|b| want == Some(hex_text(&sha256(&b)).as_str()));
            if !same {
                out.notes.push(format!(
                    "{ADDON}/{file}: missing, or not the file {WHEELS} lists, left out"
                ));
                continue;
            }
            let place = format!("{STREAM}{file}");
            out.workshop
                .texts
                .push((format!("{place}{LIKE}"), format!("{like}\n")));
            out.workshop.files.push((place, path));
            staged += 1;
        }
    }
    if staged > 0 {
        out.notes.push(format!(
            "its own wheels: {staged} drawable(s) staged, each made like the stock wheel it names; the car wears its donor's wheels, as the wheel parts and their choices are rows of the catalogue a copy does not clone"
        ));
    }
}

/// The suffixes of the models of a wheel part (`lod.rs` `LodMap::wheel`): those its `lods` name
/// and that draw themselves, every level's without.
fn wheel_lods(part: &Json) -> Vec<&'static str> {
    let Some(map) = part
        .get(WorkshopKey::Lods.as_str())
        .and_then(Json::as_array)
    else {
        return LODS.iter().map(|(_, s)| *s).collect();
    };
    let names: Vec<Option<&str>> = map.iter().map(Json::as_str).collect();
    LODS.iter()
        .enumerate()
        .filter(|(i, (n, _))| names.get(*i).copied().flatten() == Some(*n))
        .map(|(_, (_, s))| *s)
        .collect()
}

#[cfg(test)]
mod tests;
