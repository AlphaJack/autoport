//! `OpenSix` packages (`.o6mod`) and the vehicle packs in them (`.o6veh`): a new vehicle built on a
//! stock donor, its models made from the donor's. Layout: `FORMATS.md`, "`OpenSix` package".

use std::collections::BTreeMap;
use std::io::{self, Read};
use std::path::Path;
use std::{fmt, mem};

use serde_json::Value as Json;

use crate::files::Files;
use crate::names::OpenSixKey as Key;
use crate::read::game::{resource_size, with_loose_head};
use crate::read::unpack;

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
/// A `size` that leaves the donor as big as it is.
const SAME_SIZE: f64 = 1.0;
/// What a vehicle pack sets that is left out: the shop make, lamp glow points, wheels, paints,
/// siren mounts, the donor resized or moved, the driver's seat.
const LEFT_OUT: [Key; 10] = [
    Key::Make,
    Key::LampMoves,
    Key::WheelSizes,
    Key::OwnWheels,
    Key::Paints,
    Key::Rim,
    Key::SirenMounts,
    Key::Size,
    Key::Shift,
    Key::SeatMove,
];

#[derive(Debug)]
pub enum Error {
    Zip(unpack::Error),
    Read(io::Error),
    Json(serde_json::Error),
    /// A package of a newer format, whose items may mean something else.
    Format(u64),
    /// A package with no vehicle item: the types of its items.
    NoVehicles(Vec<String>),
    /// A zip without the manifest or the file it names.
    Missing(String),
    /// A pack or manifest larger than any real one.
    TooBig(String),
    /// A name or donor that is not lower case letters, digits and `_`.
    Name(String),
    /// A pack with no entries.
    NoEntries,
    /// An entry of another kind than a model.
    Kind {
        entry: String,
        kind: u64,
    },
    /// An entry that is not one of the donor's models.
    NotDonors {
        entry: String,
        donor: String,
    },
    /// A body not the size its flags give.
    Size {
        file: String,
        have: usize,
        size: u64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zip(e) => write!(f, "{e}"),
            Self::Read(e) => write!(f, "{e}"),
            Self::Json(e) => write!(f, "{e}"),
            Self::Format(n) => write!(
                f,
                "{PACKAGE}: package format {n}; Autoport reads format {FORMAT}"
            ),
            Self::NoVehicles(types) => write!(
                f,
                "{PACKAGE}: no vehicle; its items ({}) are not loaded",
                types.join(", ")
            ),
            Self::Missing(name) => write!(f, "{name}: not in the pack"),
            Self::TooBig(name) => write!(f, "{name}: too big"),
            Self::Name(name) => write!(
                f,
                "{MANIFEST}: `{name}` is not a model name (lower case letters, digits and `_`)"
            ),
            Self::NoEntries => write!(f, "{MANIFEST}: no models"),
            Self::Kind { entry, kind } => write!(
                f,
                "{MANIFEST}: {entry} is of kind {kind}, not a model ({MODEL_KIND})"
            ),
            Self::NotDonors { entry, donor } => write!(
                f,
                "{MANIFEST}: {entry} is none of the models of {donor} (`{donor}`, `_hi`, `_mid`)"
            ),
            Self::Size { file, have, size } => {
                write!(f, "{file}: {have} bytes, not the {size} its flags give")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<unpack::Error> for Error {
    fn from(e: unpack::Error) -> Self {
        Self::Zip(e)
    }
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vehicle {
    /// The new model's name, lower case.
    pub name: String,
    /// The stock vehicle it is built on, lower case.
    pub donor: String,
    /// The name the game shows, when the pack gives one.
    pub shown: Option<String>,
    pub bodies: Vec<Body>,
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
/// Not JSON, a name that is not a model's, no models, or one that is not a model of the donor.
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
        .filter(|k| match k {
            Key::Size => j[k.as_str()]
                .as_f64()
                .is_some_and(|x| (x - SAME_SIZE).abs() > f64::EPSILON),
            _ => sets(&j[k.as_str()]),
        })
        .map(|k| k.as_str())
        .collect();
    let shown = Some(text(&j, Key::Shown).trim())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(Vehicle {
        name,
        donor,
        shown,
        bodies,
        left_out,
    })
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
