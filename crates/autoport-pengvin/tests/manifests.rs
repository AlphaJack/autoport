//! `mod.toml` and `docs/catalog-entry.json` are generated from this crate's `Cargo.toml` (version,
//! description, authors, licence, library name) and the constants below: this test fails when they
//! drift. `AUTOPORT_BLESS=1 cargo test --test manifests`, run in this crate's folder, rewrites them.

use std::path::Path;

/// PengVIn catalog fields that `Cargo.toml` has no key for.
const NAME: &str = "Autoport";
const CATEGORY: &str = "Vehicles";
/// The oldest mod ABI with every call the mod makes: `title_dir` and `raw().detours_more` came with
/// 1.6 (pengvin-sdk `docs/api.md`); `world().register_vfs_override`, `events`, `memory_ext` and
/// the title's metadata are older.
const ABI: &str = "1.6";
/// The catalogue's one-line summary; `description` is `Cargo.toml`'s.
const SUMMARY: &str =
    "Drop car mod archives in a folder: replacements and add-ons load at start, no installer.";
/// Other entries' wording for a mod with no keys.
const HOTKEYS: &str = "None (VISE Menu: Autoport page, each pack on or off and its priority)";
/// The catalogue's inline icon, the one the launcher shows beside `mod.toml` (`release.yml`).
const ICON: &str = include_str!("../../../assets/icon.svg");
/// Filled in when a release is published (`.github/workflows/publish-pengvin.yml`).
const AT_RELEASE: &str = "TO SET AT RELEASE";

/// `lib<name>.so`, `<name>` from `[lib]` in this crate's `Cargo.toml`.
fn library() -> Option<String> {
    let lib = include_str!("../Cargo.toml").split("[lib]").nth(1)?;
    let name = lib.lines().find_map(|l| l.trim().strip_prefix("name = "))?;
    Some(format!("lib{}.so", name.trim_matches('"')))
}

/// A JSON string (the values here have no control characters but line breaks, the icon's).
fn json(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\r', "\\r")
        .replace('\n', "\\n");
    format!("\"{escaped}\"")
}

fn mod_toml(library: &str) -> String {
    format!(
        "name = \"{NAME}\"\nversion = \"{}\"\nauthor = \"{}\"\ndescription = \"{}\"\nabi = \"{ABI}\"\n\
         library = \"{library}\"\nrequires = [\"vise\"]\nenabled = false\n",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_AUTHORS"),
        env!("CARGO_PKG_DESCRIPTION"),
    )
}

fn catalog_entry(library: &str) -> String {
    let prebuilt = format!(
        "{{\n    \"repo\": {at},\n    \"tag\": {at},\n    \"asset\": {at},\n    \"sha256\": {at},\n    \"size\": 0\n  }}",
        at = json(AT_RELEASE)
    );
    let fields = [
        ("id", json(&NAME.to_lowercase())),
        ("added", json(AT_RELEASE)),
        ("name", json(NAME)),
        ("version", json(env!("CARGO_PKG_VERSION"))),
        ("author", json(env!("CARGO_PKG_AUTHORS"))),
        ("updated", json(AT_RELEASE)),
        ("category", json(CATEGORY)),
        ("summary", json(SUMMARY)),
        ("description", json(env!("CARGO_PKG_DESCRIPTION"))),
        ("library", json(library)),
        ("source", json(AT_RELEASE)),
        ("cxx", "false".to_owned()),
        ("requires", "[\"vise\"]".to_owned()),
        ("abi", json(ABI)),
        ("hotkeys", json(HOTKEYS)),
        ("notes", json("")),
        ("upstream", json(AT_RELEASE)),
        ("license", json(env!("CARGO_PKG_LICENSE"))),
        ("icon", json(ICON.trim_end())),
        ("prebuilt", prebuilt),
    ];
    let body: Vec<String> = fields
        .iter()
        .map(|(k, v)| format!("  \"{k}\": {v}"))
        .collect();
    format!("{{\n{}\n}}\n", body.join(",\n"))
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "the test compares and rewrites the generated manifests"
)]
fn generated_manifests_match() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let library = library().unwrap();
    for (file, want) in [
        ("mod.toml", mod_toml(&library)),
        ("docs/catalog-entry.json", catalog_entry(&library)),
    ] {
        let path = root.join(file);
        if std::env::var_os("AUTOPORT_BLESS").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            want,
            "{file}: run with AUTOPORT_BLESS=1"
        );
    }
}
