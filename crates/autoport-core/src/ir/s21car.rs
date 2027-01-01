//! An s21carloader car's `s21car.json`, decoded (`read/formats/s21.rs`): its grafts (new archive
//! entries cloned `like` a stock one) and its parts of the shared lists. FORMATS.md -> "s21carloader
//! car".

use crate::names::PartKind;

/// The resource type of a model (`.zft`).
pub const MODEL_TYPE: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Car {
    pub name: String,
    pub grafts: Vec<Graft>,
    pub parts: Vec<Part>,
    /// The kinds of the parts s21 does not know, as the file spells them: left out.
    pub unknown_parts: Vec<String>,
    pub register: Option<String>,
    /// `S21PTCH1` texture patches (file names).
    pub patches: Vec<String>,
    /// Whether the car goes on the game's car list (`vehiclecontent`): hazey's cars say
    /// `"content": false`, having no sheets of their own there (hazeybuild `main.rs`).
    pub content: bool,
    /// `"live_dials"`: zVipeer's `0-zvipeer-cars.dll` puts the car on the game's list of live
    /// dials (`data/dials`) at start, its donor's row under the car's model key, as a shared graft
    /// of its own; Autoport adds the same row (`write/valet.rs`).
    pub live_dials: bool,
    /// The stock car whose engine sound it takes (`crate::sound`): `"sound"` (hazey's cars, for
    /// `hazeyloader.dll`) or `"audio"` (`LNcarLoader`'s `LNbuild`).
    pub sound: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graft {
    pub file: String,
    pub archive: Option<String>,
    pub name: String,
    /// Resource type; absent for an entry that replaces one already in the archive.
    pub ty: Option<u32>,
    pub like: Option<String>,
    pub path: String,
    /// For an `S21DIFF1` file: the entry it changes, when not the one in `like`.
    pub from: Option<String>,
    pub from_archive: Option<String>,
    /// Bytes of a resource's virtual block (0: not a resource).
    pub virt: u64,
    /// Names (64-bit keys, hex) of textures the entry needs besides its donor's.
    pub needs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kind: PartKind,
    pub path: String,
}
