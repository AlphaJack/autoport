//! A `.bikepack`'s own handling values, lamps and box set over its car copy.
//!
//! `pack.json` `handling` goes in the handling record `car copy` clones from its donor, as its Bike
//! Installer does (`lists.py`, `Handling.add`); `lamps` and `box` in the class item the copy cloned
//! (`lists.py`, `asset_map`).
//!
//! A key is `<record type>/<field>[.<field>...]` (8 hex digits each, `[i]` for a list's item),
//! its value the numbers; layout: FORMATS.md -> "Bikepack".

use std::collections::BTreeMap;
use std::fmt;

use vicerpf_cars::newcar::{self, HandlingValue};

use crate::error::HandlingError;
use crate::ir::HandlingField;
use crate::names::{BikePackKey, MetaTag};
use crate::xml;

/// The zip entry with the pack's settings.
pub const MANIFEST: &str = "pack.json";

#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    /// A key is not `<record type>/<path>`, or its value not a list of numbers.
    Key(String),
    NoPatch,
    Vicerpf(anyhow::Error),
    /// `lamps` or `box` is not as its Bike Installer reads it.
    Shape(&'static str),
    /// The copy's class file has no such item or field.
    NoClassField(&'static str),
    Xml(xml::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{MANIFEST}: {e}"),
            Self::Key(k) => write!(
                f,
                "{MANIFEST}: handling {k}: not `<type>/<path>` with numbers"
            ),
            Self::NoPatch => f.write_str("the copy has no handling patch"),
            Self::Vicerpf(e) => write!(f, "{MANIFEST}: {e:#}"),
            Self::Shape(what) => write!(f, "{MANIFEST}: {what}"),
            Self::NoClassField(name) => write!(f, "the copy's class file has no {name}"),
            Self::Xml(e) => write!(f, "the copy's class file: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<HandlingError> for Error {
    fn from(e: HandlingError) -> Self {
        match e {
            HandlingError::NoPatch => Self::NoPatch,
            HandlingError::Json(e) => Self::Json(e),
            HandlingError::Vicerpf(e) => Self::Vicerpf(e),
        }
    }
}

/// The patch file `car copy` writes for the handling table.
#[must_use]
pub fn patch_path() -> String {
    format!("{}{}", newcar::HANDLING, vicerpf_cars::patch::SUFFIX)
}

/// The handling values of `manifest` (`pack.json`) set in the copy's handling patch among `files`.
/// How many.
///
/// # Errors
/// The manifest or a key does not read, or the copied record has no such field.
pub fn handling(files: &mut BTreeMap<String, Vec<u8>>, manifest: &[u8]) -> Result<usize, Error> {
    let j: serde_json::Value = serde_json::from_slice(manifest).map_err(Error::Json)?;
    let mut values = Vec::new();
    for (k, v) in j[BikePackKey::Handling.as_str()]
        .as_object()
        .into_iter()
        .flatten()
    {
        let key_error = || Error::Key(k.clone());
        let (ty, path) = k.split_once('/').ok_or_else(key_error)?;
        let record =
            u32::from_str_radix(ty, crate::read::formats::text::HEX).map_err(|_| key_error())?;
        #[expect(clippy::cast_possible_truncation, reason = "the table keeps f32")]
        let numbers: Option<Vec<f32>> = v
            .as_array()
            .map(|a| a.iter().map(|n| n.as_f64().map(|n| n as f32)).collect())
            .and_then(|n: Option<Vec<f32>>| n);
        values.push(HandlingValue {
            record,
            path: path.to_owned(),
            values: numbers.filter(|n| !n.is_empty()).ok_or_else(key_error)?,
        });
    }
    set_handling(files, &values)?;
    Ok(values.len())
}

/// The class file item a Bike Installer moves lamps and the box in (`lists.py` `asset_map`: the
/// row's bytes 80, 96 and the array at 112), named as vicerpf shows it; the three fields matched by
/// value on a car copy's class file.
const SHAPED: &str = "_0x35113883";
/// The class file's list of items.
pub(crate) const ITEMS: &str = "_0xB411FA7E";
/// The box: its lower and upper corners, `x, y, z, 0` each.
pub(crate) const BOUNDS: &str = "_0x9C727D67";
const CORNERS: [&str; 2] = ["_0xFE30E6F3", "_0x606068C4"];
/// The lamp points, `x, y, z, w` each.
pub(crate) const LAMP_POINTS: &str = "_0xD54FAEAC";
const AXES: usize = 3;

/// A lamp moved: where its point was, where it is.
type Lamp = ([f64; AXES], [f64; AXES]);

/// A point of `pack.json`.
fn point(v: &serde_json::Value) -> Option<[f64; AXES]> {
    let a = v.as_array().filter(|a| a.len() == AXES)?;
    let mut p = [0.0; AXES];
    for (to, n) in p.iter_mut().zip(a) {
        *to = n.as_f64()?;
    }
    Some(p)
}

/// The class file of the car copy of `car` among `files`.
pub(crate) fn class_path(car: &str) -> String {
    format!("{}/{car}/vehicleclass.zmt", newcar::METADATA)
}

/// Sets `manifest`'s `lamps` and `box` in the class file of the copy of `car` among `files`.
///
/// As its Bike Installer does: each lamp point moves as the nearest lamp named moves, and the box is
/// the model's. Whether there were any.
///
/// # Errors
/// They don't read, or the class file has no such item or field.
pub fn shape(
    files: &mut BTreeMap<String, Vec<u8>>,
    car: &str,
    manifest: &[u8],
) -> Result<bool, Error> {
    let j: serde_json::Value = serde_json::from_slice(manifest).map_err(Error::Json)?;
    let mut lamps: Vec<Lamp> = Vec::new();
    for v in j[BikePackKey::Lamps.as_str()]
        .as_object()
        .into_iter()
        .flat_map(|o| o.values())
    {
        let ends = v
            .as_array()
            .map(|a| a.iter().map(point).collect::<Option<Vec<_>>>());
        let Some(Some(lamp)) = ends.map(|e| e.and_then(|e| <[_; 2]>::try_from(e).ok())) else {
            return Err(Error::Shape("a lamp is not two points"));
        };
        lamps.push(lamp.into());
    }
    let bounds = match &j[BikePackKey::Box.as_str()] {
        serde_json::Value::Null => None,
        v => Some(
            v.as_array()
                .and_then(|a| {
                    a.iter()
                        .map(serde_json::Value::as_f64)
                        .collect::<Option<Vec<_>>>()
                })
                .filter(|b| b.len() == 2 * AXES)
                .ok_or(Error::Shape("`box` is not six numbers"))?,
        ),
    };
    if lamps.is_empty() && bounds.is_none() {
        return Ok(false);
    }
    let at = class_path(car);
    let d = files.get(&at).ok_or(Error::NoClassField("class file"))?;
    let x = newcar::xml(d).map_err(Error::Vicerpf)?;
    let x = shaped(&x, &lamps, bounds.as_deref())?;
    let d = newcar::put(d, &x).map_err(Error::Vicerpf)?;
    files.insert(at, d);
    Ok(true)
}

fn child<'a, 'i>(n: xml::Node<'a, 'i>, name: &'static str) -> Result<xml::Node<'a, 'i>, Error> {
    xml::element(n, name).ok_or(Error::NoClassField(name))
}

/// `x` (a class file as vicerpf shows it) with the lamps moved and the box set.
fn shaped(x: &str, lamps: &[Lamp], bounds: Option<&[f64]>) -> Result<String, Error> {
    let doc = xml::parse(x).map_err(Error::Xml)?;
    let item = child(doc.root_element(), ITEMS)?
        .children()
        .find(|i| i.attribute(MetaTag::Type.as_str()) == Some(SHAPED))
        .ok_or(Error::NoClassField(SHAPED))?;
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    if let Some(b) = bounds {
        let shape = child(item, BOUNDS)?;
        for (name, corner) in CORNERS.into_iter().zip(b.chunks(AXES)) {
            let n = child(shape, name)?;
            let text: Vec<String> = corner.iter().map(|v| number(*v)).collect();
            edits.push((
                n.range(),
                format!("<{name}>{}, 0</{name}>", text.join(", ")),
            ));
        }
    }
    if !lamps.is_empty() {
        for p in xml::elements(child(item, LAMP_POINTS)?) {
            let mut v: Vec<f64> = p
                .text()
                .unwrap_or("")
                .split(',')
                .map(|t| t.trim().parse::<f64>().ok())
                .collect::<Option<_>>()
                .filter(|v: &Vec<f64>| v.len() > AXES)
                .ok_or(Error::NoClassField(LAMP_POINTS))?;
            let distance = |l: &&Lamp| {
                l.0.iter()
                    .zip(&v)
                    .map(|(a, b)| (a - b).powi(2))
                    .sum::<f64>()
            };
            if let Some((from, to)) = lamps
                .iter()
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            {
                for ((x, f), t) in v.iter_mut().zip(from).zip(to) {
                    *x += t - f;
                }
            }
            let text: Vec<String> = v.iter().map(|v| number(*v)).collect();
            edits.push((p.range(), format!("<Item>{}</Item>", text.join(", "))));
        }
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
    let mut out = x.to_owned();
    for (r, new) in edits {
        out.replace_range(r, &new);
    }
    Ok(out)
}

/// A number as the class file keeps it (`f32`).
#[expect(clippy::cast_possible_truncation, reason = "the table keeps f32")]
fn number(v: f64) -> String {
    (v as f32).to_string()
}

/// `fields` set in the handling record a car copy cloned from its donor: its handling patch among
/// `files` ([`patch_path`]).
///
/// # Errors
/// The copy has no handling patch, it does not read, or its record has no such field.
pub fn set_handling(
    files: &mut BTreeMap<String, Vec<u8>>,
    fields: &[HandlingField],
) -> Result<(), HandlingError> {
    if fields.is_empty() {
        return Ok(());
    }
    let at = patch_path();
    let text = files.get(&at).ok_or(HandlingError::NoPatch)?;
    let mut patch: serde_json::Value = serde_json::from_slice(text).map_err(HandlingError::Json)?;
    newcar::set_handling(&mut patch, fields).map_err(HandlingError::Vicerpf)?;
    let text = serde_json::to_vec_pretty(&patch).map_err(HandlingError::Json)?;
    files.insert(at, text);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASS: &str = r#"<_0x70A06C31><_0xB411FA7E n="2">
<Item type="_0x06B510A2"><_0x9C727D67><_0xFE30E6F3>9, 9, 9, 0</_0xFE30E6F3></_0x9C727D67></Item>
<Item type="_0x35113883">
<_0x9C727D67 type="_0xF377E8C8"><_0xFE30E6F3>-1, -2, -0.5, 0</_0xFE30E6F3><_0x606068C4>1, 2, 0.5, 0</_0x606068C4></_0x9C727D67>
<_0xD54FAEAC n="2"><Item>0, 1, 0.5, 0.25</Item><Item>0, -1, 0.5, 0.75</Item></_0xD54FAEAC>
</Item></_0xB411FA7E></_0x70A06C31>"#;

    #[test]
    fn moves_lamp_points_to_the_nearest_lamp_and_sets_the_box() {
        // the front lamp moves up 0.5; the back one stays (a lamp of no move)
        let lamps = [
            ([0.0, 1.1, 0.5], [0.0, 1.1, 1.0]),
            ([0.0, -1.0, 0.5], [0.0, -1.0, 0.5]),
        ];
        let x = shaped(CLASS, &lamps, Some(&[-0.5, -1.0, -0.25, 0.5, 1.5, 1.0])).unwrap();
        let doc = xml::parse(&x).unwrap();
        let texts: Vec<&str> = doc
            .descendants()
            .filter(|n| n.is_element() && n.children().all(|c| c.is_text()))
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(
            texts,
            [
                "9, 9, 9, 0",
                "-0.5, -1, -0.25, 0",
                "0.5, 1.5, 1, 0",
                "0, 1, 1, 0.25",
                "0, -1, 0.5, 0.75"
            ]
        );
        assert!(matches!(
            shaped("<a><_0xB411FA7E/></a>", &lamps, None),
            Err(Error::NoClassField(SHAPED))
        ));
    }

    #[test]
    fn reads_lamps_and_box_as_its_installer() {
        let mut files = BTreeMap::new();
        let none = br#"{"name":"b","lamps":{},"box":null}"#;
        assert!(!shape(&mut files, "b", none).unwrap());
        let one_point = br#"{"lamps":{"a":[[0,0,0]]}}"#;
        assert!(matches!(
            shape(&mut files, "b", one_point),
            Err(Error::Shape(_))
        ));
        let boxed = br#"{"box":[0,0,0,1,1,1]}"#;
        assert!(matches!(
            shape(&mut files, "b", boxed),
            Err(Error::NoClassField(_))
        ));
    }

    #[test]
    fn handling_fields_need_the_copy_s_patch() {
        let mut files = BTreeMap::new();
        assert!(set_handling(&mut files, &[]).is_ok());
        let mass = HandlingField {
            record: 1,
            path: "00000002".into(),
            values: vec![1.0],
        };
        assert!(matches!(
            set_handling(&mut files, &[mass]),
            Err(HandlingError::NoPatch)
        ));
    }
}
