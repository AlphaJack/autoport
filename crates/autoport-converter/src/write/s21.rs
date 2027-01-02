//! A new car grafted next to a stock donor, written as a VISE package (`package`) from the pieces
//! an s21carloader car is made of. Ported from LCK Car Maker 0.2 (GPL-3.0, THIRD-PARTY.txt).

pub mod car;
pub mod donors;
pub mod model;
pub mod package;
pub use autoport_core::write::register;
pub mod sheet;
mod words;

/// The endings of a car's three models: close-up, middle, far.
pub const SUFFIXES: [&str; 3] = ["_hi", "_mid", ""];

mod refused;

use autoport_core::le::{put32, put64, u16_at, u32_at, u64_at};
/// Why a car can't be made, and the readers of the game's little-endian words.
pub use refused::{Name, Refused};
use register::cut;
