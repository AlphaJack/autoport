//! `OpenSix` packages (`.o6mod`) and the vehicle packs in them (`.o6veh`): a new vehicle built on a
//! stock donor, its models made from the donor's. Layout: `FORMATS.md`, "`OpenSix` package".

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Read};
use std::mem;
use std::path::Path;

use serde_json::Value as Json;
use vicerpf_core::hash::joaat;

use crate::read::unpack;
use autoport_ir::files::Files;
use autoport_ir::game::{resource_size, with_loose_head};
use autoport_ir::ir::class_shape::{Bone, ClassShape, LampMove, WheelSize};
use autoport_ir::names::OpenSixKey as Key;

/// A package's manifest, at its root.
pub const PACKAGE: &str = "package.json";
/// A vehicle pack's manifest, at its root.
pub const MANIFEST: &str = "manifest.json";
/// The newest package format there is (`OpenSix` `Gta6ModPackageManifest.CurrentFormat`).
const FORMAT: u64 = 1;
/// The type of a package's vehicle item.
const VEHICLE: &str = "vehicle";
/// A model's entry type (`.zft`) in the game's type table, as a pack's entries give it.
const MODEL_KIND: u64 = 3;
/// The donor's model entries a pack's are made from, by suffix (`OpenSix`
/// `Gta6VehiclePort.BodySuffixes`).
const SUFFIXES: [&str; 3] = ["", "_hi", "_mid"];
/// Largest manifest read.
const MAX_JSON: u64 = 1 << 20;
/// Largest vehicle pack read, in all: `OpenSix`'s own are 20 to 60 MB.
const MAX_PACK: u64 = 1 << 30;
/// Bits of a size word: a pack's `flags` are the graphics word above the system word.
const WORD_BITS: u32 = u32::BITS;
/// What a vehicle pack sets that is left out: the shop make, the model's own wheels, paints, rim
/// and siren mounts, the driver's seat.
const LEFT_OUT: [Key; 6] = [
    Key::Make,
    Key::OwnWheels,
    Key::Paints,
    Key::Rim,
    Key::SirenMounts,
    Key::SeatMove,
];
/// The numbers of a wheel's size: radius and width.
const WHEEL_NUMBERS: usize = 2;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Zip(#[from] unpack::Error),
    #[error("{0}")]
    Read(#[source] io::Error),
    #[error("{0}")]
    Json(#[source] serde_json::Error),
    /// A package of a newer format, whose items may mean something else.
    #[error("{PACKAGE}: package format {0}; Autoport reads format {FORMAT}", PACKAGE = PACKAGE, FORMAT = FORMAT)]
    Format(u64),
    /// A package with no vehicle item: the types of its items.
    #[error("{PACKAGE}: no vehicle; its items ({}) are not loaded", .0.join(", "), PACKAGE = PACKAGE)]
    NoVehicles(Vec<String>),
    /// A zip without the manifest or the file it names.
    #[error("{0}: not in the pack")]
    Missing(String),
    /// A pack or manifest larger than any real one.
    #[error("{0}: too big")]
    TooBig(String),
    /// A name or donor that is not lower case letters, digits and `_`.
    #[error("{MANIFEST}: `{0}` is not a model name (lower case letters, digits and `_`)", MANIFEST = MANIFEST)]
    Name(String),
    /// A pack with no entries.
    #[error("{MANIFEST}: no models", MANIFEST = MANIFEST)]
    NoEntries,
    /// An entry of another kind than a model.
    #[error("{MANIFEST}: {entry} is of kind {kind}, not a model ({MODEL_KIND})", MANIFEST = MANIFEST, MODEL_KIND = MODEL_KIND)]
    Kind { entry: String, kind: u64 },
    /// An entry that is not one of the donor's models.
    #[error("{MANIFEST}: {entry} is none of the models of {donor} (`{donor}`, `_hi`, `_mid`)", MANIFEST = MANIFEST)]
    NotDonors { entry: String, donor: String },
    /// A value of `lampMoves`, `wheelSizes`, `size` or `shift` that is not numbers as `OpenSix`
    /// writes them.
    #[error("{MANIFEST}: `{0}` is not the numbers OpenSix writes", MANIFEST = MANIFEST)]
    Field(&'static str),
    /// A body not the size its flags give.
    #[error("{file}: {have} bytes, not the {size} its flags give")]
    Size {
        file: String,
        have: usize,
        size: u64,
    },
}

/// What a package holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Its vehicle packs, by their path in it.
    pub vehicles: Vec<String>,
    /// The types of its other items, which are not loaded.
    pub others: Vec<String>,
}

/// One of a vehicle pack's models.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// The suffix of the donor's model it is made from: empty, `_hi` or `_mid`.
    pub suffix: &'static str,
    /// Its file in the pack.
    pub file: String,
    /// Its two size words as the archive's index stores them: system, then graphics (the pack's
    /// `flags`, graphics in the high half).
    pub words: [u32; 2],
}

/// A vehicle pack's manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct Vehicle {
    /// The new model's name, lower case.
    pub name: String,
    /// The stock vehicle it is built on, lower case.
    pub donor: String,
    /// The name the game shows, when the pack gives one.
    pub shown: Option<String>,
    pub bodies: Vec<Body>,
    /// What it sets of the class file: lamp glow points and wheel sizes.
    pub shape: ClassShape,
    /// The keys of what the pack sets of the class file, as `manifest.json` spells them.
    pub carried: Vec<&'static str>,
    /// The keys of what the pack sets that is not loaded, as `manifest.json` spells them.
    pub left_out: Vec<&'static str>,
}

