//! Code, comments, docs and messages are plain ASCII. Tests may quote other characters in string literals as input.
//! The Markdown docs may show a status as a coloured dot, the one exception.

use std::fs;
use std::path::Path;

use super::support::{crate_dirs, relative, root};

/// The status dots of the format table in the docs: loads, loads with something left out, not loaded.
const STATUS_DOTS: [char; 3] = ['\u{1f7e2}', '\u{1f7e1}', '\u{1f534}'];

/// Whether every character outside the ASCII range on `line` is inside a string literal.
fn only_in_strings(line: &str) -> bool {
    let (mut in_string, mut escaped) = (false, false);
    for c in line.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' if in_string => escaped = true,
            '"' => in_string = !in_string,
            c if !c.is_ascii() && !in_string => return false,
            _ => {}
        }
    }
    true
}

/// What a file holds: Rust, whose tests may quote any character, or prose for a reader.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Code,
    Prose,
}

/// The `file:line` of each line of `text` with a character it may not contain.
fn offending(file: &str, text: &str, kind: Kind) -> Vec<String> {
    let mut in_tests = super::support::is_test_file(file);
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            in_tests |= kind == Kind::Code && line.trim() == "#[cfg(test)]";
            let shown: String = if kind == Kind::Prose
                && Path::new(file)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            {
                line.chars().filter(|c| !STATUS_DOTS.contains(c)).collect()
            } else {
                (*line).to_owned()
            };
            !(shown.is_ascii() || in_tests && only_in_strings(&shown))
        })
        .map(|(i, _)| format!("{file}:{}", i + 1))
        .collect()
}

/// The Markdown and TOML files that a reader sees: the docs and manifests of the workspace and of its crates.
fn prose() -> Vec<(String, String)> {
    let mut paths: Vec<_> = fs::read_dir(root())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "md" || e == "toml"))
        .collect();
    paths.extend(crate_dirs().iter().map(|dir| dir.join("Cargo.toml")));
    paths.sort();
    paths
        .iter()
        .map(|path| (relative(path), fs::read_to_string(path).unwrap()))
        .collect()
}

#[test]
fn text_is_ascii() {
    let mut found: Vec<String> = super::support::all_sources()
        .iter()
        .flat_map(|(file, text)| offending(file, text, Kind::Code))
        .collect();
    found.extend(
        prose()
            .iter()
            .flat_map(|(file, text)| offending(file, text, Kind::Prose)),
    );
    assert!(
        found.is_empty(),
        "characters outside ASCII:\n{}",
        found.join("\n")
    );
}

#[test]
fn strings_in_tests_may_quote_any_character() {
    assert!(only_in_strings("let s = \"b\u{fc}cher\";"));
    assert!(!only_in_strings("// b\u{fc}cher"));
    assert!(!only_in_strings("let s = \"\\\"\"; // \u{fc}"));
    assert_eq!(
        offending("crates/a/src/a.rs", "fn a() {}\n// \u{2014}\n", Kind::Code),
        ["crates/a/src/a.rs:2"]
    );
    let none: [String; 0] = [];
    assert_eq!(
        offending("crates/a/tests/a.rs", "let s = \"\u{2014}\";\n", Kind::Code),
        none
    );
    assert_eq!(
        offending(
            "crates/a/src/a.rs",
            "#[cfg(test)]\nlet s = \"\u{2014}\";\n",
            Kind::Code
        ),
        none
    );
    assert_eq!(
        offending("README.md", "\u{2014}\n", Kind::Prose),
        ["README.md:1"]
    );
    assert_eq!(
        offending("FORMATS.md", "| a | \u{1f7e2} |\n", Kind::Prose),
        none
    );
    assert_eq!(
        offending("Cargo.toml", "\u{1f7e2}\n", Kind::Prose),
        ["Cargo.toml:1"]
    );
}
