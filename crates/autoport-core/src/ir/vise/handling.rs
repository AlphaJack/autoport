//! A `clone` row of the handling list (VISE 1.3.0, `plugins/vise-vfs/README.md`, "Clones"): the
//! stock vehicle's handling item under a new name, with numbers set by `<record type>/<path>`, in
//! place of a handling row the package builds from the game.

use super::{CLONE_KEY, CLONE_SET_NAME, CLONE_SETS, clone_name, object_or_new};
use crate::ir::HandlingField;

/// The table of the clone.
const HANDLING_TABLE: &str = "handling";
/// Hex digits of a record type or a field's name hash in a path.
const HASH_DIGITS: usize = 8;

/// `fields` as what a handling clone sets: each field by `0x<record type>/0x<name>.0x<name>`, with
/// one number. `None` when a field is not one a clone sets: a path with a list index or a name
/// that is no 8-digit hash, more than one number, or more fields than a clone takes.
#[must_use]
pub fn handling_set(fields: &[HandlingField]) -> Option<Vec<(String, f32)>> {
    if fields.len() > CLONE_SETS {
        return None;
    }
    let mut out: Vec<(String, f32)> = Vec::with_capacity(fields.len());
    for f in fields {
        let [value] = f.values.as_slice() else {
            return None;
        };
        let mut path = Vec::new();
        for step in f.path.split('.') {
            let hash = step.len() == HASH_DIGITS && step.bytes().all(|b| b.is_ascii_hexdigit());
            if !hash {
                return None;
            }
            path.push(format!("0x{}", step.to_ascii_lowercase()));
        }
        let name = format!("0x{:08x}/{}", f.record, path.join("."));
        if name.len() > CLONE_SET_NAME || out.iter().any(|(n, _)| *n == name) {
            return None;
        }
        out.push((name, *value));
    }
    Some(out)
}

/// The manifest `manifest` (none: a new one) with a clone of `from`'s handling item as `to`, with
/// `set`, after its other clones; none when `manifest` is no JSON object, a name is none a clone
/// takes, or a number is not finite.
#[must_use]
pub fn with_handling_clone(
    manifest: Option<&[u8]>,
    from: &str,
    to: &str,
    set: &[(String, f32)],
) -> Option<Vec<u8>> {
    if !clone_name(from) || !clone_name(to) || from == to {
        return None;
    }
    let mut json = object_or_new(manifest)?;
    let mut row = serde_json::Map::new();
    row.insert("table".to_owned(), HANDLING_TABLE.into());
    row.insert("from".to_owned(), from.into());
    row.insert("as".to_owned(), to.into());
    if !set.is_empty() {
        let mut values = serde_json::Map::new();
        for (name, v) in set {
            let n = serde_json::Number::from_f64(f64::from(*v))?;
            values.insert(name.clone(), n.into());
        }
        row.insert("set".to_owned(), values.into());
    }
    let clones = json
        .entry(CLONE_KEY)
        .or_insert_with(|| serde_json::Value::Array(Vec::new()));
    clones.as_array_mut()?.push(row.into());
    Some(serde_json::Value::Object(json).to_string().into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(record: u32, path: &str, values: Vec<f32>) -> HandlingField {
        HandlingField {
            record,
            path: path.into(),
            values,
        }
    }

    #[test]
    fn plain_fields_are_set_by_record_and_path() {
        let set = handling_set(&[field(0xB4E0_F8B0, "23762435", vec![1450.0])]).unwrap();
        assert_eq!(set, [("0xb4e0f8b0/0x23762435".to_owned(), 1450.0)]);
        // a list index, several numbers: no clone takes them
        assert_eq!(
            handling_set(&[field(0xC746_F5ED, "a7494918[0].72d22009", vec![0.1])]),
            None
        );
        assert_eq!(handling_set(&[field(1, "23762435", vec![1.0, 2.0])]), None);
    }

    #[test]
    fn the_clone_goes_after_the_others() {
        let m = br#"{"schema":"vise.table_merge.v1","clone":[{"table":"register","from":"a","as":"b"}]}"#;
        let set = [("0xb4e0f8b0/0x23762435".to_owned(), 1450.0)];
        let json: serde_json::Value =
            serde_json::from_slice(&with_handling_clone(Some(m), "a", "b", &set).unwrap()).unwrap();
        assert_eq!(
            json["clone"][1],
            serde_json::json!({ "table": "handling", "from": "a", "as": "b",
                                "set": { "0xb4e0f8b0/0x23762435": 1450.0 } })
        );
        assert_eq!(with_handling_clone(Some(m), "a", "a", &[]), None);
    }
}
