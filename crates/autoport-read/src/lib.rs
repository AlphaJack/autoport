#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The packs' own files and formats decoded into the car IR (`read`), with the pack model (`model`).

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

pub mod model;
pub mod read;
