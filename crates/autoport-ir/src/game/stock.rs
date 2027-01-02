//! The game's own vehicle models (1.0.2.1), from the vendored list in `vehicles.rs`.

use crate::game::vehicles::{VEHICLES, vehicle_by_model};

/// `true` for a stock model name (any case).
#[must_use]
pub fn is_stock(model: &str) -> bool {
    vehicle_by_model(&model.to_ascii_lowercase()).is_some()
}

/// The stock model's display name, as the game shows it.
#[must_use]
pub fn display_name(model: &str) -> Option<&'static str> {
    vehicle_by_model(&model.to_ascii_lowercase()).map(|v| v.name)
}

pub fn models() -> impl Iterator<Item = &'static str> {
    VEHICLES.iter().map(|v| v.model)
}

#[must_use]
pub const fn count() -> usize {
    VEHICLES.len()
}

/// The name of the resource with key `key`.
///
/// It is a stock model name (`<model>`, `_hi`, `_mid`, `_lo`), else a leading `_`-separated part of
/// one of the pack's file names, with or without those suffixes (`elegy_aerial_histr_01_1139c4ed80`
/// -> `elegy_aerial_histr_01_hi`), whichever hashes to `key`.
#[must_use]
pub fn resource_name<'a>(key: u64, stems: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let hit = |n: &str| crate::hash::name_hash(n) == key;
    for model in models() {
        for suffix in ["", "_hi", "_mid", "_lo"] {
            let n = format!("{model}{suffix}");
            if hit(&n) {
                return Some(n);
            }
        }
    }
    for stem in stems {
        let stem = stem.to_ascii_lowercase();
        let mut cut = stem.len();
        loop {
            for suffix in ["", "_hi", "_mid", "_lo"] {
                let n = format!("{}{suffix}", &stem[..cut]);
                if hit(&n) {
                    return Some(n);
                }
            }
            match stem[..cut].rfind('_') {
                Some(i) => cut = i,
                None => break,
            }
        }
    }
    None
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

    #[test]
    fn names_resources() {
        let key = crate::hash::name_hash;
        assert_eq!(
            resource_name(key("elegy_hi"), []).as_deref(),
            Some("elegy_hi")
        );
        assert_eq!(
            resource_name(
                key("elegy_aerial_histr_01"),
                ["elegy_aerial_histr_01_1139c4dd80"]
            )
            .as_deref(),
            Some("elegy_aerial_histr_01")
        );
        assert_eq!(
            resource_name(key("nothing_known"), ["levels_10d51bd010"]),
            None
        );
    }
}
