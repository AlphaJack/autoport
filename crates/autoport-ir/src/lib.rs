#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The modules the readers and the writers share: the host's files, the game's archives, hashes, names, text,
//! the VISE package's layout; the car IR between them; and the log.

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

pub mod audio;
pub mod cache;
pub mod error;
pub mod files;
pub mod game;
pub mod hash;
pub mod ir;
pub mod le;
pub mod log;
pub mod names;
pub mod span;
pub mod text;
pub mod vise;
pub mod wav;
pub mod xml;

/// The cache folder's name inside the packs folder; skipped when scanning.
pub const CACHE_DIR: &str = ".autoport-cache";
