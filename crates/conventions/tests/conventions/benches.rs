//! The benches run in CI and build their inputs in memory: every `[[bench]]` of a crate is a plain
//! program (`harness = false`, which callgrind runs) that a `cargo bench --bench <name>` of
//! `.github/workflows/ci.yml` runs, and no bench reads the test title or a game folder.

use std::fs;

use super::support::{all_sources, crate_dirs, root};

/// Words of a bench that reads a title: the test title (`src/fixture.rs`) or the game's folder.
const TITLE: [&str; 3] = ["fixture", "game_folder", "title_dir"];

/// The `[[bench]]` targets of `manifest`: each one's name and its `harness` value, if set.
fn benches(manifest: &str) -> Vec<(String, Option<String>)> {
    manifest
        .split("[[bench]]")
        .skip(1)
        .map(|table| {
            let table = table.split("\n[").next().unwrap_or_default();
            let value = |key: &str| {
                table.lines().find_map(|l| {
                    let v = l.trim().strip_prefix(key)?.trim_start().strip_prefix('=')?;
                    Some(v.trim().trim_matches('"').to_owned())
                })
            };
            (value("name").unwrap_or_default(), value("harness"))
        })
        .collect()
}

#[test]
fn every_bench_is_a_plain_program_that_ci_runs() {
    let ci = fs::read_to_string(root().join(".github").join("workflows").join("ci.yml")).unwrap();
    let mut found = Vec::new();
    for dir in crate_dirs() {
        found.extend(benches(
            &fs::read_to_string(dir.join("Cargo.toml")).unwrap(),
        ));
    }
    assert!(
        !found.is_empty(),
        "no `[[bench]]` found: the scan is broken"
    );
    for (name, harness) in found {
        assert_eq!(
            harness.as_deref(),
            Some("false"),
            "bench `{name}`: set `harness = false`, callgrind runs it as a plain program"
        );
        assert!(
            ci.contains(&format!("--bench {name} ")),
            "bench `{name}` is not run in ci.yml: add `cargo bench --bench {name}` to its bench job"
        );
    }
}

#[test]
fn benches_build_their_inputs_in_memory() {
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|(file, _)| file.split('/').any(|c| c == "benches"))
        .flat_map(|(file, text)| {
            TITLE
                .iter()
                .filter(|w| text.contains(**w))
                .map(|w| format!("{file}: `{w}`"))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        found.is_empty(),
        "a bench that reads a title: build its input in memory\n{}",
        found.join("\n")
    );
}

#[test]
fn a_bench_table_gives_its_name_and_harness() {
    let manifest = "[package]\nname = \"p\"\n\n[[bench]]\nname = \"scaling\"\nharness = false\n\n[[bench]]\nname = \"t\"\n[features]\nharness = true\n";
    assert_eq!(
        benches(manifest),
        [
            ("scaling".to_owned(), Some("false".to_owned())),
            ("t".to_owned(), None)
        ]
    );
}
