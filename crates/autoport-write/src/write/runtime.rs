//! The VISE package's script for what its cars do as the game runs ([`Runtime`] nodes).
//!
//! A Luau module of the package, `runtime.luau` after a table of those cars by model, which the
//! package's entry requires.
//!
//! VISE runs one entry per package (`spawn_menu.rs`); other `.luau` files are modules, a package's
//! own under `scripts/lib/`, required as `@/<name>` (VISE `docs/modding-guide.md`). The script
//! looks at the vehicle pool once a second (`VISE::_POOL_SNAPSHOT`), handles each vehicle once, by
//! its model (`ENTITY::GET_ENTITY_MODEL`): its dent scale through
//! `vise.vehicle.durability.set_vehicle_dent_scale`, its pieces kept on through
//! `VISE::_SET_ENTITY_CAN_BREAK`; what the VISE it runs on lacks it logs once and leaves out.
//!
//! After Valet's `src/loader/dents.h` and `keep.h` (H4zeyaf, <https://github.com/H4zeyaf/Valet>,
//! `d5a3df0`), which do the same in the game's code: FORMATS.md -> "Valet (`valet.ini`)".

use std::collections::BTreeMap;
use std::fmt::Write as _;

use autoport_ir::ir::Car;
use autoport_ir::ir::runtime::{Keep, Runtime};

/// The module's name, which the entry requires, and its path in the package.
const MODULE: &str = "autoport_runtime";
pub const PATH: &str = "scripts/lib/autoport_runtime.luau";
const BODY: &str = include_str!("runtime.luau");
/// The smallest dent scale written: VISE takes a scale of 0 or less as no scale of the script's.
const LEAST: f32 = 0.001;

/// The module and the line that requires it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Script {
    pub text: String,
    pub require: String,
}

/// The script for the [`Runtime`] nodes of `cars`, one row per model (the first car's); `None`
/// when no car has one.
#[must_use]
pub fn script(cars: &[Car]) -> Option<Script> {
    let mut by_model: BTreeMap<u64, (&str, Runtime)> = BTreeMap::new();
    for car in cars {
        if let Some(node) = car.runtime {
            by_model
                .entry(node.model)
                .or_insert((car.id.as_str(), node));
        }
    }
    if by_model.is_empty() {
        return None;
    }
    let mut text =
        String::from("local CARS: { [string]: { dents: number?, keep: boolean } } = {\n");
    for (model, (id, node)) in &by_model {
        let dents = node
            .dents
            .map_or_default(|d| format!("dents = {:.3}, ", d.max(LEAST)));
        let keep = node.keep == Keep::All;
        writeln!(
            text,
            "    [\"0x{model:016X}\"] = {{ {dents}keep = {keep} }}, -- {}",
            id.escape_default()
        )
        .ok();
    }
    text.push_str("}\n\n");
    text.push_str(BODY);
    Some(Script {
        text,
        require: format!("require(\"@/{MODULE}\")\n"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::ir::Format;
    use autoport_read::model::Component;
    use autoport_read::read::cars::CarOf;

    fn car(id: &str, node: Option<Runtime>) -> Car {
        let c = Component::new(Format::S21, id.into(), id);
        let mut car = Car::added(id, &c);
        car.runtime = node;
        car
    }

    /// The table the generated module starts with: one row per model, in the order of their codes,
    /// the dent scale with three decimals and never 0, then the body as it is.
    #[test]
    fn lists_each_model_once_before_the_body() {
        let sl63 = Runtime {
            model: 0x613D_0521_BAC9_DE8F,
            dents: Some(0.533_333),
            keep: Keep::All,
        };
        let stiff = Runtime {
            model: 0x0000_0000_0000_00ab,
            dents: Some(0.0),
            keep: Keep::Game,
        };
        let kept = Runtime {
            model: 0x1,
            dents: None,
            keep: Keep::All,
        };
        let cars = [
            car("sl63", Some(sl63)),
            car("plain", None),
            car("stiff", Some(stiff)),
            car(
                "again",
                Some(Runtime {
                    keep: Keep::Game,
                    ..sl63
                }),
            ),
            car("kept", Some(kept)),
        ];
        let s = script(&cars).unwrap();
        let table = "local CARS: { [string]: { dents: number?, keep: boolean } } = {\n\
            \x20   [\"0x0000000000000001\"] = { keep = true }, -- kept\n\
            \x20   [\"0x00000000000000AB\"] = { dents = 0.001, keep = false }, -- stiff\n\
            \x20   [\"0x613D0521BAC9DE8F\"] = { dents = 0.533, keep = true }, -- sl63\n\
            }\n\n";
        assert_eq!(s.text, format!("{table}{BODY}"));
        assert_eq!(s.require, "require(\"@/autoport_runtime\")\n");
        assert_eq!(PATH, format!("scripts/lib/{MODULE}.luau"));
    }

    #[test]
    fn no_node_no_script() {
        assert_eq!(script(&[car("plain", None)]), None);
        assert_eq!(script(&[]), None);
    }

    /// The body reads the table by the names the writer gives it, and logs what VISE lacks once.
    #[test]
    fn the_body_reads_the_table_and_checks_what_vise_offers() {
        for name in [
            "CARS[model]",
            "wants.dents",
            "wants.keep",
            "\"ENTITY::GET_ENTITY_MODEL\", \"h->u64\"",
            "\"VISE::_POOL_SNAPSHOT_AT\"",
            "\"VISE::_SET_ENTITY_CAN_BREAK\"",
            "set_vehicle_dent_scale",
            "vise.native.resolve",
            "vise.on_tick",
        ] {
            assert!(BODY.contains(name), "{name}");
        }
        assert_eq!(BODY.matches("vise.log(").count(), 1);
    }
}
