//! A `logos.pak` (`LOGOPAK1`), decoded: what Real Car Logos (robin00795/gta6-real-car-logos)
//! changes in the game's files, and how, as its installer reads it (`src/installer/src/main.rs`).
//!
//! It holds only differences from the game's own files: the stock entries it changes (models,
//! sheets, text tables), each as a diff of the stock entry, and the pictures it replaces in the
//! texture pools where they stand. Its installer builds `CARPATCH` files of them from the player's
//! game for its own loader (`carswap.dll`); `load/logos.rs` builds what VISE serves instead.
//! `FORMATS.md`, "LOGOPAK1".

use super::DataRef;
use crate::text::SHA_LEN;

/// The file's first bytes.
pub const MAGIC: &[u8] = b"LOGOPAK1";

/// A SHA-256.
pub type Sha = [u8; SHA_LEN];

/// What a `logos.pak` changes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogoPak {
    pub entries: Vec<Entry>,
    pub pictures: Vec<Pictures>,
}

/// A stock entry it changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The entry as a vicerpf mod's path names it: the archive, the nested archive's path in it
    /// and the entry's name (`levels.rpf/levels/americas/vehicles/vehicles_cars_sport.rpf/banshee_hi.zft`).
    pub path: String,
    /// Its diff (zlib) in the file: the stock entry's bytes it copies, and its own.
    pub diff: DataRef,
    /// The SHA-256 of the stock entry it is made from, decoded, and of the result.
    pub old: Sha,
    pub new: Sha,
    /// The result's virtual size, for a resource.
    pub virt: Option<u64>,
    /// The patch it is part of (`out`, the `CARPATCH` file its installer makes), for the log.
    pub patch: String,
}

/// Pictures it replaces where they stand in a game file (a texture pool), each the same length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pictures {
    /// The game file, relative to the game folder (`data/ttdb/vehicles/ttdb_vehicles.ttpf`).
    pub file: String,
    /// Its size.
    pub size: u64,
    /// The places, in the file's order.
    pub places: Vec<Place>,
    /// The new bytes of all places one after the other, each XOR the game's own bytes (zlib).
    pub data: DataRef,
    /// The patch it is, for the log.
    pub patch: String,
}

/// One place of [`Pictures`]: where, how long, and the first 8 bytes of the SHA-256 of the game's
/// bytes there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub at: u64,
    pub len: u64,
    pub mark: [u8; MARK_LEN],
}

/// The bytes of a place's mark.
pub const MARK_LEN: usize = 8;
