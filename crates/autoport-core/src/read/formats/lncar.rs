//! `LNcarLoader`'s add-on manifest, `mods/<car>/lncar.json`, and its switch list,
//! `mods/LNcarLoader/cars.json` (github.com/cmury10/LNcarLoader 1.0.1, `src/builder/src/main.rs`).
//!
//! A manifest with `baseCar` names a stock car to build the add-on on, and the car's three models;
//! the builder clones the rest from the stock car. One without is laid out as an `s21car.json`.
//! Layout, and what Autoport makes of each key: `FORMATS.md`, "`LNcarLoader` (`lncar.json`)". Pure:
//! the caller reads the files.

use std::fmt;

use serde_json::{Map, Value};

use crate::names::LncarKey as Key;

pub use crate::ir::lncar::FILE;
use crate::ir::lncar::{Lncar, Model, Tier};

/// The switch list's file name, in [`LOADER_DIR`].
pub const SWITCHES: &str = "cars.json";
/// The loader's own folder in `mods/`.
pub const LOADER_DIR: &str = "LNcarLoader";

#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    /// A key is missing or of another type.
    Key(Key),
    /// `name` is not a name a game file can take.
    Name(String),
    /// A model's path leaves the car's folder.
    Path(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{FILE}: {e}"),
            Self::Key(k) => write!(f, "{FILE}: `{k}` missing or not of its type"),
            Self::Name(n) => write!(
                f,
                "{FILE}: name `{n}`: not a car name; letters, digits and `_` only"
            ),
            Self::Path(p) => write!(f, "{FILE}: model `{p}`: a file of the car's folder only"),
        }
    }
}

impl std::error::Error for Error {}

/// The keys of a manifest with a `baseCar` that Autoport reads but does not load.
const LEFT_OUT: [Key; 5] = [
    Key::Raytracing,
    Key::RtMode,
    Key::ModelsPart,
    Key::ModelsDonor,
    Key::Patches,
];

/// Reads an `lncar.json`.
///
/// # Errors
/// It is not JSON, `name` is missing or not a car name, or a model is missing or leaves the
/// car's folder.
pub fn read(json: &[u8]) -> Result<Lncar, Error> {
    let v: Value = serde_json::from_slice(json).map_err(Error::Json)?;
    let text = |k: Key| v.get(k.as_str()).and_then(Value::as_str);
    let name = text(Key::Name).ok_or(Error::Key(Key::Name))?;
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(Error::Name(name.to_owned()));
    }
    let donor = text(Key::BaseCar).map(str::to_ascii_lowercase);
    let models = match &donor {
        Some(_) => models(&v)?,
        None => Vec::new(),
    };
    let left_out = LEFT_OUT
        .into_iter()
        .filter(|k| donor.is_some() && v.get(k.as_str()).is_some_and(|x| !x.is_null()))
        .collect();
    Ok(Lncar {
        name: name.to_ascii_lowercase(),
        shown: text(Key::Shown).unwrap_or(name).to_owned(),
        donor,
        audio: text(Key::Audio).map(str::to_owned),
        enabled: v.get(Key::Enabled.as_str()).and_then(Value::as_bool) != Some(false),
        models,
        left_out,
    })
}

/// The three models of `models` (the builder's key), or of `zfts` (its README's).
fn models(v: &Value) -> Result<Vec<Model>, Error> {
    let list = [Key::Models, Key::Zfts]
        .into_iter()
        .find_map(|k| v.get(k.as_str()).and_then(Value::as_object))
        .ok_or(Error::Key(Key::Models))?;
    Tier::ALL.into_iter().map(|t| model(list, t)).collect()
}

/// Model `tier` of `list`: a path, or `{ "path", "virt" }`.
fn model(list: &Map<String, Value>, tier: Tier) -> Result<Model, Error> {
    let key = tier.key();
    let entry = list.get(key.as_str()).ok_or(Error::Key(key))?;
    let (path, virt) = match entry {
        Value::String(p) => (p.as_str(), None),
        Value::Object(o) => (
            o.get(Key::Path.as_str())
                .and_then(Value::as_str)
                .ok_or(Error::Key(Key::Path))?,
            o.get(Key::Virt.as_str()).and_then(Value::as_u64),
        ),
        _ => return Err(Error::Key(key)),
    };
    Ok(Model {
        tier,
        path: components(path)?,
        virt,
    })
}

/// `path`'s components, each a name in the car's folder.
fn components(path: &str) -> Result<Vec<String>, Error> {
    let parts: Vec<String> = path.split(['/', '\\']).map(str::to_owned).collect();
    let inside = parts
        .iter()
        .all(|p| !p.is_empty() && p != "." && p != ".." && !p.contains(':'));
    if inside {
        Ok(parts)
    } else {
        Err(Error::Path(path.to_owned()))
    }
}

/// `LNcarLoader`'s `cars.json`: the cars it loads and those it does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switches {
    enabled: Vec<String>,
    disabled: Vec<String>,
    /// A car in neither list is on (`auto_enable_new`, on unless `false`).
    others: bool,
}

impl Switches {
    /// Reads a `cars.json`.
    ///
    /// # Errors
    /// It is not JSON.
    pub fn read(json: &[u8]) -> Result<Self, Error> {
        let v: Value = serde_json::from_slice(json).map_err(Error::Json)?;
        let names = |k: Key| -> Vec<String> {
            v.get(k.as_str())
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_ascii_lowercase)
                .collect()
        };
        Ok(Self {
            enabled: names(Key::Enabled),
            disabled: names(Key::Disabled),
            others: v.get(Key::AutoEnableNew.as_str()).and_then(Value::as_bool) != Some(false),
        })
    }

    /// Whether the loader loads car `name` (the builder's `discover_cars`).
    #[must_use]
    pub fn on(&self, name: &str) -> bool {
        let has = |l: &[String]| l.iter().any(|n| n.eq_ignore_ascii_case(name));
        !has(&self.disabled) && (self.others || has(&self.enabled))
    }
}

#[cfg(test)]
mod tests;
