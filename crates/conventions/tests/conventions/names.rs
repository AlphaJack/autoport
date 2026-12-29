//! The name of a package is written once, in its `Cargo.toml`. Code gets it from `env!("CARGO_PKG_NAME")`, except
//! `env!("CARGO_BIN_EXE_<name>")`, which cargo only offers under the literal name of the binary. `crates/<name>/` is
//! the crate's folder, which the conventions name to point at a file.

use std::fs;

fn package_names() -> Vec<String> {
    super::support::crate_dirs()
        .iter()
        .map(|dir| {
            let manifest = fs::read_to_string(dir.join("Cargo.toml")).unwrap();
            super::support::manifest_name(&manifest, "package").unwrap()
        })
        .collect()
}

fn written(source: &str, name: &str) -> Vec<usize> {
    let binary = format!("env!(\"CARGO_BIN_EXE_{name}\")");
    let folder = format!("crates/{name}/");
    let names = |l: &str| l.replace(&binary, "").replace(&folder, "").contains(name);
    source
        .lines()
        .enumerate()
        .filter(|(_, l)| names(l))
        .map(|(i, _)| i + 1)
        .collect()
}

#[test]
fn each_package_name_is_written_once() {
    let names = package_names();
    assert_eq!(names.len(), super::support::crate_dirs().len());
    let sources = super::support::all_sources();
    let found: Vec<String> = names
        .iter()
        .flat_map(|name| {
            sources.iter().flat_map(move |(file, source)| {
                written(source, name)
                    .into_iter()
                    .map(move |line| format!("{file}:{line}: `{name}`"))
            })
        })
        .collect();
    assert!(
        found.is_empty(),
        "a package name written out, instead of derived from the package:\n{}",
        found.join("\n")
    );
}

#[test]
fn only_the_binary_path_may_name_the_package() {
    let source = "let x = \"tool-runtime\";\n// tool\nenv!(\"CARGO_BIN_EXE_tool\")\n(\"crates/tool/src/a.rs\", 1)\n";
    assert_eq!(written(source, "tool"), [1, 2]);
}
