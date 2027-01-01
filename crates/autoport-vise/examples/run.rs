//! Runs one launch of the VISE plugin's work on a runner folder, without VISE or the game:
//! `cargo run --example run -- <runner folder>` in this crate's folder. Prints the lines for `vise.log`.

#![expect(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "a tool run from a terminal: the lines are its output"
)]

use std::path::PathBuf;
use std::process::ExitCode;

use autoport_vise::write::run::{Process, Started, run};

/// The exit code for a call without a runner folder.
const USAGE: u8 = 2;

fn main() -> ExitCode {
    let Some(runner) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: run <runner folder>");
        return ExitCode::from(USAGE);
    };
    let process = Process {
        cwd: std::env::current_dir().ok(),
        ..Default::default()
    };
    let done = run(&runner, &process, &Started::shared(None));
    for (level, line) in done.lines {
        println!("{level:?} {line}");
    }
    ExitCode::SUCCESS
}
