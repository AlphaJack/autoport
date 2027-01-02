//! Valoria's `recipe.bin` (`VRV1`), decoded (`read/formats/vrv1.rs`).
//!
//! The archive it rebuilds, its chunks, and how each is made from the game's stock ones;
//! `write/from_game.rs` makes them. Layout: `FORMATS.md`, "Valoria recipe".

/// One chunk of the archive the recipe rebuilds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub at: u64,
    pub stored: u64,
    pub size: u64,
    pub before: [u8; 32],
    pub after: [u8; 32],
}

/// The recipe's table: the archive it rebuilds and its chunks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub archive: String,
    pub blocks: Vec<Block>,
}

impl Recipe {
    /// Decoded bytes of all stock blocks.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.blocks.iter().map(|b| b.size).sum()
    }
}

/// A step of a rebuilt chunk: bytes of the recipe's own, or bytes of the stock chunks, decoded and
/// joined in the table's order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Fresh(Vec<u8>),
    Copy { from: usize, len: usize },
}
