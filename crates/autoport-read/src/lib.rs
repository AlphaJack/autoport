#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The packs' own files and formats decoded into the car IR (`read`), with the pack model (`model`).

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

// The modules of the crates below by the paths they had in one core crate (`crate::ir`).
use autoport_ir::{audio, cache, error, files, game, hash, ir, le, names, span, text, vise, xml};
#[cfg(test)]
use autoport_testkit::fixture;
#[cfg(test)]
use autoport_write::write;

pub mod model;
pub mod read;
