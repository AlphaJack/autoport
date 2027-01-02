//! What a car does as the game runs, beyond its rows and files: a node of the car IR that a Luau
//! script of the VISE package applies (`write/runtime.rs`), with VISE alone.
//!
//! Readers fill it where a car's files ask for it: Valet's `[dents]` and `[keep]` of an s21 car
//! (`write/valet.rs` `put_runtime`).

/// A car's behaviour as the game runs, for the vehicles of one model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Runtime {
    /// The model's 64-bit name code, as `ENTITY::GET_ENTITY_MODEL` gives it.
    pub model: u64,
    /// The share of each new dent that shows, from 0 (none) to 1 (as the game has it); `None`
    /// leaves the dents to the game.
    pub dents: Option<f32>,
    /// Whether its pieces stay on in a crash.
    pub keep: Keep,
}

/// Whether a car's pieces stay on in a crash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// As the game has it.
    Game,
    /// None of them comes off.
    All,
}