impl Vehicle {
    /// The file name of `body` as the new model's: `<name><suffix>.zft`.
    #[must_use]
    pub fn own(&self, body: &Body) -> String {
        format!("{}{}.zft", self.name, body.suffix)
    }
}

/// Where a vehicle pack is: a file, or an entry of a package.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    pub file: &'a Path,
    /// The pack's path in the package `file`; `None` when `file` is the pack.
    pub item: Option<&'a str>,
}

impl<'a> Place<'a> {
    /// The vehicle pack `file`.
    #[must_use]
    pub const fn file(file: &'a Path) -> Self {
        Self { file, item: None }
    }
}

/// The text of `key` in `object`, empty when it has none.
fn text(object: &Json, key: Key) -> &str {
    object[key.as_str()].as_str().unwrap_or_default()
}

/// Reads a package's `package.json`, as `OpenSix` `Gta6ModPackage.ReadManifest` does: a newer format
/// is refused before its items are read.
///
/// # Errors
/// Not JSON, or a newer format.
pub fn package(json: &[u8]) -> Result<Package, Error> {
    let j: Json = serde_json::from_slice(json).map_err(Error::Json)?;
    if let Some(n) = j[Key::Format.as_str()].as_u64().filter(|n| *n > FORMAT) {
        return Err(Error::Format(n));
    }
    let mut out = Package {
        vehicles: Vec::new(),
        others: Vec::new(),
    };
    for item in j[Key::Items.as_str()].as_array().into_iter().flatten() {
        let ty = text(item, Key::Type);
        match item[Key::File.as_str()].as_str() {
            Some(file) if ty.eq_ignore_ascii_case(VEHICLE) => {
                out.vehicles.push(file.replace('\\', "/"));
            }
            _ => out.others.push(ty.to_owned()),
        }
    }
    Ok(out)
}

/// `name` in lower case, when it is a model name `OpenSix` makes (`Gta6PortSource.ModelName`).
fn model_name(name: &str) -> Result<String, Error> {
    let lower = name.to_ascii_lowercase();
    let fits = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    if lower.is_empty() || !lower.chars().all(fits) {
        return Err(Error::Name(name.to_owned()));
    }
    Ok(lower)
}

/// Whether `value` sets something: not null, false, zero, empty or all zeros.
fn sets(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
        Json::String(s) => !s.is_empty(),
        Json::Array(a) => a.iter().any(sets),
        Json::Object(o) => !o.is_empty(),
    }
}

/// One entry of a pack's `entries`, checked as a model of `donor`.
fn body(e: &Json, donor: &str) -> Result<Body, Error> {
    let entry = text(e, Key::Entry).to_ascii_lowercase();
    let kind = e[Key::Kind.as_str()].as_u64().unwrap_or_default();
    if kind != MODEL_KIND {
        return Err(Error::Kind { entry, kind });
    }
    let suffix = entry
        .strip_prefix(donor)
        .and_then(|s| SUFFIXES.into_iter().find(|x| *x == s))
        .ok_or_else(|| Error::NotDonors {
            entry: entry.clone(),
            donor: donor.to_owned(),
        })?;
    let flags = e[Key::Flags.as_str()].as_u64().unwrap_or_default();
    let low = u32::try_from(flags & u64::from(u32::MAX)).unwrap_or_default();
    let high = u32::try_from(flags >> WORD_BITS).unwrap_or_default();
    Ok(Body {
        suffix,
        file: text(e, Key::File).to_owned(),
        words: [low, high],
    })
}

