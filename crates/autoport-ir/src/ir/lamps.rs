//! Lamps a car sets its own way: a node of the car IR.
//!
//! The s21 writer turns it into a light preset of the car's own (`write/valet_lamps.rs`), an
//! add-on archetype file VISE registers, and points the car's lamp rows at it.
//!
//! Readers fill it where a car's files ask for it: Valet's `valet_lights.txt` beside an s21 car,
//! with the player's `[lights]` (`read/formats/valet_lights.rs`).

/// Where the game keeps its light presets: `am_lights_proxy.ztyp`, entry [`ENTRY`] of the nested
/// archive [`ARCHIVE`] of [`FILE`].
pub const FILE: &str = "levels.rpf";
pub const ARCHIVE: u64 = 0x611e_d07d_4850_d4cc;
pub const ENTRY: u64 = 0x7a6d_fc42_12c5_aa60;

/// What one lamp of the car gives each light made from it, as Valet sets it (`f_made`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    /// The lamp's 32-bit code: the first field of the car's lamp rows.
    pub code: u32,
    /// Light, the player's group strength already applied.
    pub lumens: f32,
    pub reach: f32,
    /// Size along and across the light, in metres.
    pub size: Size,
    /// Whether the light shows on smoke and glass (the seventh number of Valet's lamp line).
    pub smoke: Smoke,
    /// Only the lamp rows at this offset on their joint, when given.
    pub at: Option<[f32; 3]>,
}

/// A light's size along and across it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub along: f32,
    pub across: f32,
}

/// Whether a light shows on smoke and glass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Smoke {
    /// It passes them by (Valet's default).
    Passes,
    /// It lights them, as the preset has it.
    Shows,
}

/// A car's lamps, in the order of its file: a lamp row takes the first that matches it.
#[derive(Debug, Clone, PartialEq)]
pub struct Lamps {
    pub lamps: Vec<Lamp>,
    /// The haze of every light scaled by this (1: left alone).
    pub haze: f32,
}
