//! The VISE package's Luau entry, [`ENTRY`]: a VISE Menu page spawning each add-on that loaded and
//! each stock car a loaded pack replaces.
//!
//! The script is `spawn_menu.luau` after tables of the add-ons and the replaced cars; it uses VISE's `menu_bridge` and
//! `VISE::_CREATE_VEHICLE`, which `PengVIn`'s port of VISE has too. With no car it is `EMPTY`: the
//! page stays, with one row saying where cars go and where the log says why a pack did not load.

use std::fmt::Write as _;

use crate::write::addon_list::Addon;

/// The script's path in the package (`vise.mod.json`'s `entry`).
pub const ENTRY: &str = "scripts/main.luau";
const BODY: &str = include_str!("spawn_menu.luau");
/// The script when no car loaded: the page, with one row that says so.
const EMPTY: &str = "-- Autoport loaded no cars: its page says so, and where to look.\n\
                     -- Written by Autoport at every start (crates/autoport-core/src/write/spawn_menu.rs).\n\n\
                     local bridge = require(\"menu_bridge\").new()\n\
                     local page = bridge:add_menu(\"autoport_addons\", \"Autoport\", \"No cars loaded\")\n\
                     page:add_action(\"none\", \"No cars loaded\", \"Put car zips in autoport/cars next to the game; autoport/autoport.log says why a pack did not load\", function() end)\n\
                     bridge:sync(true)\n\
                     vise.on_tick(function()\n    bridge:poll()\nend)\n";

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
            writeln!(
                out,
                "    {{ id = {}, name = {}, pack = {} }},",
                luau_string(&a.id),
                luau_string(&a.name()),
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
                "local ADDONS = {\n    { id = \"leon\", name = \"SEAT \\034Leon\\034 \\195\\169\", pack = \"leon.zip\" },\n}\nlocal REPLACED = {\n    { id = \"cypher\", name = \"cypher\", pack = \"m2.zip\" },\n}\n"
            ),
            "{s}"
        );
        assert!(s.ends_with(BODY));
    }

    #[test]
    fn with_no_car_the_page_says_where_to_look() {
        let s = script(Cars {
            addons: &[],
            replaced: &[],
        });
        assert_eq!(s, EMPTY);
        assert!(
            s.contains("add_menu(\"autoport_addons\", \"Autoport\"") && s.contains("autoport.log"),
            "{s}"
        );
    }
}