/// Reads a vehicle pack's `manifest.json` (`OpenSix` `Gta6VehiclePackManifest`). Its models must be
/// the donor's (`<donor>`, `_hi`, `_mid`), as `OpenSix`'s vehicle porter makes them.
///
/// # Errors
/// Not JSON, a name that is not a model's, no models, one that is not a model of the donor, or
/// lamp moves, wheel sizes, a size or a shift that are not numbers.
pub fn vehicle(json: &[u8]) -> Result<Vehicle, Error> {
    let j: Json = serde_json::from_slice(json).map_err(Error::Json)?;
    let name = model_name(text(&j, Key::Name))?;
    let donor = model_name(text(&j, Key::Donor))?;
    let entries = j[Key::Entries.as_str()]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    if entries.is_empty() {
        return Err(Error::NoEntries);
    }
    let bodies = entries
        .iter()
        .map(|e| body(e, &donor))
        .collect::<Result<Vec<_>, _>>()?;
    let left_out = LEFT_OUT
        .iter()
        .filter(|k| sets(&j[k.as_str()]))
        .map(|k| k.as_str())
        .collect();
    let shape = shape(&j)?;
    let carried = [
        (Key::LampMoves, !shape.lamps.is_empty()),
        (Key::WheelSizes, !shape.wheels.is_empty()),
        (Key::Size, shape.resized()),
        (Key::Shift, shape.shifted()),
    ]
    .into_iter()
    .filter(|(_, set)| *set)
    .map(|(k, _)| k.as_str())
    .collect();
    let shown = Some(text(&j, Key::Shown).trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(Vehicle {
        name,
        donor,
        shown,
        bodies,
        shape,
        carried,
        left_out,
    })
}

/// The `N` numbers of `value`, when it is a list of `N` numbers.
#[expect(clippy::cast_possible_truncation, reason = "OpenSix keeps f32")]
fn numbers<const N: usize>(value: &Json) -> Option<[f32; N]> {
    let a = value.as_array().filter(|a| a.len() == N)?;
    let mut out = [0.0; N];
    for (to, n) in out.iter_mut().zip(a) {
        *to = n.as_f64()? as f32;
    }
    Some(out)
}

/// The bone `name`, by its code.
fn bone(name: &str) -> Bone {
    Bone {
        name: name.to_owned(),
        code: joaat(name),
    }
}

/// The pairs of the object `key` of `j`; none when it is missing or null.
fn pairs(j: &Json, key: Key) -> Result<Vec<(&String, &Json)>, Error> {
    match &j[key.as_str()] {
        Json::Null => Ok(Vec::new()),
        Json::Object(o) => Ok(o.iter().collect()),
        _ => Err(Error::Field(key.as_str())),
    }
}

/// What a pack's manifest sets of the class file (`OpenSix` `Gta6VehiclePackManifest`): `size`,
/// `shift`, `lampMoves` (x, y, z by the donor's lamp bone) and `wheelSizes` (radius and width by
/// its wheel bone). A bone named twice, whatever its case, counts once.
#[expect(clippy::cast_possible_truncation, reason = "OpenSix keeps f32")]
fn shape(j: &Json) -> Result<ClassShape, Error> {
    let field = |key: Key| move || Error::Field(key.as_str());
    let mut s = ClassShape::default();
    // the codes of the bones read, lamps' and wheels'
    let mut lamps = BTreeSet::new();
    let mut wheels = BTreeSet::new();
    match &j[Key::Size.as_str()] {
        Json::Null => {}
        v => s.size = v.as_f64().ok_or_else(field(Key::Size))? as f32,
    }
    match &j[Key::Shift.as_str()] {
        Json::Null => {}
        v => s.shift = numbers(v).ok_or_else(field(Key::Shift))?,
    }
    for (name, v) in pairs(j, Key::LampMoves)? {
        let by = numbers(v).ok_or_else(field(Key::LampMoves))?;
        let lamp = bone(name);
        if lamps.insert(lamp.code) {
            s.lamps.push(LampMove { bone: lamp, by });
        }
    }
    for (name, v) in pairs(j, Key::WheelSizes)? {
        let [radius, width] = numbers::<WHEEL_NUMBERS>(v).ok_or_else(field(Key::WheelSizes))?;
        let wheel = bone(name);
        if wheels.insert(wheel.code) {
            s.wheels.push(WheelSize {
                bone: wheel,
                radius,
                width,
            });
        }
    }
    Ok(s)
}

/// Calls `f` with the name and a reader of each file of the zip at `place`, until it returns
/// `false`. A pack in a package is read into memory first (at most [`MAX_PACK`] bytes).
fn pack_files(
    fs: &dyn Files,
    place: Place<'_>,
    mut f: impl FnMut(&str, &mut dyn Read) -> Result<bool, Error>,
) -> Result<(), Error> {
    let mut each = |name: &str, is_dir: bool, r: &mut dyn Read| {
        if is_dir { Ok(true) } else { f(name, r) }
    };
    let Some(item) = place.item else {
        return unpack::zip_entries(fs, place.file, each);
    };
    let mut pack = None;
    unpack::zip_entries(fs, place.file, |name, is_dir, r| {
        if is_dir || name.replace('\\', "/") != item {
            return Ok(true);
        }
        pack = Some(capped(r, item, MAX_PACK)?);
        Ok::<_, Error>(false)
    })?;
    let pack = pack.ok_or_else(|| Error::Missing(item.to_owned()))?;
    unpack::zip_reader_entries(Box::new(io::Cursor::new(pack)), &mut each)
}

/// At most `max` bytes of `r`; more is an error naming `name`.
fn capped(r: &mut dyn Read, name: &str, max: u64) -> Result<Vec<u8>, Error> {
    let mut b = Vec::new();
    r.take(max.saturating_add(1))
        .read_to_end(&mut b)
        .map_err(Error::Read)?;
    if b.len() as u64 > max {
        return Err(Error::TooBig(name.to_owned()));
    }
    Ok(b)
}

/// The `package.json` of the package `file`.
///
/// # Errors
/// The zip or its manifest does not read, or the manifest is refused ([`package`]).
pub fn read_package(fs: &dyn Files, file: &Path) -> Result<Package, Error> {
    let json = one_file(fs, Place::file(file), PACKAGE)?;
    package(&json)
}

/// The file `name` of the zip at `place`.
fn one_file(fs: &dyn Files, place: Place<'_>, name: &str) -> Result<Vec<u8>, Error> {
    let mut found = None;
    pack_files(fs, place, |n, r| {
        if n != name {
            return Ok(true);
        }
        found = Some(capped(r, name, MAX_JSON)?);
        Ok(false)
    })?;
    found.ok_or_else(|| Error::Missing(name.to_owned()))
}

/// The manifest of the vehicle pack at `place`.
///
/// # Errors
/// The zip or its manifest does not read, or the manifest is refused ([`vehicle`]).
pub fn read_vehicle(fs: &dyn Files, place: Place<'_>) -> Result<Vehicle, Error> {
    let json = one_file(fs, place, MANIFEST)?;
    vehicle(&json)
}

/// The vehicle pack at `place`, and its models as loose files by their own name
/// (`<name>[_hi|_mid].zft`, [`Vehicle::own`]): each body under the `RSC8` head of its size words.
///
/// # Errors
/// The pack does not read or is refused, a body is missing, or it is not the size its flags give.
pub fn models(
    fs: &dyn Files,
    place: Place<'_>,
) -> Result<(Vehicle, BTreeMap<String, Vec<u8>>), Error> {
    let mut files = BTreeMap::new();
    let mut total = 0u64;
    pack_files(fs, place, |name, r| {
        let left = MAX_PACK.saturating_sub(total);
        let b = capped(r, name, left)?;
        total += b.len() as u64;
        files.insert(name.to_owned(), b);
        Ok(true)
    })?;
    let json = files
        .remove(MANIFEST)
        .ok_or_else(|| Error::Missing(MANIFEST.to_owned()))?;
    let v = vehicle(&json)?;
    let mut out = BTreeMap::new();
    for b in &v.bodies {
        let data = files
            .get_mut(&b.file)
            .map(mem::take)
            .ok_or_else(|| Error::Missing(b.file.clone()))?;
        let size = resource_size(b.words);
        if data.len() as u64 != size {
            return Err(Error::Size {
                file: b.file.clone(),
                have: data.len(),
                size,
            });
        }
        out.insert(v.own(b), with_loose_head(b.words, &data));
    }
    Ok((v, out))
}

#[cfg(test)]
mod tests;
