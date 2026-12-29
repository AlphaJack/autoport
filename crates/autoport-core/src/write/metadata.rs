//! `cars-metadata.json` in Autoport's data folder: which of the title's cars a loaded pack
//! replaces.
//!
//! Once add-ons load, also which it adds. It is for other mods that keep their own list of the
//! title's cars. Rewritten at every start; a car no pack changes is not listed.

use serde_json::{Value, json};

use crate::model::Pack;
use crate::names::CarsKey;
use crate::plan::At;

pub const FILE: &str = "cars-metadata.json";

/// The document for the components that loaded, highest priority first. A model changed by two
/// of them is listed once, for the first (the plan keeps only one anyway).
#[must_use]
pub fn render(packs: &[Pack], loaded: &[At]) -> String {
    let mut cars: Vec<Value> = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for at in loaded {
        let pack = &packs[at.pack];
        let c = &pack.components[at.component];
        let models = c.replaces.iter().map(|m| (m, "replacement"));
        let models = models.chain(c.adds.iter().map(|m| (m, "addon")));
        for (model, kind) in models {
            // Part names (`buffalo6_bonnet_01`) are not cars; a replacement names a stock model.
            let stock = crate::read::stock::display_name(model);
            if (kind == "replacement" && stock.is_none()) || !seen.insert(model.clone()) {
                continue;
            }
            cars.push(json!({
                (CarsKey::Model.as_str()): model,
                (CarsKey::Kind.as_str()): kind,
                (CarsKey::StockName.as_str()): stock,
                (CarsKey::Pack.as_str()): pack.id,
                (CarsKey::Label.as_str()): c.label,
                (CarsKey::Format.as_str()): c.format.to_string(),
            }));
        }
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
    use crate::model::{Component, Format};

    #[test]
    fn lists_stock_models_once() {
        let mut a = Component::new(Format::ViseStream, "a".into(), "a");
        a.replaces = vec!["comet7".into(), "comet7_bonnet_01".into()];
        let mut b = Component::new(Format::RangeDat, "b".into(), "b");
        b.replaces = vec!["comet7".into()];
        let pack = Pack {
            id: "p.zip".into(),
            root: "p".into(),
            components: vec![a, b],
            skipped: Vec::new(),
            errors: Vec::new(),
        };
        let at = |component| At { pack: 0, component };
        let doc: Value = serde_json::from_str(&render(&[pack], &[at(0), at(1)])).unwrap();
        let cars = doc["cars"].as_array().unwrap();
        assert_eq!(cars.len(), 1);
        assert_eq!(cars[0]["model"], "comet7");
        assert_eq!(cars[0]["label"], "a");
        assert!(cars[0]["stock_name"].is_string());
    }
}
