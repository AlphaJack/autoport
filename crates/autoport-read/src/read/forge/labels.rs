//! A Vehicle Forge package's own names (`labelVersion` 1).
//!
//! The texts of `identity`, checked against the package's `localization` as Vehicle Forge does (`vehicle_runtime/library.py`
//! `verified_labels`, `compiler/identity_text.py` `labels` and `model_label`).
//!
//! Two keys, `vsdk_name_<model>` and `vsdk_make_<model>` (Jenkins one-at-a-time): the copied model
//! row's fields `gameName` and `vehicleMakeName` get them (`vehicleMakeName` 0 without a make, as
//! `startup_family.py` `extend` does), and every language's text table their texts.

use serde_json::Value;

use super::json::field;
use super::{Error, Manifest};
use autoport_ir::hash::joaat_exact;
use autoport_ir::ir::catalogue::{Rows, Set, Value as Field};
use autoport_ir::names::ForgeKey;

/// The label version Vehicle Forge writes.
const VERSION: u64 = 1;
/// The keys' stems, and the model row's fields that take them.
const NAME_KEY: (&str, &str) = ("vsdk_name_", "gameName");
const MAKE_KEY: (&str, &str) = ("vsdk_make_", "vehicleMakeName");
/// The longest text, in bytes, and the character a text may not hold besides control ones.
const LONGEST: usize = 255;
const NO: char = '~';

/// A package's names: the text label (`vsdk_..._<model>`) and its text, name first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Names {
    pub name: (String, String),
    pub make: (String, String),
}

/// How a label cuts the make off the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// By its words.
    Words,
    /// By its length, as early packages did.
    Length,
}

/// Whether an identity value may be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Presence {
    Required,
    /// Missing reads as empty.
    Optional,
}

/// A model's identity as its package gives it.
#[derive(Clone, Copy)]
struct Identity<'a> {
    name: &'a str,
    make: &'a str,
    year: &'a str,
}

