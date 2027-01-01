//! s21carloader cars (`s21car.json`): a new car grafted next to a stock donor, declared, for
//! s21carloader on Windows and Autoport on both hosts. Ported from LCK Car Maker 0.2 (GPL-3.0,
//! THIRD-PARTY.txt).

pub mod car;
pub mod donors;
pub mod model;
pub use autoport_core::write::register;
pub mod sheet;
pub mod switch;
mod words;

/// The endings of a car's three models: close-up, middle, far.
pub const SUFFIXES: [&str; 3] = ["_hi", "_mid", ""];

mod refused;

/// Why a car can't be made, and the readers of the game's little-endian words.
pub use refused::{Name, Refused};
use register::{at16, at32, at64, cut, put32, put64};
