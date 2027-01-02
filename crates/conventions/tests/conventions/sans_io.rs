//! The core and the converter are sans-IO: they read through `autoport_core::files::Files` and
//! return their writes as `Changes`. Only the host crates and the IO edge (`crates/autoport-io/`) touch the disk, the
//! environment and processes.

/// The crates that do no I/O of their own.
const SANS_IO: [&str; 6] = [
    "crates/autoport-core/",
    "crates/autoport-ir/",
    "crates/autoport-read/",
    "crates/autoport-runtime/",
    "crates/autoport-write/",
    "crates/autoport-converter/",
];

/// Paths and calls of the host's I/O.
const HOST_IO: [&str; 7] = [
    "std::fs",
    "fs::",
    "File::",
    "OpenOptions",
    "std::env",
    "std::process",
    "temp_dir",
];

/// `Path`'s own calls to the disk (`is_file` and `is_dir` are left to clippy: archive entries
/// have them too).
const PATH_IO: [&str; 7] = [
    ".exists()",
    ".try_exists()",
    ".metadata()",
    ".symlink_metadata()",
    ".read_dir()",
    ".canonicalize()",
    ".read_link()",
];

/// Whether `word` is in `line` with no name character just before it (`fs::`, not `refs::`).
fn mentions(line: &str, word: &str) -> bool {
    line.match_indices(word).any(|(at, _)| {
        word.starts_with('.')
            || !line[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// Whether `source`, outside its comments, does I/O of the host's.
fn does_io(source: &str) -> bool {
    source.lines().any(|line| {
        let code = line.split("//").next().unwrap_or_default();
        HOST_IO.iter().chain(&PATH_IO).any(|w| mentions(code, w))
    })
}

#[test]
fn the_core_and_the_converter_do_no_io() {
    let found: Vec<String> = super::support::all_sources()
        .into_iter()
        .filter(|(file, source)| SANS_IO.iter().any(|c| file.starts_with(c)) && does_io(source))
        .map(|(file, _)| file)
        .collect();
    assert!(
        found.is_empty(),
        "I/O in a sans-IO crate: read through `Files`, return `Changes`:\n{found:#?}"
    );
}

#[test]
fn io_is_found_in_code_and_not_in_comments_or_other_names() {
    assert!(does_io("let b = std::fs::read(p)?;"));
    assert!(does_io("use std::{fmt, fs};\nfs::write(p, b)?;"));
    assert!(does_io("if dir.join(n).exists() {"));
    assert!(does_io("let t = std::env::temp_dir();"));
    assert!(!does_io("/// `fs::read(p).map_err(at(p))`"));
    assert!(!does_io("let r = refs::get(); files.exists(&p);"));
    assert!(!does_io("let e = crate::error::FileError::from(x);"));
}
