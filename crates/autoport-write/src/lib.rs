#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! What is written from the car IR (`write`). It takes no reader: Cargo keeps `autoport_read` off it.

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

// The modules of the crates below by the paths they had in one core crate (`crate::ir`).
#[cfg(test)]
use autoport_core::{plan, report, session};
use autoport_ir::{
    audio, cache, error, files, game, hash, ir, le, names, span, text, vise, wav, xml,
};
#[cfg(test)]
use autoport_read::{model, read};

#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod fixture;
pub mod write;
