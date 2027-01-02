//! An item of a workspace library is imported once and then used by its short name: `use autoport_read::read::scan::Pack;`
//! then `Pack`, not `autoport_read::read::scan::Pack` at each use. Macro bodies are tokens that this check does not parse.

use std::fs;

use syn::visit::{self, Visit};

struct FullPaths<'a> {
    /// The names that the workspace's libraries are imported by, such as `autoport_core`.
    libraries: &'a [String],
    found: Vec<usize>,
}

/// Whether `path` reaches into one of `libraries` with no leading `::`, through a module:
/// `autoport_read::read::scan::Pack`.
fn reaches_in(path: &syn::Path, libraries: &[String]) -> bool {
    path.leading_colon.is_none()
        && path.segments.len() > 2
        && path
            .segments
            .first()
            .is_some_and(|s| libraries.iter().any(|l| s.ident == l))
}

/// The name that each library of the workspace, vendored or not, is imported by: its `[lib] name` or its package name
/// with `_` for `-`.
fn libraries() -> Vec<String> {
    let mut names = Vec::new();
    for entry in fs::read_dir(super::support::root().join("crates")).unwrap() {
        let dir = entry.unwrap().path();
        let Ok(text) = fs::read_to_string(dir.join("Cargo.toml")) else {
            continue;
        };
        if !dir.join("src").join("lib.rs").is_file() {
            continue;
        }
        let lib = super::support::manifest_name(&text, "lib");
        names.push(lib.unwrap_or_else(|| {
            super::support::manifest_name(&text, "package")
                .unwrap()
                .replace('-', "_")
        }));
    }
    names
}

impl<'ast> Visit<'ast> for FullPaths<'_> {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        if reaches_in(path, self.libraries) {
            self.found.push(
                path.segments
                    .first()
                    .map_or(0, |s| s.ident.span().start().line),
            );
        }
        visit::visit_path(self, path);
    }
}

#[test]
fn a_library_item_is_imported_once() {
    let libraries = libraries();
    assert!(
        libraries.iter().any(|l| l == "autoport_core"),
        "no libraries read from crates/: {libraries:?}"
    );
    let mut found = Vec::new();
    for (file, text) in super::support::all_sources() {
        let mut paths = FullPaths {
            libraries: &libraries,
            found: Vec::new(),
        };
        paths.visit_file(&syn::parse_file(&text).unwrap());
        found.extend(paths.found.into_iter().map(|line| format!("{file}:{line}")));
    }
    found.sort();
    assert!(
        found.is_empty(),
        "a full path into a workspace library, to import with `use` once per file:\n{}",
        found.join("\n")
    );
}

#[test]
fn only_a_path_through_a_library_module_counts() {
    let path = |text: &str| syn::parse_str::<syn::Path>(text).unwrap();
    let libraries = ["core_lib".to_owned()];
    assert!(reaches_in(&path("core_lib::scan::Pack"), &libraries));
    assert!(!reaches_in(&path("::core_lib::scan::Pack"), &libraries));
    assert!(
        !reaches_in(&path("core_lib::Pack"), &libraries)
            && !reaches_in(&path("other::scan::Pack"), &libraries)
    );
}
