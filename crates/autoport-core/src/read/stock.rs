//! The title's own vehicle models (1.0.2.1), from the vendored list in `vehicles.rs`.

use crate::read::vehicles::{VEHICLES, vehicle_by_model};

/// `true` for a stock model name (any case).
#[must_use]
pub fn is_stock(model: &str) -> bool {
    vehicle_by_model(&model.to_ascii_lowercase()).is_some()
}

/// The stock model's display name, as the title shows it.
#[must_use]
pub fn display_name(model: &str) -> Option<&'static str> {
    vehicle_by_model(&model.to_ascii_lowercase()).map(|v| v.name)
}

pub fn models() -> impl Iterator<Item = &'static str> {
    VEHICLES.iter().map(|v| v.model)
}

#[must_use]
pub fn count() -> usize {
    VEHICLES.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_and_our_hash_agree() {
        assert!(is_stock("comet7") && is_stock("Lectro") && !is_stock("bmw320d"));
        assert_eq!(display_name("comet7"), Some("Pfister Comet S2"));
        let differ: Vec<_> = VEHICLES
            .iter()
            .filter(|v| crate::hash::name_hash(v.model) != v.key)
            .map(|v| v.model)
            .collect();
        assert_eq!(differ, Vec::<&str>::new());
    }
}
