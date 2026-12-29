//! `Autoport` for VISE: `plugins\autoport.asi` on Windows, and on Linux the VISE plugin of
//! Autoport's `PengVIn` mod (`entry.rs`).
//!
//! VISE sorts `plugins\*.asi` by path before loading them (`core/src/offline_plugin_manager.cpp`),
//! so this plugin writes the package before `vise-vfs.asi` reads `packages\` in its own init; a
//! package changed after that applies at the next launch. vise-vfs reads packages only when the
//! installed `vise-bundle.json` lists `"packages"` in `features`; loose `mods\` files win over them.
//! Everything but the entry points (`entry.rs`) and VISE Menu's ABI (`menu/ffi.rs`) is plain
//! Rust and tested on any system.

pub mod read;
#[cfg(windows)]
pub mod signature;
#[cfg(windows)]
pub mod textures;
pub mod write;

pub mod entry;
pub mod menu;
