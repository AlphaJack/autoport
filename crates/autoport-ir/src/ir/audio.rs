//! A pack's changes to the game's sound objects (`game_common.dat581.rel`, [`crate::audio`]).
//!
//! The objects it adds and the bytes it changes in the game's own, as `autoport_read::read::audio` reads them
//! off the whole file the pack ships, for `autoport_write::write::audio` to merge with the other packs'
//! and with the add-ons' donors' engine sounds into one file.

use crate::audio::{Name, PLACE_LISTS};

/// What one pack changes in the game's sound objects.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sounds {
    /// Its own objects, in the order of its file.
    pub objects: Vec<Object>,
    /// Bytes it changes in the game's objects, in place.
    pub edits: Vec<Edit>,
}

impl Sounds {
    /// Whether it changes nothing.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.objects.is_empty() && self.edits.is_empty()
    }
}

/// An object a pack adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Its 32-bit name, the `joaat` of the name.
    pub short: u32,
    /// Its 64-bit name, the name hash ([`crate::hash::name_hash`]).
    pub long: u64,
    /// Its bytes. The words at [`Object::named`] are set anew where it is written.
    pub bytes: Vec<u8>,
    /// Its places of each of the file's place lists, as offsets in it.
    pub places: [Vec<u32>; PLACE_LISTS],
    /// The offsets in it that name another file's object, and that name.
    pub named: Vec<NameUse>,
    /// The game's key lists (type 255) it is in, by their 32-bit name.
    pub lists: Vec<u32>,
}

/// A place of an object that names another file's object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameUse {
    /// Its offset in the object.
    pub at: u32,
    pub name: Name,
}

/// Bytes a pack changes in one of the game's objects, in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// The object, by its 32-bit name.
    pub object: u32,
    /// Their offset in it.
    pub at: u32,
    pub bytes: Vec<u8>,
}
