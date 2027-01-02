#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The hosts' patches of the running game, with the byte patterns they look for.

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

// The modules of the crates below by the paths they had in one core crate (`crate::ir`).
use autoport_ir::{hash, le, span};

pub mod foreign;
pub mod signature;
pub mod sound;
