//! A Vehicle Forge installed add-on's own edits, put in its car copy.
//!
//! Its `handlingOverrides` are set in the handling record `car copy` clones from its donor, its
//! names in the copy's labels; [`crate::read::forge`] reads the manifest.

use std::collections::BTreeMap;

use crate::names::ForgeKey;
use crate::read::forge::{Error, Manifest, handling_fields, labels};
use crate::write::bikepack::set_handling;

/// The handling values of `manifest`'s `handlingOverrides` set in the copy's handling patch among
/// `files`. How many fields.
///
/// # Errors
/// A field is not one Vehicle Forge sets, or the copied record has no
/// such field.
pub fn handling(
    files: &mut BTreeMap<String, Vec<u8>>,
    manifest: &Manifest,
) -> Result<usize, Error> {
    let values = handling_fields(manifest)?;
    set_handling(files, &values).map_err(Error::Handling)?;
    Ok(manifest
        .get(ForgeKey::HandlingOverrides)
        .as_object()
        .map_or(0, serde_json::Map::len))
}

/// The package's own names ([`labels`]) put in the copy's American English labels among `files`,
/// which stand for every language's. How many texts.
///
/// # Errors
/// Its names are not Vehicle Forge's, or the copy's labels don't read.
pub fn texts(files: &mut BTreeMap<String, Vec<u8>>, manifest: &Manifest) -> Result<usize, Error> {
    let Some(names) = labels::names(manifest)? else {
        return Ok(0);
    };
    let at = crate::write::carcopy::labels::english();
    let mut table: serde_json::Map<String, serde_json::Value> = match files.get(&at) {
        Some(b) => serde_json::from_slice(b).map_err(Error::Json)?,
        None => serde_json::Map::new(),
    };
    let texts = names.texts();
    for (key, text) in &texts {
        table.insert(key.clone(), text.clone().into());
    }
    files.insert(at, serde_json::to_vec_pretty(&table).map_err(Error::Json)?);
    Ok(texts.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::HandlingError;

    #[test]
    fn names_only_vehicle_forge_s_fields() {
        let mut files = BTreeMap::new();
        let set = |files: &mut _, m: &[u8]| handling(files, &Manifest::read(m).unwrap());
        assert_eq!(set(&mut files, br#"{"modelId":"x"}"#).unwrap(), 0);
        let other = br#"{"handlingOverrides":{"fTopSpeed":1.0}}"#;
        assert!(matches!(set(&mut files, other), Err(Error::Field(_))));
        let text = br#"{"handlingOverrides":{"fMass":"heavy"}}"#;
        assert!(matches!(set(&mut files, text), Err(Error::Field(_))));
        let mass = br#"{"handlingOverrides":{"fMass":1500}}"#;
        assert!(matches!(
            set(&mut files, mass),
            Err(Error::Handling(HandlingError::NoPatch))
        ));
        let raise = serde_json::json!({"handlingOverrides": {"fSuspensionRaise": 0.5}});
        let paths: Vec<String> = handling_fields(&Manifest::from(raise))
            .unwrap()
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(paths, ["a7494918[0].72d22009", "a7494918[1].72d22009"]);
    }
}
