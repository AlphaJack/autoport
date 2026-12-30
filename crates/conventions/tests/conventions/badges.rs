//! The readme's formats badge counts the rows of the format table that load: green or yellow.

use std::fs;

use super::support::root;

/// A row's status when the format loads, whole or with something left out.
const LOADS: [char; 2] = ['\u{1f7e2}', '\u{1f7e1}'];

#[test]
fn the_formats_badge_counts_the_formats_that_load() {
    let formats = fs::read_to_string(root().join("FORMATS.md")).unwrap();
    let loads = formats
        .lines()
        .filter(|line| line.starts_with('|'))
        .filter(|line| {
            line.rsplit('|')
                .nth(1)
                .is_some_and(|status| status.contains(LOADS))
        })
        .count();
    let readme = fs::read_to_string(root().join("README.md")).unwrap();
    assert!(
        readme.contains(&format!(
            "img.shields.io/badge/formats-{loads}%20supported-"
        )),
        "README.md: the formats badge counts other than the {loads} formats FORMATS.md says load; set it to {loads}"
    );
}
