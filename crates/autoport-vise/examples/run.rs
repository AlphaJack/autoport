//! Runs one launch of the VISE plugin's work on a runner folder, without VISE or the game:
//! `cargo run --example run -- <runner folder>` in this crate's folder. Prints the lines for `vise.log`.

use std::path::PathBuf;

use autoport_vise::write::run::{Process, run};

fn main() {
    let Some(runner) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: run <runner folder>");
        std::process::exit(2);
    };
    let process = Process {
        cwd: std::env::current_dir().ok(),
        ..Default::default()
    };
    let done = run(&runner, &process);
    for (level, line) in done.lines {
        println!("{level:?} {line}");
    }
    if !done.requests.is_empty() {
        println!("texture names to ask the game for: {}", done.requests.len());
    }
}
