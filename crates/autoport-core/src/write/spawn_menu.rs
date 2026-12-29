//! The VISE package's Luau entry, [`ENTRY`]: a VISE Menu page spawning each add-on that loaded,
//! and the record of the ones the player drives (`owned.rs`).
//!
//! The script is `spawn_menu.luau` after a table of the add-ons; it uses VISE's `menu_bridge` and
//! `VISE::_CREATE_VEHICLE`, which `PengVIn`'s port of VISE has too.

use std::fmt::Write as _;

use crate::write::addon_list::Addon;

/// The script's path in the package (`vise.mod.json`'s `entry`).
pub const ENTRY: &str = "scripts/main.luau";
const BODY: &str = include_str!("spawn_menu.luau");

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

/// The script for `addons`, or `None` when there are none.
#[must_use]
pub fn script(addons: &[Addon]) -> Option<String> {
    if addons.is_empty() {
        return None;
    }
    let mut out = String::from("local ADDONS = {\n");
    for a in addons {
        writeln!(
            out,
            "    {{ id = {}, name = {}, pack = {} }},",
            luau_string(&a.id),
            luau_string(&a.name()),
            luau_string(&a.pack)
        )
        .ok();
    }
    out.push_str("}\n\n");
    out.push_str(BODY);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_add_ons_before_the_body() {
        assert_eq!(script(&[]), None);
        let a = Addon {
            id: "leon".into(),
            shown: Some("SEAT \"Leon\" é".into()),
            pack: "leon.zip".into(),
        };
        let s = script(&[a]).unwrap_or_default();
        assert!(
            s.starts_with(
                "local ADDONS = {\n    { id = \"leon\", name = \"SEAT \\034Leon\\034 \\195\\169\", pack = \"leon.zip\" },\n}\n"
            ),
            "{s}"
        );
        assert!(s.ends_with(BODY));
    }
}
