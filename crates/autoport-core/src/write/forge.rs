//! A Vehicle Forge installed add-on's own edits, put in its car copy.
//!
//! Its `handlingOverrides` are set in the handling record `car copy` clones from its donor, its
//! names in the copy's labels. They come decoded, as the IR's [`ForgeEdits`] (`read/forge.rs`
//! `edits` reads the manifest).

use std::collections::BTreeMap;
use std::fmt;

use crate::error::HandlingError;
use crate::ir::ForgeEdits;
use crate::names::FORGE_MANIFEST;
use crate::write::bikepack::set_handling;

#[derive(Debug)]
pub enum Error {
    /// The fields don't go in the copy's handling record.
    Handling(HandlingError),
    /// The copy's labels don't read.
    Json(serde_json::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Handling(e) => write!(f, "{FORGE_MANIFEST}: handlingOverrides: {e}"),
            Self::Json(e) => write!(f, "{FORGE_MANIFEST}: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// `edits` put in the copy's files: the handling values in its handling patch, the names in its
/// American English labels, which stand for every language's.
///
/// # Errors
/// The copied record has no such field, or the copy's labels don't read.
pub fn apply(files: &mut BTreeMap<String, Vec<u8>>, edits: &ForgeEdits) -> Result<(), Error> {
    set_handling(files, &edits.handling).map_err(Error::Handling)?;
    let Some(texts) = &edits.texts else {
        return Ok(());
    };
    let at = crate::write::carcopy::labels::english();
    let mut table: serde_json::Map<String, serde_json::Value> = match files.get(&at) {
        Some(b) => serde_json::from_slice(b).map_err(Error::Json)?,
        None => serde_json::Map::new(),
    };
    for (key, text) in texts {
        table.insert(key.clone(), text.clone().into());
    }
    files.insert(at, serde_json::to_vec_pretty(&table).map_err(Error::Json)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::forge::{self as read, Manifest, handling_fields};

    #[test]
    fn names_only_vehicle_forge_s_fields() {
        let mut files = BTreeMap::new();
        let edits = |m: &[u8]| read::edits(&Manifest::read(m).unwrap());
        let none = edits(br#"{"modelId":"x"}"#).unwrap();
        assert!(none.handling.is_empty());
        apply(&mut files, &none).unwrap();
        let other = br#"{"handlingOverrides":{"fTopSpeed":1.0}}"#;
        assert!(matches!(edits(other), Err(read::Error::Field(_))));
        let text = br#"{"handlingOverrides":{"fMass":"heavy"}}"#;
        assert!(matches!(edits(text), Err(read::Error::Field(_))));
        let mass = edits(br#"{"handlingOverrides":{"fMass":1500}}"#).unwrap();
        assert!(matches!(
            apply(&mut files, &mass),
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
