//! A new car grafted next to a stock donor, written as a VISE package (`package`) from the pieces
//! an s21carloader car is made of. Ported from LCK Car Maker 0.2 (GPL-3.0, THIRD-PARTY.txt).

pub mod car;
pub mod donors;
pub mod model;
pub mod package;
pub mod sheet;
mod words;

/// The endings of a car's three models: close-up, middle, far.
pub const SUFFIXES: [&str; 3] = ["_hi", "_mid", ""];

mod refused;

/// Why a car can't be made.
pub use refused::{Name, Refused};
