//! An `LNcarLoader` add-on's manifest, `lncar.json`, decoded (`read/formats/lncar.rs`);
//! `write/lncar.rs` puts it over its car copy. `FORMATS.md`, "`LNcarLoader` (`lncar.json`)".

use std::fmt;
use std::path::{Path, PathBuf};

use vicerpf_core::hash::joaat;

use crate::names::LncarKey as Key;

/// The manifest's file name (any case).
pub const FILE: &str = "lncar.json";
/// The value of `audio` that keeps the stock car's sound.
const NO_AUDIO: &str = "";
/// The field of a new car's model definition that its sound ([`Lncar::audio_hash`]) goes in.
pub const AUDIO_FIELD: &str = "audioNameHash";

/// One of a car's three models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Hi,
    Mid,
    Low,
}

impl Tier {
    pub const ALL: [Self; 3] = [Self::Hi, Self::Mid, Self::Low];

    /// What the model's name adds to the car's: `<car>_hi`, `<car>_mid`, `<car>`.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Hi => "_hi",
            Self::Mid => "_mid",
            Self::Low => "",
        }
    }

    /// Its key in the manifest's models.
    #[must_use]
    pub const fn key(self) -> Key {
        match self {
            Self::Hi => Key::Hi,
            Self::Mid => Key::Mid,
            Self::Low => Key::Low,
        }
    }
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key().as_str())
    }
}

/// A model the manifest names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub tier: Tier,
    /// Its path in the car's folder, a component at a time.
    pub path: Vec<String>,
    /// Bytes of its virtual block, for a model with no `RSC8` header.
    pub virt: Option<u64>,
}

impl Model {
    /// Where it is among `files`, the files under the car's folder `dir` (its path in any case),
    /// else its path in `dir` as the manifest spells it.
    #[must_use]
    pub fn file(&self, dir: &Path, files: &[PathBuf]) -> PathBuf {
        files
            .iter()
            .find(|f| f.strip_prefix(dir).is_ok_and(|rel| self.is_at(rel)))
            .cloned()
            .unwrap_or_else(|| self.path.iter().fold(dir.to_path_buf(), |p, c| p.join(c)))
    }

    /// Whether `rel`, a path in the car's folder, is its path, any case.
    fn is_at(&self, rel: &Path) -> bool {
        let parts: Vec<String> = rel
            .iter()
            .map(|c| c.to_string_lossy().into_owned())
            .collect();
        parts.len() == self.path.len()
            && parts
                .iter()
                .zip(&self.path)
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

/// An `lncar.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lncar {
    /// The car's name, lowercase.
    pub name: String,
    /// The name players see (`displayName`, else `name`).
    pub shown: String,
    /// The stock car it is built on; `None` for a manifest laid out as an `s21car.json`.
    pub donor: Option<String>,
    /// The sound it plays (`audio`, else the stock car's name).
    pub audio: Option<String>,
    /// `enabled`; on unless `false`.
    pub enabled: bool,
    /// Its models, hi, mid, low (empty without a `donor`).
    pub models: Vec<Model>,
    /// Its `S21PTCH1` texture patches (`patches`), files of its folder (empty without a `donor`).
    pub patches: Vec<String>,
    /// The keys it sets that Autoport does not load.
    pub left_out: Vec<Key>,
}

impl Lncar {
    /// The hash the car's model definition takes as `audioNameHash`: the 32-bit name of `audio`,
    /// else of the stock car (the builder's `clone_pack_sheet`); `None` for an empty `audio`,
    /// which keeps the stock car's.
    #[must_use]
    pub fn audio_hash(&self) -> Option<u32> {
        let audio = self.audio.as_deref().or(self.donor.as_deref())?;
        (audio != NO_AUDIO).then(|| joaat(audio))
    }

    /// A log line for each key Autoport does not load, and why.
    #[must_use]
    pub fn left_out_lines(&self) -> Vec<String> {
        self.left_out
            .iter()
            .map(|k| format!("{FILE}: `{k}` left out: {}", why_left_out(*k)))
            .collect()
    }
}

/// Why Autoport does not load key `k`.
const fn why_left_out(k: Key) -> &'static str {
    match k {
        Key::Raytracing | Key::RtMode => {
            "the stock car's ray-tracing shapes as they are, of no use on another model; the game builds the car's from its model"
        }
        Key::ModelsPart | Key::ModelsDonor => {
            "a car copy's models list already names its three models"
        }
        _ => "not used",
    }
}
