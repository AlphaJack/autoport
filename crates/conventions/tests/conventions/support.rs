use std::{
    fs,
    path::{Path, PathBuf},
};

/// Crates copied from elsewhere and kept as upstream wrote them, so that updates stay a plain diff. Their own
/// conventions apply, not these.
pub(crate) const VENDORED: [&str; 3] = ["vicerpf-core", "vicerpf-cars", "pengvin-mod"];

pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

pub(crate) fn crate_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root().join("crates"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|d| d.join("Cargo.toml").is_file())
        .filter(|d| !VENDORED.iter().any(|v| d.ends_with(v)))
        .collect();
    dirs.sort();
    dirs
}

/// The path of `path` from the folder of the workspace, with `/` on every OS: the conventions match prefixes such as
/// `crates/<crate>/src/`.
pub(crate) fn relative(path: &Path) -> String {
    let root = fs::canonicalize(root()).unwrap();
    let path = fs::canonicalize(path).unwrap();
    path.strip_prefix(&root)
        .unwrap_or(&path)
        .display()
        .to_string()
        .replace('\\', "/")
}

pub(crate) fn sources(dir: &Path, found: &mut Vec<(String, String)>) {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() && !path.ends_with("target") {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push((relative(&path), fs::read_to_string(&path).unwrap()));
        }
    }
}

pub(crate) fn all_sources() -> Vec<(String, String)> {
    let mut found = Vec::new();
    for dir in crate_dirs() {
        sources(&dir, &mut found);
    }
    found
}

/// A test or a bench: a file below a `tests` or `benches` folder or a `tests.rs`. Tests may repeat themselves, name
/// numbers and fail with text.
pub(crate) fn is_test_file(file: &str) -> bool {
    file.ends_with("tests.rs") || file.split('/').any(|c| c == "tests" || c == "benches")
}

/// `#[test]`, `#[cfg(test)]`, or `#[cfg(any(test, feature = "test-support"))]`: test helpers that other crates' tests
/// take too.
pub(crate) fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| match &a.meta {
        syn::Meta::Path(path) => path.is_ident("test"),
        syn::Meta::List(list) => {
            list.path.is_ident("cfg")
                && matches!(
                    list.tokens.to_string().as_str(),
                    "test" | r#"any (test , feature = "test-support")"#
                )
        }
        syn::Meta::NameValue(_) => false,
    })
}

pub(crate) fn manifest_name(manifest: &str, section: &str) -> Option<String> {
    let header = format!("[{section}]");
    let mut lines = manifest.lines().skip_while(|l| l.trim() != header).skip(1);
    lines
        .by_ref()
        .take_while(|l| !l.trim_start().starts_with('['))
        .find_map(|l| {
            let value = l
                .trim()
                .strip_prefix("name")?
                .trim_start()
                .strip_prefix('=')?
                .trim();
            Some(value.strip_prefix('"')?.strip_suffix('"')?.to_owned())
        })
}

#[test]
fn the_name_of_a_section_is_read() {
    let manifest =
        "[package]\nname = \"tool\"\n\n[lib]\ncrate-type = []\nname = \"t\"\n[x]\nname = \"y\"\n";
    assert_eq!(manifest_name(manifest, "package").as_deref(), Some("tool"));
    assert_eq!(manifest_name(manifest, "lib").as_deref(), Some("t"));
    assert_eq!(
        manifest_name("[package]\n[lib]\nname = \"t\"\n", "package"),
        None
    );
}
