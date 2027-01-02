//! `cars-metadata.json` in Autoport's data folder: which of the game's cars a loaded pack
//! replaces.
//!
//! Once add-ons load, also which it adds. It is for other mods that keep their own list of the
//! game's cars. Rewritten at every start; a car no pack changes is not listed.

use serde_json::{Value, json};

use autoport_ir::game;
use autoport_ir::ir::{Car, Kind};
use autoport_ir::names::CarsKey;

pub const FILE: &str = "cars-metadata.json";

/// The document for the cars that loaded, highest priority first (`autoport_core::plan::Plan::listed`).
///
/// A model changed by two of them is listed once, for the first (the plan keeps only one anyway).
#[must_use]
pub fn render(loaded: &[&Car]) -> String {
    let mut cars: Vec<Value> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for car in loaded {
        let (model, kind) = match &car.kind {
            Kind::Replace { stock } => (stock.as_str(), "replacement"),
            Kind::AddOn { .. } => (car.id.as_str(), "addon"),
            _ => continue,
        };
        // Part names (`buffalo6_bonnet_01`) are not cars; a replacement names a stock model.
        let stock = game::stock::display_name(model);
        if (kind == "replacement" && stock.is_none()) || !seen.insert(model.to_owned()) {
            continue;
        }
        cars.push(json!({
            (CarsKey::Model.as_str()): model,
            (CarsKey::Kind.as_str()): kind,
            (CarsKey::StockName.as_str()): stock,
            (CarsKey::Pack.as_str()): car.from.pack,
            (CarsKey::Label.as_str()): car.from.label,
            (CarsKey::Format.as_str()): car.from.format.as_ref().map_or_else(String::new, ToString::to_string),
        }));
    }
    let doc = json!({
        (CarsKey::Schema.as_str()): "autoport.cars.v1",
        (CarsKey::Generator.as_str()): format!("Autoport {}", env!("CARGO_PKG_VERSION")),
        (CarsKey::Cars.as_str()): cars,
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default() + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::ir::Format;
    use autoport_read::model::Component;
    use autoport_read::read::cars::CarOf;

    #[test]
    fn lists_stock_models_once() {
        let mut a = Component::new(Format::ViseStream, "a".into(), "a");
        a.replaces = vec!["comet7".into(), "comet7_bonnet_01".into()];
        let mut b = Component::new(Format::RangeDat, "b".into(), "b");
        b.replaces = vec!["comet7".into()];
        let cars: Vec<Car> = [a, b]
            .iter()
            .flat_map(|c| Car::in_pack("p.zip", c))
            .collect();
        let cars: Vec<&Car> = cars.iter().collect();
        let doc: Value = serde_json::from_str(&render(&cars)).unwrap();
        let cars = doc["cars"].as_array().unwrap();
        assert_eq!(cars.len(), 1);
        assert_eq!(cars[0]["model"], "comet7");
        assert_eq!(cars[0]["label"], "a");
        assert_eq!(cars[0]["pack"], "p.zip");
        assert!(cars[0]["stock_name"].is_string());
    }
}
