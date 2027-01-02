//! Scripts a pack ships in VISE's flat layout (`scripts/<name>.luau`), which the VISE package runs
//! with the pack's car (`ir::script`, `write/pack_script.rs`), and what they load.

use std::path::Path;

use super::names::{ext, lower_name};
use super::walk::part_name;
use crate::model::Pack;
use autoport_ir::files::Files;

/// The folder VISE runs flat scripts from.
pub const SCRIPTS: &str = "scripts";
/// The folder below it that holds their modules.
pub const LIB: &str = "lib";
/// A VISE package's manifest: a `scripts/` folder beside it is that package's own.
pub(super) const MANIFEST: &str = "vise.mod.json";
/// How a folder of the pack that the player may pick starts (`optional-spawner/`): its scripts
/// are not run for them.
const OPTIONAL: &str = "optional";
/// VISE's largest script by default (`luau_config.hpp`, `default_max_source_bytes`).
const MAX_SOURCE: u64 = 1 << 20;
/// How a script loads a module.
const REQUIRE: &str = "require(";
/// What a package script loads by path: the sounds VISE's audio plays (`.wav`, `.opus`), and the
/// credits beside them.
const LOADED: [&str; 3] = ["wav", "opus", "txt"];

/// Whether `f`, a `.luau` file of `pack`, is a script of VISE's flat layout that the
/// package can run for its pack: directly in a folder named `scripts` that is no VISE package's and
/// in no optional folder ([`OPTIONAL`]), at most VISE's largest script, and loading no module of its
/// own (`require("@/...")`, or one its `scripts/lib/` holds). VISE's shared modules
/// (`require("audio")`) are there for it in the package too.
#[must_use]
pub(super) fn is_pack_script(fs: &dyn Files, f: &Path, pack: &Pack) -> bool {
    let Some(dir) = f.parent() else {
        return false;
    };
    let optional = (dir.strip_prefix(&pack.root).into_iter())
        .flat_map(Path::components)
        .any(|c| part_name(c).to_ascii_lowercase().starts_with(OPTIONAL));
    if lower_name(dir) != SCRIPTS
        || optional
        || dir.parent().is_some_and(|p| fs.exists(&p.join(MANIFEST)))
        || !fs.meta(f).is_ok_and(|m| m.len <= MAX_SOURCE)
    {
        return false;
    }
    let Ok(text) = fs.read_string(f) else {
        return false;
    };
    required(&text).all(|name| {
        !name.starts_with("@/") && !fs.exists(&dir.join(LIB).join(format!("{name}.luau")))
    })
}

/// The module names `text` gives `require` as a string.
fn required(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices(REQUIRE).filter_map(|(at, _)| {
        let rest = text[at + REQUIRE.len()..].trim_start();
        let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        rest[1..].split(quote).next()
    })
}

/// Whether `f`, a file below a pack script's folder but not in its `lib/`, is one the scripts load
/// by path.
#[must_use]
pub fn is_loaded(f: &Path) -> bool {
    LOADED.contains(&ext(f).as_str())
}

/// `f`'s file name, as the package names the copy of it.
#[must_use]
pub fn name_of(f: &Path) -> String {
    f.file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::files::Memory;

    fn pack(root: &str) -> Pack {
        Pack {
            id: root.to_owned(),
            root: root.into(),
            components: Vec::new(),
            skipped: Vec::new(),
            errors: Vec::new(),
        }
    }

    /// A flat script runs from the package; a VISE package's own, one loading its own modules or
    /// one past VISE's size does not.
    #[test]
    fn only_flat_scripts_with_no_module_of_their_own() {
        let host = Memory::new();
        let scripts = Path::new("p").join("scripts");
        let plain = scripts.join("car.luau");
        host.put(&plain, "local a = require(\"audio\")\n");
        assert!(is_pack_script(&host, &plain, &pack("p")));
        let own = scripts.join("own.luau");
        host.put(&own, "local c = require( 'core')\n");
        host.put(&scripts.join("lib").join("core.luau"), "return {}\n");
        assert!(!is_pack_script(&host, &own, &pack("p")));
        let local = scripts.join("local.luau");
        host.put(&local, "require(\"@/core\")\n");
        assert!(!is_pack_script(&host, &local, &pack("p")));
        let root = Path::new("p").join("car.luau");
        host.put(&root, "-- dashboard\n");
        assert!(!is_pack_script(&host, &root, &pack("p")));
        let package = Path::new("q").join("scripts").join("main.luau");
        host.put(&package, "-- entry\n");
        host.put(&Path::new("q").join(MANIFEST), "{}");
        assert!(!is_pack_script(&host, &package, &pack("q")));
        let spawner = Path::new("p")
            .join("Optional-Spawner")
            .join("scripts")
            .join("car_spawner.luau");
        host.put(&spawner, "-- spawner\n");
        assert!(!is_pack_script(&host, &spawner, &pack("p")));
        assert!(is_loaded(Path::new("idle.WAV")) && !is_loaded(Path::new("a.png")));
    }
}
