//! Hazey Car Loader 2.1's own car sound in the game's audio (a `.hzsound` file), decoded.
//!
//! `s21car.json`'s `native_sound` names it; `read/formats/hzsound.rs` decodes it. FORMATS.md ->
//! "Own sound in the game's audio (hazey's `.hzsound`)".
//!
//! It holds only what the car adds to three of the game's `audio.rpf` entries: sound objects for the
//! game's objects ([`crate::audio`], `game_common.dat581.rel`), sound records for its sound list
//! ([`RECORDS`], `sounds_common.dat166.rel`), and its recordings as a change of one sound bank
//! (`.awc`). Each change names the length and FNV-1a of the game's entry it was made over, so a car
//! is tied to one game version. After hazey's builder, `source/builder/src/snd.rs` of his cars.

use crate::audio::{Key, Name, PLACE_LISTS};

/// What a `.hzsound` starts with.
pub const MAGIC: &[u8; 8] = b"HZSOUND1";
/// The game's sound list, by the path its key is the name hash of (in `audio.rpf`, beside
/// [`crate::audio::ENTRY`]).
pub const RECORDS: &str = "config/sounds_common.dat166.rel";
/// What comes before each volume of the records: the value is an `i16`, in hundredths of a
/// decibel.
pub const VOLUME_HEAD: [u8; 4] = [6, 3, 0, 4];
/// The largest bank hazey's builder gives the game, unless the game's own is larger: "a bank of
/// 1.06 MB plays, one of 1.28 MB gave a silent engine".
pub const BANK_MAX: u32 = 1_064_960;
/// The player's switch (a file in the car's folder) that turns the sound off.
pub const OFF: &str = "native-sound-off";

/// What `native_sound` names: the file, and the sound bank it changes (hex keys of an archive
/// nested in `audio.rpf` and of its entry), and the sound's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    pub path: String,
    pub archive: String,
    pub bank: String,
    pub name: String,
}

/// A game entry, as a change is made over it: its length and FNV-1a 64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stock {
    pub len: u32,
    pub fnv: u64,
}

impl Stock {
    /// What `bytes` are.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            len: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            fnv: crate::hash::fnv(bytes),
        }
    }
}

/// A car's sound: its objects, its records, its bank and where its volume is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    /// What it adds to the game's sound objects.
    pub objects: Added,
    /// What it adds to the game's sound list.
    pub records: Added,
    pub bank: Bank,
    /// The volumes of its records, as offsets in [`Sound::records`]' data, each after
    /// [`VOLUME_HEAD`].
    pub volume: Vec<u32>,
}

/// What a car adds to one audio settings file ([`crate::audio`]): objects appended to its data,
/// with their index records and places as offsets in that data, and names appended to its name
/// table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub stock: Stock,
    /// How many names the game's file has: a place of [`Added::named`] holding at least this
    /// names one of [`Added::names`].
    pub stock_names: u32,
    pub data: Vec<u8>,
    /// The index by 32-bit name, and by 64-bit name (none in a file without that index).
    pub short: Vec<Key<u32>>,
    pub long: Vec<Key<u64>>,
    pub places: [Vec<u32>; PLACE_LISTS],
    pub names: Vec<Name>,
    /// The places that hold an index of the name table.
    pub named: Vec<u32>,
}

/// The game's sound bank with the car's recordings: pieces, each new bytes or a range of the
/// game's bank, one after another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bank {
    pub stock: Stock,
    /// The new bank's size.
    pub size: u32,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    New(Vec<u8>),
    Stock { at: u32, len: u32 },
}
