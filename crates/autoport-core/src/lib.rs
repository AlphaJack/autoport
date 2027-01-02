#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The `PengVIn` mod, the VISE plugin and the command line drive it. The foundation and the car IR
//! (`autoport_ir`), the readers (`autoport_read`), the writers (`autoport_write`) and the hosts' patches of the
//! running game (`autoport_runtime`) are crates of their own.

// No FFI here, unlike the host crates.
#![deny(unsafe_code)]

#[cfg(test)]
mod golden;
pub mod load;
pub mod plan;
pub mod report;
pub mod session;

pub use load::{load_packs, rebuild_decoded};
