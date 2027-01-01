//! What the benches share: the [`Phased`] paths a bench counts stage by stage, and
//! [`callgrind::main`], which fails when a stage's cost grows faster than its input allows.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a bench's tables and failures are its output"
)]

pub mod callgrind;
pub mod functions;
pub mod path;
pub mod table;

pub use path::{Phased, Work, phase};
/// What a bench's `main` returns, from here: a bench of a sans-IO crate names no process API.
pub use std::process::ExitCode;
