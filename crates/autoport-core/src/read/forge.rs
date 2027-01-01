//! A Vehicle Forge installed add-on's own edits (`package.json`).
//!
//! Its `handlingOverrides` are set in the handling record `car copy` clones from its donor; its
//! catalogue values ([`catalogue`]) in its rows of the vehicle catalogue, by field name.
//!
//! Vehicle Forge names each value by its own field name and writes it at a fixed place of its
//! handling table (`compiler/handling_catalog.py`, `FIELDS`: a pool and an offset). Each place is
//! a named field of the table's schema, found once on 1.0.2.1's `vehiclehandling` (the one
//! Vehicle Forge checks by SHA-256): the pool's record type and the field at that offset. Here
//! they are kept by those names only, and set as a `.bikepack`'s handling values are.

use std::collections::BTreeMap;
use std::fmt;

use serde_json::Value as Json;

use crate::ir::{self, ForgeEdits, HandlingField};
use crate::names::{ForgeKey, HandlingName, Name as _};

use crate::ir::catalogue::{Rows, Set, Value};
use json::field;

pub mod checks;
pub mod json;
pub mod labels;
pub mod update;

/// The file of an installed add-on.
pub use crate::names::FORGE_MANIFEST as MANIFEST;

#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    /// A field Vehicle Forge's `FIELDS` doesn't have, or a value that is not a number.
    Field(String),
    /// A catalogue edit of a value Vehicle Forge does not write.
    Edit(ForgeKey),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{MANIFEST}: {e}"),
            Self::Field(k) => write!(
                f,
                "{MANIFEST}: handlingOverrides {k}: not a field Vehicle Forge sets, or not a number"
            ),
            Self::Edit(k) => write!(f, "{MANIFEST}: {k}: not a value Vehicle Forge writes"),
        }
    }
}

impl std::error::Error for Error {}

/// A `package.json`, read once: its values by key, and the keys no [`ForgeKey`] names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Manifest {
    values: BTreeMap<ForgeKey, Json>,
    other: Vec<String>,
}

/// What a key the manifest does not have reads as.
static NULL: Json = Json::Null;

impl Manifest {
    /// The manifest in `bytes`.
    ///
    /// # Errors
    /// It is not JSON.
    pub fn read(bytes: &[u8]) -> Result<Self, Error> {
        serde_json::from_slice::<Json>(bytes)
            .map(Self::from)
            .map_err(Error::Json)
    }

    /// The value of `key`; null when the manifest has none.
    #[must_use]
    pub fn get(&self, key: ForgeKey) -> &Json {
        self.values.get(&key).unwrap_or(&NULL)
    }

    /// The keys it has of [`ForgeKey`].
    pub fn keys(&self) -> impl Iterator<Item = ForgeKey> {
        self.values.keys().copied()
    }

    /// The keys it has that no [`ForgeKey`] names.
    #[must_use]
    pub fn other(&self) -> &[String] {
        &self.other
    }
}

/// An object's keys; anything else has none.
impl From<Json> for Manifest {
    fn from(json: Json) -> Self {
        let mut m = Self::default();
        let Json::Object(map) = json else {
            return m;
        };
        for (k, v) in map {
            match ForgeKey::of(&k) {
                Some(key) => {
                    m.values.insert(key, v);
                }
                None => m.other.push(k),
            }
        }
        m
    }
}

/// `manifest`'s `handlingOverrides` (a `package.json`), as fields of the handling records.
///
/// # Errors
/// A field is not one Vehicle Forge sets, or its value not a number.
pub fn handling_fields(manifest: &Manifest) -> Result<Vec<HandlingField>, Error> {
    let mut values = Vec::new();
    let overrides = manifest.get(ForgeKey::HandlingOverrides).as_object();
    for (k, v) in overrides.into_iter().flatten() {
        let field = || Error::Field(k.clone());
        let (record, paths) = HandlingName::of(k).and_then(ir::named).ok_or_else(field)?;
        #[expect(clippy::cast_possible_truncation, reason = "the table keeps f32")]
        let n = v.as_f64().ok_or_else(field)? as f32;
        values.extend(paths.iter().map(|p| HandlingField {
            record,
            path: (*p).to_owned(),
            values: vec![n],
        }));
    }
    Ok(values)
}

