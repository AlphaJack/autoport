//! A Vehicle Forge installed add-on's own edits, put in its car copy.
//!
//! Its `handlingOverrides` are set in the handling record `car copy` clones from its donor, its
//! names in the copy's labels. They come decoded, as the IR's [`ForgeEdits`] (`read/forge.rs`
//! `edits` reads the manifest).

use std::collections::BTreeMap;

use vicerpf_cars::newcar::{WHEEL_HEADER, without_items};

use crate::write::bikepack::set_handling;
use autoport_ir::error::HandlingError;
use autoport_ir::ir::{ForgeEdits, WheelHeader};
use autoport_ir::names::FORGE_MANIFEST;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The fields don't go in the copy's handling record (a Vehicle Forge add-on's
    /// `handlingOverrides`, a Vehicle Workshop package's `rvr-ground.txt` and `rvr-vtol.txt`).
    #[error("its own handling values: {0}")]
    Handling(#[source] HandlingError),
    /// The copy's labels don't read.
    #[error("{FORGE_MANIFEST}: {0}", FORGE_MANIFEST = FORGE_MANIFEST)]
    Json(#[source] serde_json::Error),
    /// The copy's class file does not read.
    #[error("{FORGE_MANIFEST}: the class file: {0:#}", FORGE_MANIFEST = FORGE_MANIFEST)]
    Class(#[source] anyhow::Error),
}

/// The copy's class file (`car copy`'s `<car>/vehicleclass.zmt`): the car's component catalogue,
/// its body and wheel header under the car's name.
const CLASS_FILE: &str = "/vehicleclass.zmt";

/// `edits` put in the copy's files.
///
/// The handling values go in its handling patch, the names in its American English labels,
/// which stand for every language's, and the donor's wheel header comes out of its class file
/// when Vehicle Forge binds none.
///
/// # Errors
/// The copied record has no such field, or the copy's labels or class file don't read.
pub fn apply(files: &mut BTreeMap<String, Vec<u8>>, edits: &ForgeEdits) -> Result<(), Error> {
    set_handling(files, &edits.handling).map_err(Error::Handling)?;
    if edits.wheel_header == WheelHeader::Off {
        for (_, bytes) in files.iter_mut().filter(|(at, _)| at.ends_with(CLASS_FILE)) {
            *bytes = without_items(bytes, WHEEL_HEADER).map_err(Error::Class)?;
        }
    }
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
    use autoport_read::read::forge::{self as read, Manifest, handling_fields};

    #[test]
    fn names_only_vehicle_forge_s_fields() {
        let mut files = BTreeMap::new();
        let edits = |m: &[u8]| read::edits(&Manifest::read(m).unwrap());
        let none = edits(br#"{"modelId":"x"}"#).unwrap();
        assert_eq!(none.texts, None);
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
