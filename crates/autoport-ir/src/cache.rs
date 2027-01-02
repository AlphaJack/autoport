//! The cache folder: archives unpacked and files rebuilt from the game live under it.
//!
//! A type of its own, so a function that takes it and another folder can't have the two swapped.
//!
//! What a build leaves in its folder, by name ([`s21`], [`copy`], [`shared`], [`from_game`]):
//! the writers put it there and the readers take it back, so both name it here.

use std::ops::Deref;
use std::path::{Path, PathBuf};

/// The cache folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cache<'a>(pub &'a Path);

impl Deref for Cache<'_> {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.0
    }
}

/// What the cache keeps a folder of for each input it is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// A car copy's mod and add-on files (`carcopy`).
    CarCopy,
    /// A car recipe's tables and stream parts (`car-recipes`).
    CarRecipes,
    /// Resources rebuilt from the game (`rebuilt`).
    Rebuilt,
    /// A `VRV1` recipe's chunks (`recipes`).
    Recipes,
    /// An s21 car's add-on files (`s21`).
    S21,
    /// `.ctex` textures converted to `.dgtex` (`textures`).
    Textures,
}

impl Kept {
    /// The folder of the cache they go in.
    const fn dir(self) -> &'static str {
        match self {
            Self::CarCopy => "carcopy",
            Self::CarRecipes => "car-recipes",
            Self::Rebuilt => "rebuilt",
            Self::Recipes => "recipes",
            Self::S21 => "s21",
            Self::Textures => "textures",
        }
    }
}

impl Cache<'_> {
    /// The folder the cache keeps `kept` in for the input `from` (a component's file, ...): named
    /// by the key of `from`, in hex.
    #[must_use]
    pub fn keyed(self, kept: Kept, from: &str) -> PathBuf {
        let key = crate::hash::name_hash(from);
        self.join(kept.dir()).join(format!("{key:016x}"))
    }
}

/// An s21 car's build (`write/s21cars.rs`).
pub mod s21 {
    /// The stamp of a built car's inputs, written last: a build cut short is made again.
    pub const STAMP: &str = ".inputs";
    /// The texture names a built car's new entries need, one hex key a line; its register
    /// records' names, alike.
    pub const REQUESTS: &str = ".requests";
    pub const RECORDS: &str = ".records";
}

/// A car copy's build (`write/copies.rs`).
pub mod copy {
    /// The stamp of a built copy's inputs, written last.
    pub const STAMP: &str = ".inputs";
    /// The vicerpf mod files a built folder keeps for the shared tables (a dot folder: not staged).
    pub const MOD: &str = ".mod";
    /// The folder of a built copy with its add-on files.
    pub const ADDON: &str = "addon";
    /// A built copy's own records of the vehicle catalogue (a Czft add-on's), as an `S21REG01`
    /// piece: merged into the catalogue in place of rows cloned from its donor.
    pub const PIECE: &str = ".catalogue.s21reg";
    /// The names of those records, one number a line.
    pub const RECORDS: &str = ".catalogue.records";
}

/// The new cars' shared tables (`write/shared.rs`).
pub mod shared {
    /// The stamp of their inputs.
    pub const STAMP: &str = ".inputs";
    /// The byte ranges (`<file>@<offset hex>`) and the log lines.
    pub const SERVE: &str = ".serve";
    pub const LOG: &str = ".log";
    /// The vehicle catalogue decoded, when s21 cars changed it.
    pub const CATALOGUE: &str = ".catalogue";
    /// The files of the packs' own packages: `<n>/` each (its place among the packs, by their
    /// ids' order), its pack's id in `<n>.id`.
    pub const BY_PACK: &str = ".packs";
    /// The extension of the file holding a pack's id beside its folder under [`BY_PACK`].
    pub const PACK_ID: &str = "id";
}

/// What a pack only describes, built from the game (`write/from_game.rs`).
pub mod from_game {
    /// The stamp of a build's inputs, in its folder.
    pub const STAMP: &str = ".inputs";
    /// What a car recipe left out, one line each, in its output.
    pub const LEFT_OUT: &str = ".left-out";
    /// The names of the name-only textures of a conversion, one hex key a line.
    pub const NAMES: &str = ".names";
}