/// The name of `identity` without a leading make, cut off by `cut`, with ` (<year>)`
/// (`model_label`). Case is compared lowercased (Python's `casefold` differs from it for a few
/// letters, such as the German sharp s).
fn model_label(identity: Identity<'_>, cut: Cut) -> String {
    let Identity { name, make, year } = identity;
    let name = name.trim();
    let prefixed = !make.is_empty()
        && name
            .to_lowercase()
            .starts_with(&format!("{} ", make.to_lowercase()));
    let mut label = if !prefixed {
        name.to_owned()
    } else if cut == Cut::Length {
        let rest: String = name.chars().skip(make.chars().count()).collect();
        rest.trim().to_owned()
    } else {
        let words = make.matches(' ').count() + 2;
        name.splitn(words, ' ')
            .last()
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    if !year.is_empty() && !label.ends_with(&format!("({year})")) {
        label = format!("{label} ({year})");
    }
    label
}

/// The names of `m`, a `package.json`, when it has its own.
///
/// # Errors
/// The version is not 1, `identity` does not read, a text is too long or holds a control
/// character or `~`, or `localization` is neither rendering of `identity`.
pub fn names(m: &Manifest) -> Result<Option<Names>, Error> {
    let version = m.get(ForgeKey::LabelVersion);
    if version.is_null() {
        return Ok(None);
    }
    let refused = || Error::Edit(ForgeKey::LabelVersion);
    if version.as_u64() != Some(VERSION) {
        return Err(refused());
    }
    let id = m.get(ForgeKey::ModelId).as_str().ok_or_else(refused)?;
    let identity = m.get(ForgeKey::Identity);
    let text = |k: ForgeKey, presence: Presence| match field(identity, k) {
        Value::Null if presence == Presence::Optional => Some(""),
        v => v.as_str(),
    };
    let (Some(name), Some(make), Some(year)) = (
        text(ForgeKey::Name, Presence::Required),
        text(ForgeKey::Manufacturer, Presence::Required),
        text(ForgeKey::ModelYear, Presence::Optional),
    ) else {
        return Err(Error::Edit(ForgeKey::Identity));
    };
    let make = make.trim();
    let render = |cut| Names {
        name: (
            format!("{}{id}", NAME_KEY.0),
            model_label(Identity { name, make, year }, cut),
        ),
        make: (format!("{}{id}", MAKE_KEY.0), make.to_owned()),
    };
    let stored = |n: &Names| {
        let mut want = serde_json::Map::new();
        for (key, text) in [&n.name, &n.make] {
            want.insert(format!("{:08x}", joaat_exact(key)), text.clone().into());
        }
        m.get(ForgeKey::Localization).as_object() == Some(&want)
    };
    let names = [render(Cut::Words), render(Cut::Length)]
        .into_iter()
        .find(stored)
        .ok_or(Error::Edit(ForgeKey::Localization))?;
    for (_, t) in [&names.name, &names.make] {
        if t.len() > LONGEST || t.chars().any(|c| c.is_control() || c == NO) {
            return Err(Error::Edit(ForgeKey::Identity));
        }
    }
    Ok(Some(names))
}

impl Names {
    /// The model row's fields: the name's key, and the make's when there is a make.
    #[must_use]
    pub fn sets(&self) -> [Set; 2] {
        let make = if self.make.1.is_empty() {
            0
        } else {
            joaat_exact(&self.make.0)
        };
        [(NAME_KEY.1, joaat_exact(&self.name.0)), (MAKE_KEY.1, make)].map(|(field, key)| Set {
            rows: Rows::Model,
            field: field.to_owned(),
            value: Field::Hash(key),
        })
    }

    /// The texts that go in the text tables: those not empty.
    #[must_use]
    pub fn texts(&self) -> Vec<(String, String)> {
        [&self.name, &self.make]
            .into_iter()
            .filter(|(_, t)| !t.is_empty())
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(identity: &Value, stored: &[(&str, &str)]) -> Manifest {
        let localization: serde_json::Map<String, Value> = stored
            .iter()
            .map(|(k, t)| (format!("{:08x}", joaat_exact(k)), (*t).into()))
            .collect();
        Manifest::from(
            serde_json::json!({"modelId": "mycar", "labelVersion": 1, "identity": identity,
            "localization": localization}),
        )
    }

    #[test]
    fn labels_as_vehicle_forge_renders_them() {
        assert_eq!(
            model_label(
                Identity {
                    name: "Annis Remus",
                    make: "Annis",
                    year: "1993",
                },
                Cut::Words
            ),
            "Remus (1993)"
        );
        assert_eq!(
            model_label(
                Identity {
                    name: "Remus (1993)",
                    make: "Annis",
                    year: "1993",
                },
                Cut::Words
            ),
            "Remus (1993)"
        );
        assert_eq!(
            model_label(
                Identity {
                    name: "Grotti X Y",
                    make: "Grotti X",
                    year: "",
                },
                Cut::Words
            ),
            "Y"
        );
        assert_eq!(
            model_label(
                Identity {
                    name: "Grotti  Y",
                    make: "Grotti",
                    year: "",
                },
                Cut::Length
            ),
            "Y"
        );
        let identity = serde_json::json!({"name": "Annis Remus", "manufacturer": "Annis",
            "modelYear": "1993"});
        let m = package(
            &identity,
            &[
                ("vsdk_name_mycar", "Remus (1993)"),
                ("vsdk_make_mycar", "Annis"),
            ],
        );
        let n = names(&m).unwrap().unwrap();
        assert_eq!(n.name, ("vsdk_name_mycar".into(), "Remus (1993)".into()));
        assert_eq!(
            n.sets()[1].value,
            Field::Hash(joaat_exact("vsdk_make_mycar"))
        );
        assert_eq!(n.texts().len(), 2);
        let none = Manifest::from(serde_json::json!({"modelId": "x"}));
        assert_eq!(names(&none).unwrap(), None);
    }

    #[test]
    fn no_make_no_make_key_and_stored_texts_must_match() {
        let identity = serde_json::json!({"name": "Thing", "manufacturer": " "});
        let m = package(
            &identity,
            &[("vsdk_name_mycar", "Thing"), ("vsdk_make_mycar", "")],
        );
        let n = names(&m).unwrap().unwrap();
        assert_eq!(n.sets()[1].value, Field::Hash(0));
        assert_eq!(
            n.texts(),
            [("vsdk_name_mycar".to_owned(), "Thing".to_owned())]
        );
        let other = package(
            &identity,
            &[("vsdk_name_mycar", "Other"), ("vsdk_make_mycar", "")],
        );
        assert!(names(&other).is_err());
        let tilde = serde_json::json!({"name": "a~b", "manufacturer": ""});
        let m = package(
            &tilde,
            &[("vsdk_name_mycar", "a~b"), ("vsdk_make_mycar", "")],
        );
        assert!(names(&m).is_err());
    }
}
