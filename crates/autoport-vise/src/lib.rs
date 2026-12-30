//! `Autoport` for VISE: `plugins\autoport.asi` on Windows, and on Linux the VISE plugin of
//! Autoport's `PengVIn` mod (`entry.rs`).
//!
//! VISE sorts `plugins\*.asi` by path before loading them (`core/src/offline_plugin_manager.cpp`),
//! so this plugin writes the package before `vise-vfs.asi` reads `packages\` in its own init; a
//! package changed after that applies at the next launch. Loose `mods\` files win over packages.
//! VISE 1.2.2 or later is needed (`autoport_core::write::package::MIN_VISE`).
//! Everything but the entry points (`entry.rs`) and VISE Menu's ABI (`menu/ffi.rs`) is plain
//! Rust and tested on any system.

pub mod read;
#[cfg(windows)]
pub mod signature;
pub mod write;

pub mod entry;
pub mod menu;
