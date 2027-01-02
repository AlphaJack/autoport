//! The VISE package's Luau entry, [`ENTRY`]: a VISE Menu page spawning each add-on that loaded and
//! each stock car a loaded pack replaces.
//!
//! The script is `spawn_menu.luau` after tables of the add-ons and the replaced cars; it uses VISE's `menu_bridge` and
//! `VISE::_CREATE_VEHICLE`, which `PengVIn`'s port of VISE has too. With no add-ons it is
//! `EMPTY`: VISE keeps the pages a script synced in `custom_menu.json` past the game's end, so
//! a start without add-ons still syncs, to no pages.

use std::fmt::Write as _;

use crate::write::addon_list::Addon;

/// The script's path in the package (`vise.mod.json`'s `entry`).
pub const ENTRY: &str = "scripts/main.luau";
const BODY: &str = include_str!("spawn_menu.luau");
/// The script when no car loaded: it takes away the page an earlier start left in VISE Menu.
const EMPTY: &str = "-- Autoport loaded no cars: this clears the page an earlier start left in VISE Menu.\n\
                     -- Written by Autoport at every start (crates/autoport-core/src/write/spawn_menu.rs).\n\n\
                     require(\"menu_bridge\").new():sync(true)\n";

/// `s` as a Luau string: printable ASCII as is, every other byte as a `\ddd` escape.
fn luau_string(s: &str) -> String {
    let mut out = String::from("\"");
    for b in s.bytes() {
        if (b' '..=b'~').contains(&b) && b != b'"' && b != b'\\' {
            out.push(char::from(b));
        } else {
            write!(out, "\\{b:03}").ok();
        }
    }
    out.push('"');
    out
}

/// The cars the page spawns: the add-ons, and the stock cars `replaced` (each by the pack that
/// replaces it).
#[derive(Debug, Clone, Copy)]
pub struct Cars<'a> {
    pub addons: &'a [Addon],
    pub replaced: &'a [Addon],
}

/// The script for `cars`; with none, `EMPTY`.
#[must_use]
pub fn script(cars: Cars<'_>) -> String {
    let Cars { addons, replaced } = cars;
    if addons.is_empty() && replaced.is_empty() {
        return EMPTY.to_owned();
    }
    let mut out = String::new();
    for (table, rows) in [("ADDONS", addons), ("REPLACED", replaced)] {
        writeln!(out, "local {table} = {{").ok();
        for a in rows {
            // The row's description: the car's shown name, or else its pack.
            let about = if matches!(a.shown.as_deref().map(str::trim), Some(s) if !s.is_empty()) {
                a.name()
            } else {
                a.pack.clone()
            };
            writeln!(
                out,
                "    {{ id = {}, about = {}, pack = {} }},",
                luau_string(&a.id),
                luau_string(&about),
                luau_string(&a.pack)
            )
            .ok();
        }
        out.push_str("}\n");
    }
    out.push('\n');
    out.push_str(BODY);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_add_ons_before_the_body() {
        let a = Addon {
            id: "leon".into(),
            shown: Some("SEAT \"Leon\" é".into()),
            pack: "leon.zip".into(),
        };
        let r = Addon {
            id: "cypher".into(),
            shown: None,
            pack: "m2.zip".into(),
        };
        let s = script(Cars {
            addons: &[a],
            replaced: &[r],
        });
        assert!(
            s.starts_with(
                "local ADDONS = {\n    { id = \"leon\", about = \"SEAT \\034Leon\\034 \\195\\169\", pack = \"leon.zip\" },\n}\nlocal REPLACED = {\n    { id = \"cypher\", about = \"m2.zip\", pack = \"m2.zip\" },\n}\n"
            ),
            "{s}"
        );
        assert!(s.ends_with(BODY));
    }

    #[test]
    fn with_no_add_ons_syncs_no_pages() {
        let s = script(Cars {
            addons: &[],
            replaced: &[],
        });
        assert_eq!(s, EMPTY);
        assert!(
            s.ends_with("require(\"menu_bridge\").new():sync(true)\n"),
            "{s}"
        );
        assert!(!s.contains("add_menu"), "{s}");
    }
}
