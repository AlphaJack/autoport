//! `LNcarLoader`'s add-on manifest, `mods/<car>/lncar.json`, and its switch list,
//! `mods/LNcarLoader/cars.json` (github.com/cmury10/LNcarLoader 1.0.1, `src/builder/src/main.rs`).
//!
//! A manifest with `baseCar` names a stock car to build the add-on on, and the car's three models;
//! the builder clones the rest from the stock car. One without is laid out as an `s21car.json`.
//! Layout, and what Autoport makes of each key: `FORMATS.md`, "`LNcarLoader` (`lncar.json`)". Pure:
//! the caller reads the files.

use serde_json::{Map, Value};

use crate::names::LncarKey as Key;

use crate::ir::catalogue::{Rows, Set, Value as SetValue};
pub use crate::ir::lncar::FILE;
use crate::ir::lncar::{AUDIO_FIELD, Lncar, Model, Tier};

/// The switch list's file name, in [`LOADER_DIR`].
pub const SWITCHES: &str = "cars.json";
/// The loader's own folder in `mods/`.
pub const LOADER_DIR: &str = "LNcarLoader";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{FILE}: {0}", FILE = FILE)]
    Json(#[source] serde_json::Error),
    /// A key is missing or of another type.
    #[error("{FILE}: `{0}` missing or not of its type", FILE = FILE)]
    Key(Key),
    /// `name` is not a name a game file can take.
    #[error("{FILE}: name `{0}`: not a car name; letters, digits and `_` only", FILE = FILE)]
    Name(String),
    /// A model's path leaves the car's folder.
    #[error("{FILE}: model `{0}`: a file of the car's folder only", FILE = FILE)]
    Path(String),
    /// A texture patch is not a file of the car's folder.
    #[error("{FILE}: patch `{0}`: a file of the car's folder only", FILE = FILE)]
    Patch(String),
}

/// The keys of a manifest with a `baseCar` that Autoport reads but does not load.
const LEFT_OUT: [Key; 4] = [
    Key::Raytracing,
    Key::RtMode,
    Key::ModelsPart,
    Key::ModelsDonor,
];

/// The catalogue value of the add-on `car`: its sound.
#[must_use]
pub fn catalogue_sets(car: &Lncar) -> Vec<Set> {
    car.audio_hash()
        .map(|h| Set {
            rows: Rows::Model,
            field: AUDIO_FIELD.to_owned(),
            value: SetValue::Hash(h),
        })
        .into_iter()
        .collect()
}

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
    let (models, patches) = if donor.is_some() {
        let models = models(&v)?;
        let patches = patches(&v)?;
        (models, patches)
    } else {
        (Vec::new(), Vec::new())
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
        patches,
        left_out,
    })
}

/// The texture patches of `patches`, each a file of the car's folder (the builder refuses `..`,
/// `/`, `\` and `:` in one).
fn patches(v: &Value) -> Result<Vec<String>, Error> {
    let Some(list) = v.get(Key::Patches.as_str()).filter(|p| !p.is_null()) else {
        return Ok(Vec::new());
    };
    let list = list.as_array().ok_or(Error::Key(Key::Patches))?;
    list.iter()
        .map(|p| {
            let p = p.as_str().ok_or(Error::Key(Key::Patches))?;
            let inside = !p.is_empty() && !p.contains("..") && !p.contains(['/', '\\', ':']);
            if inside {
                Ok(p.to_owned())
            } else {
                Err(Error::Patch(p.to_owned()))
            }
        })
        .collect()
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

/// A pointer into a resource's virtual block: [`VIRTUAL`] above [`SECTION_SHIFT`], the offset
/// below.
const VIRTUAL: u64 = 5;
const SECTION_SHIFT: u32 = 28;
const SECTION_OFFSET: u64 = 0x0FFF_FFFF;
const POINTER: usize = size_of::<u64>();
/// Where `LNbuild`'s `inspect_zft` walks: the fragment's drawable, its shader group; the group's
/// texture dictionary (its texture array and count, the whole of it), shader array and count (to
/// its end); a shader's texture slots and info (its slot count at +1); a texture's reference,
/// and the reference's key (to its end).
const DRAWABLE: usize = 24;
const GROUP: usize = 16;
const DICTIONARY: usize = 8;
const DICT_TEXTURES: usize = 48;
const DICT_COUNT: usize = 56;
const DICT_END: usize = 60;
const SHADERS: usize = 16;
const SHADER_COUNT: usize = 24;
const SHADERS_END: usize = 26;
const SHADER_SLOTS: usize = 16;
const SHADER_INFO: usize = 32;
const INFO_SLOTS: usize = 1;
const TEXTURE_REF: usize = 48;
const REF_KEY: usize = 8;
const REF_END: usize = 16;

/// The textures of the game a model's shaders name: their 64-bit keys, each once, in order.
///
/// `block` is the model's virtual block; a texture of its own dictionary is not one (`LNbuild`'s
/// `needs`, `src/builder/src/clone.rs` `inspect_zft`). What does not read is skipped.
#[must_use]
pub fn external_textures(block: &[u8]) -> Vec<u64> {
    let ptr = |at: usize| -> Option<usize> {
        let v = crate::le::u64_at(block, at).ok()?;
        if v >> SECTION_SHIFT != VIRTUAL {
            return None;
        }
        usize::try_from(v & SECTION_OFFSET)
            .ok()
            .filter(|&off| off < block.len())
    };
    let count = |at: usize| crate::le::u16_at(block, at).map_or(0, usize::from);
    let mut keys = std::collections::BTreeSet::new();
    let Some(group) = ptr(DRAWABLE).and_then(|d| ptr(d + GROUP)) else {
        return Vec::new();
    };
    let mut own = std::collections::BTreeSet::new();
    if let Some(dict) = ptr(group + DICTIONARY).filter(|d| d + DICT_END <= block.len())
        && let Some(textures) = ptr(dict + DICT_TEXTURES)
    {
        own.extend((0..count(dict + DICT_COUNT)).filter_map(|k| ptr(textures + POINTER * k)));
    }
    let Some(shaders) = ptr(group + SHADERS).filter(|_| group + SHADERS_END <= block.len()) else {
        return Vec::new();
    };
    for s in 0..count(group + SHADER_COUNT) {
        let Some(shader) = ptr(shaders + POINTER * s) else {
            continue;
        };
        let (Some(info), Some(slots)) = (ptr(shader + SHADER_INFO), ptr(shader + SHADER_SLOTS))
        else {
            continue;
        };
        let n = block.get(info + INFO_SLOTS).map_or(0, |&b| usize::from(b));
        for k in 0..n {
            let Some(texture) = ptr(slots + POINTER * k).filter(|t| !own.contains(t)) else {
                continue;
            };
            if let Some(r) = ptr(texture + TEXTURE_REF).filter(|r| r + REF_END <= block.len())
                && let Ok(key) = crate::le::u64_at(block, r + REF_KEY)
            {
                keys.insert(key);
            }
        }
    }
    keys.into_iter().collect()
}

// A model's virtual block, for the golden packs; other crates' tests take it too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests;
