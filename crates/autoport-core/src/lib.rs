#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The `PengVIn` mod, the VISE plugin and the command line drive it.

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

pub mod audio;
pub mod cache;
pub mod error;
pub mod files;
#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the test game, for other modules' tests"
)]
pub(crate) mod fixture;
pub mod foreign;
pub mod game;
#[cfg(test)]
mod golden;
pub mod hash;
pub mod ir;
pub mod le;
pub mod load;
pub mod log;
pub mod model;
pub mod names;
pub mod plan;
pub mod read;
pub mod report;
pub mod session;
pub mod signature;
pub mod sound;
pub mod span;
pub mod text;
pub mod vise;
pub mod wav;
pub mod write;
pub mod xml;

/// The cache folder's name inside the packs folder; skipped when scanning.
pub const CACHE_DIR: &str = ".autoport-cache";

pub use load::{load_packs, rebuild_decoded};
