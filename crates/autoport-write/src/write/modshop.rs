//! The cars' own catalogue items as VISE's mod shop items.
//!
//! Valet's `[item]` and `[part<n>]` ([`Car::items`]) go in one `modshop/<car>.modshop.json` per
//! car, whose `items` rows VISE copies from a stock item into the game's item, price and unlock
//! files at startup (VISE #792, 1.3.0, `docs/modshop-items.md`).
//!
//! An `[item]` row is `{ item, copy, prices, kit }`, a `[part<n>]` row `{ item, copy, kit }` with
//! its `part` as `kit`; `prices` is left out when the car gives none, and VISE then copies `copy`'s
//! price rows. The game's index of internal names is not a file VISE edits, so a new item is not in
//! it (`write/valet.rs` says so).

use std::collections::{BTreeMap, BTreeSet};

use autoport_ir::ir::Car;
use autoport_ir::ir::valet::Item;

/// The package folder VISE reads `*.modshop.json` files from, and the files' extension.
pub const DIR: &str = "modshop";
const EXT: &str = ".modshop.json";
/// Where the files are kept in the cache to be staged.
pub const CACHE: &str = "modshop";
const SCHEMA: &str = "vise.modshop.v1";
/// VISE's most items in one file.
const MAX_ITEMS: usize = 64;
/// VISE's longest mod id (`mod_package.hpp` `valid_package_id`).
const MAX_ID: usize = 64;
/// What the files' ids start with, before the car's name: VISE refuses a second file of one id.
const ID: &str = "autoport.";

/// Files by their path in the package.
pub type Files = BTreeMap<String, Vec<u8>>;

/// A code as VISE takes it: `0x` and 8 hex digits.
fn code(c: u32) -> String {
    format!("0x{c:08x}")
}

/// Whether VISE takes `id` as a mod id: 1 to 64 ASCII letters, digits, `.`, `_` or `-`, a letter or
/// digit first, no `..` and no `.` last.
fn valid_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !id.contains("..")
        && !id.ends_with('.')
}

/// The `items` row of `i`.
fn row(i: &Item) -> serde_json::Value {
    let mut row = serde_json::json!({
        "item": code(i.code),
        "copy": code(i.copy),
        "kit": code(i.kit),
    });
    if let (Some(prices), Some(object)) = (i.prices, row.as_object_mut()) {
        object.insert("prices".to_owned(), code(prices).into());
    }
    row
}

/// The mod shop files of `cars`: one per car with catalogue items.
///
/// An item VISE would refuse with the file (its code the same as its `copy` or `prices`, or as an
/// earlier item's of the car, or past 64) is left out, said; a car whose name makes no mod id gets
/// no file, said.
#[must_use]
pub fn files(cars: &[Car]) -> Files {
    let mut out = Files::new();
    for car in cars.iter().filter(|c| !c.items.is_empty()) {
        let id = format!("{ID}{}", car.id);
        if !valid_id(&id) {
            tracing::warn!(
                car = %car.id,
                reason = "its name makes no mod id VISE takes",
                "catalogue items left out"
            );
            continue;
        }
        let mut seen = BTreeSet::new();
        let mut rows = Vec::new();
        for i in &car.items {
            let why = if i.code == i.copy || i.prices == Some(i.code) {
                Some("it is a copy of itself")
            } else if !seen.insert(i.code) {
                Some("an earlier item has its code")
            } else if rows.len() >= MAX_ITEMS {
                Some("past VISE's 64 items")
            } else {
                None
            };
            match why {
                Some(why) => tracing::warn!(
                    car = %car.id,
                    reason = why,
                    "[{}] {}: left out",
                    i.section,
                    i.id
                ),
                None => rows.push(row(i)),
            }
        }
        if rows.is_empty() {
            continue;
        }
        let json = serde_json::json!({
            "schema": SCHEMA,
            "id": id,
            "items": rows,
        });
        out.insert(
            format!("{DIR}/{}{EXT}", car.id),
            json.to_string().into_bytes(),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::ir::{Format, Kind, Origin};

    fn item(section: &str, code: u32, copy: u32) -> Item {
        Item {
            section: section.to_owned(),
            id: section.to_owned(),
            code,
            copy,
            prices: None,
            kit: 7,
            fault: None,
        }
    }

    fn car(name: &str, items: Vec<Item>) -> Car {
        let from = Origin {
            format: Some(Format::S21),
            path: "p".into(),
            label: "P".into(),
            pack: String::new(),
        };
        let mut car = Car::new(name, Kind::AddOn { donor: None }, from);
        car.items = items;
        car
    }

    #[test]
    fn each_car_s_items_are_one_file() {
        let mut first = item("item", 0xaa26_7395, 0x6f41_c811);
        first.prices = Some(0x8921_8095);
        let cars = [
            car(
                "sl63",
                vec![first, item("part1", 1, 2), item("part2", 1, 3)],
            ),
            car("none", Vec::new()),
        ];
        // the second item of one code is left out
        let shop = files(&cars);
        let [(path, bytes)] = shop.iter().collect::<Vec<_>>()[..] else {
            panic!("{:?}", shop.keys());
        };
        assert_eq!(path, "modshop/sl63.modshop.json");
        let json: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "schema": "vise.modshop.v1",
                "id": "autoport.sl63",
                "items": [
                    { "item": "0xaa267395", "copy": "0x6f41c811", "prices": "0x89218095", "kit": "0x00000007" },
                    { "item": "0x00000001", "copy": "0x00000002", "kit": "0x00000007" },
                ]
            })
        );
    }

    #[test]
    fn an_item_vise_refuses_is_left_out() {
        assert!(files(&[car("c", vec![item("item", 5, 5)])]).is_empty());
        assert!(valid_id("autoport.sl63_x-1"));
        assert!(!valid_id("autoport..x") && !valid_id(".x") && !valid_id("x.") && !valid_id("a b"));
    }
}