/// `manifest`'s own edits of its car copy: its `handlingOverrides` ([`handling_fields`]) and
/// its names for the text tables ([`labels::names`]).
///
/// # Errors
/// A field is not one Vehicle Forge sets, or its names are not Vehicle Forge's.
pub fn edits(manifest: &Manifest) -> Result<ForgeEdits, Error> {
    let handling = handling_fields(manifest)?;
    let names = labels::names(manifest)?;
    Ok(ForgeEdits {
        handling,
        texts: names.as_ref().map(labels::Names::texts),
    })
}

/// `vehicleClass`: Vehicle Forge's class symbol, the entry `VC_<symbol>` of the model field of the
/// same name's enum (`research/startup_family.py` `apply_class`).
const CLASS: ForgeKey = ForgeKey::VehicleClass;
/// `modelYear`: -1 or a year of four digits, the model field `year` (Vehicle Forge writes it at
/// the field's place, `startup_family.py` `extend`).
const YEAR: (ForgeKey, &str) = (ForgeKey::ModelYear, "year");
/// `occupantLayout`: one of Vehicle Forge's seat layouts, the model field `layout` copied from the
/// stock model the layout is named after (`compiler/donor_profiles.py` `LAYOUTS`).
const LAYOUT: (ForgeKey, &str) = (ForgeKey::OccupantLayout, "layout");
const LAYOUTS: [(&str, &str); 2] = [("super_low", "tempesta"), ("schafter3", "schafter3")];
/// `paintRGB` (sRGB bytes), else the linear colour of the first `materials` row on the paint part:
/// each appearance's field `colour`, its alpha kept (`vehicle_runtime/startup.py`; Vehicle Forge
/// writes it at the field's place of the one appearance it keeps, `startup_family.py` `extend`).
const PAINT: (ForgeKey, ForgeKey, &str) = (ForgeKey::PaintRgb, ForgeKey::Materials, "colour");
/// A `materials` row: the part it paints, Vehicle Forge's paint part, its linear RGB(A).
const PART: (ForgeKey, u64, ForgeKey) = (ForgeKey::NativePart, 36, ForgeKey::Linear);
/// The years Vehicle Forge takes besides -1.
const YEARS: std::ops::RangeInclusive<i64> = 1000..=9999;

/// The catalogue values of `manifest` (a `package.json`), as fields of the copied rows.
///
/// # Errors
/// A value is not of the kind Vehicle Forge writes.
pub fn catalogue(manifest: &Manifest) -> Result<Vec<Set>, Error> {
    let mut sets = Vec::new();
    let class = manifest.get(CLASS);
    if !class.is_null() {
        let symbol = class
            .as_str()
            .filter(|c| !c.is_empty() && c.bytes().all(|b| b.is_ascii_uppercase() || b == b'_'))
            .ok_or(Error::Edit(CLASS))?;
        sets.push(Set {
            rows: Rows::Model,
            field: CLASS.as_str().to_owned(),
            value: Value::Enum(format!("VC_{symbol}")),
        });
    }
    let year = manifest.get(YEAR.0);
    if !year.is_null() {
        let y = year
            .as_i64()
            .filter(|y| *y == -1 || YEARS.contains(y))
            .and_then(|y| i32::try_from(y).ok())
            .ok_or(Error::Edit(YEAR.0))?;
        sets.push(Set {
            rows: Rows::Model,
            field: YEAR.1.to_owned(),
            value: Value::I32(y),
        });
    }
    let layout = manifest.get(LAYOUT.0);
    if !layout.is_null() {
        let (_, model) = LAYOUTS
            .iter()
            .find(|(name, _)| layout.as_str() == Some(name))
            .ok_or(Error::Edit(LAYOUT.0))?;
        sets.push(Set {
            rows: Rows::Model,
            field: LAYOUT.1.to_owned(),
            value: Value::SameAs((*model).to_owned()),
        });
    }
    if let Some(rgb) = paint(manifest)? {
        sets.push(Set {
            rows: Rows::Appearances,
            field: PAINT.2.to_owned(),
            value: Value::Rgb(rgb),
        });
    }
    if let Some(names) = labels::names(manifest)? {
        sets.extend(names.sets());
    }
    Ok(sets)
}

