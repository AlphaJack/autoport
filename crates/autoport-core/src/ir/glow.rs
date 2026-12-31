//! Points of light a car adds to its lamps, a node of the car IR.
//!
//! The s21 writer puts it in the car's model item of the shared models list
//! (`write/s21build/glow.rs`), which reaches the game through VISE's table merge.
//!
//! Readers fill it where a car's files ask for it: Valet's `valet_glow.txt` beside an s21 car
//! (`read/formats/valet.rs` `glow`, `write/valet.rs` `add`).

/// A point of light: its place on the car (x, y, z) and how far along its bar it is (w).
pub type Point = [f32; 4];

/// Points of light a car adds after its model item's own, and the lamps that take them.
#[derive(Debug, Clone, PartialEq)]
pub struct Glow {
    /// The 64-bit name code of the model whose item takes them.
    pub model: u64,
    pub points: Vec<Point>,
    pub bars: Vec<Bar>,
}

/// A lamp that takes some of the added points: `count` of them from `first` (0: the first added).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bar {
    /// The lamp's 32-bit code, a key of the item's lamp groups.
    pub lamp: u32,
    pub first: u16,
    pub count: u16,
}
