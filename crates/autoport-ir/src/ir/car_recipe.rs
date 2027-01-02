//! A car's build recipe, `installer/car.json`, decoded.
//!
//! The tables and stream parts its installer builds from the player's own game
//! (`read/formats/car_json.rs`), and what a build reads for them (`read/from_game.rs`);
//! `write/from_game.rs` builds them. Layout: `FORMATS.md`, "Car recipe (`installer/car.json`)".

use std::path::PathBuf;

use crate::text::SHA_LEN;

/// A SHA-256.
pub type Sha = [u8; SHA_LEN];

/// How a piece of a game archive is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// Its bytes as they are.
    Plain,
    /// A zlib stream: the installer skips its header and inflates the rest.
    Zlib,
}

/// Bytes of a game archive, at `at` in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub at: u64,
    pub len: u64,
    pub stored: Stored,
}

/// New bytes at `at` of a built table, checked against the game's old ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub at: usize,
    /// The first bytes of the SHA-256 of the old bytes.
    pub old: Vec<u8>,
    pub new: Vec<u8>,
}

/// A table built from the game: its pieces joined, then changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Where it goes, relative to the recipe's `files/` (`cars/M2-F87-Cypher/car/a934010.bin`).
    pub file: String,
    /// The game archive the pieces are in (`packs.rpf`).
    pub archive: String,
    pub size: u64,
    /// Whether the car needs it: one it does not need is left out when the game's bytes differ.
    pub needed: bool,
    /// What is missing without it, for the log.
    pub without: String,
    pub pieces: Vec<Piece>,
    pub changes: Vec<Change>,
    /// More changes when the other car of the recipe is loaded too.
    pub extra: Vec<Change>,
    pub sha: Sha,
    /// The result with [`Table::extra`].
    pub sha_both: Option<Sha>,
    /// Other results it may have: the same table in a game file another mod has changed.
    pub sha_also: Vec<Sha>,
}

/// A stream file built from a stock one of the game and a patch of the pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Where it goes, relative to the recipe's `files/` (`mods/stream/m2_cypher/<part>.zft`).
    pub file: String,
    pub archive: String,
    pub pieces: Vec<Piece>,
    /// The first bytes of the SHA-256 of the stock file.
    pub old: Vec<u8>,
    /// The patch's file name in `installer/parts`.
    pub patch: String,
    pub sha: Sha,
}

/// An `installer/car.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub donor: String,
    /// The id of the other car the recipe knows (the M5 for the M2), whose tables it shares.
    pub other: Option<String>,
    pub tables: Vec<Table>,
    pub parts: Vec<Part>,
    /// The pack's own files the recipe lists, relative to its `files/`.
    pub files: Vec<String>,
}

/// Whether the other car of a recipe is loaded too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    Alone,
    WithOther,
}

/// A part's patch, decoded: the part's size, its copies of the stock file's bytes, then the byte
/// added to each byte of the part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartPatch {
    pub size: usize,
    pub copies: Vec<StockCopy>,
    pub adds: Vec<u8>,
}

/// `len` bytes of the stock file from `from`, put at `to` of the part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockCopy {
    pub to: usize,
    pub from: usize,
    pub len: usize,
}

/// What a car recipe's files are built from, read from the game and the pack.
///
/// Each by where it goes: each table's pieces of the game joined (in the recipe's order), each
/// part's stock file (checked) and its patch decoded, and the lines of each `patches.txt` list.
#[derive(Debug, Default)]
pub struct Inputs {
    pub tables: Vec<(PathBuf, Vec<u8>)>,
    pub parts: Vec<(PathBuf, Vec<u8>, PartPatch)>,
    pub lists: Vec<(PathBuf, Vec<String>)>,
}