/// The colour of [`PAINT`], if any.
fn paint(manifest: &Manifest) -> Result<Option<[u8; 3]>, Error> {
    let byte = |v: Option<f64>| {
        v.filter(|v| (0.0..=f64::from(u8::MAX)).contains(v))
            .map(|v| {
                #[expect(clippy::cast_possible_truncation, reason = "in 0..=255")]
                #[expect(clippy::cast_sign_loss, reason = "in 0..=255")]
                let b = v.round() as u8;
                b
            })
    };
    let three = |v: &Json, f: &dyn Fn(f64) -> f64, what| {
        let parts: Vec<u8> = v
            .as_array()
            .into_iter()
            .flatten()
            .take(PART_RGB)
            .map(|c| byte(c.as_f64().map(f)))
            .collect::<Option<_>>()
            .ok_or(Error::Edit(what))?;
        <[u8; 3]>::try_from(parts).map_err(|_| Error::Edit(what))
    };
    let rgb = manifest.get(PAINT.0);
    if !rgb.is_null() {
        if rgb.as_array().map(Vec::len) != Some(PART_RGB) {
            return Err(Error::Edit(PAINT.0));
        }
        return three(rgb, &|v| v, PAINT.0).map(Some);
    }
    let mut rows = manifest.get(PAINT.1).as_array().into_iter().flatten();
    let Some(row) = rows.find(|r| field(r, PART.0).as_u64() == Some(PART.1)) else {
        return Ok(None);
    };
    three(field(row, PART.2), &srgb, PAINT.1).map(Some)
}

const PART_RGB: usize = 3;
/// sRGB's transfer: the linear part's slope and end, the curve's scale, exponent and offset.
const SRGB_LINEAR: (f64, f64) = (12.92, 0.003_130_8);
const SRGB_CURVE: (f64, f64, f64) = (1.055, 2.4, 0.055);

/// A linear colour value as sRGB in 0..=255 (`compiler/native_materials.py` `srgb`).
fn srgb(v: f64) -> f64 {
    let s = if v <= SRGB_LINEAR.1 {
        SRGB_LINEAR.0 * v
    } else {
        SRGB_CURVE
            .0
            .mul_add(v.powf(1.0 / SRGB_CURVE.1), -SRGB_CURVE.2)
    };
    f64::from(u8::MAX) * s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_values_by_field_name() {
        let sets = |j: Json| catalogue(&Manifest::from(j));
        assert_eq!(sets(serde_json::json!({"modelId": "x"})).unwrap(), []);
        let year = sets(serde_json::json!({"modelYear": 1987})).unwrap();
        assert_eq!(year[0].field, "year");
        assert_eq!(year[0].value, Value::I32(1987));
        for other in [serde_json::json!(87), serde_json::json!("1987")] {
            assert!(sets(serde_json::json!({ "modelYear": other })).is_err());
        }
        let layout = sets(serde_json::json!({"occupantLayout": "super_low"})).unwrap();
        assert_eq!(layout[0].field, "layout");
        assert_eq!(layout[0].value, Value::SameAs("tempesta".into()));
        assert!(sets(serde_json::json!({"occupantLayout": "low"})).is_err());
        let paint = sets(serde_json::json!({"paintRGB": [10, 20, 30]})).unwrap();
        assert_eq!(paint[0].rows, Rows::Appearances);
        assert_eq!(paint[0].field, "colour");
        assert_eq!(paint[0].value, Value::Rgb([10, 20, 30]));
        let materials = serde_json::json!({"materials": [
            {"nativePart": null, "linear": [1.0, 1.0, 1.0, 1.0]},
            {"nativePart": 36, "linear": [0.0, 1.0, 0.002, 1.0]},
        ]});
        assert_eq!(sets(materials).unwrap()[0].value, Value::Rgb([0, 255, 7]));
        for other in [serde_json::json!([1, 2]), serde_json::json!([1, 2, 256])] {
            assert!(sets(serde_json::json!({ "paintRGB": other })).is_err());
        }
        let class = sets(serde_json::json!({"vehicleClass": "SPORT_CLASSIC"})).unwrap();
        assert_eq!(
            class,
            [Set {
                rows: Rows::Model,
                field: "vehicleClass".into(),
                value: Value::Enum("VC_SPORT_CLASSIC".into()),
            }]
        );
        for other in [
            serde_json::json!(3),
            serde_json::json!("sport"),
            serde_json::json!(""),
        ] {
            assert!(sets(serde_json::json!({ "vehicleClass": other })).is_err());
        }
    }
}
