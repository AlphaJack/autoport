#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! What is written from the car IR (`write`). It takes no reader: Cargo keeps `autoport_read` off it.

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

pub mod write;
