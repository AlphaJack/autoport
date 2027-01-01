//! The cache folder: archives unpacked and files rebuilt from the game live under it.
//!
//! A type of its own, so a function that takes it and another folder can't have the two swapped.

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
