//! A reader of a V car mod's metadata (`handling.meta`, `vehicles.meta`, `carcols.meta`,
//! `carvariations.meta`) into a [`Car`]'s rows.
//!
//! Handling values are read only where they have a name on both sides and a known unit. The
//! game's handling fields have no V names of their own (their schema hashes are not `joaat` of
//! the V names); Vehicle Forge names five of them and vicerpf's `gta5 handling` thirteen
//! (`crate::ir::named`). vicerpf carries them over as they are, but `fSteeringLock` (degrees in V,
//! radians in the game: its stock locks are 0.35-0.725) and `fInitialDriveMaxFlatVel` (to m/s);
//! it read them back in the game and drove a converted car (`docs/REFERENCE.md`, "gta5 handling").
//! `fEngineInertia`'s unit in the game is not known, so its value is left out, by name, for the
//! log, as are values with no known field.
//!
//! Of its `vehicles.meta` item, the sound (`audioNameHash`) and the class: `vehicleClass` is the
//! catalogue's model field of the same name, an enum whose entries have V's class names
//! (`VC_SPORT`; `CLASSES`), as Vehicle Forge's `vehicleClass` is set; its other fields are left
//! out, by name, for the log. Its `carvariations.meta` item and its `carcols.meta` kits and lights (V palette
//! indices, mod kits and siren sets the game has no known field for) are kept as XML rows
//! ([`crate::ir::TableId::V`]): no game table takes them.

use crate::ir::catalogue::{Rows, Set, Value};
use crate::ir::{Body, Car, HandlingField, ModelName, RowSet, TableId, TableRows};
use crate::names::{HandlingName, MetaFile, MetaTag, Name as _};
use crate::xml::{self, Document, Node};

/// A V value the game takes as it is.
const AS_IS: f32 = 1.0;
/// V's steering lock in degrees, to the game's radians.
const DEGREES: f32 = std::f32::consts::PI / 180.0;
/// V's `fInitialDriveMaxFlatVel` to the game's: vicerpf's factor (`src/gta5.rs`, to m/s).
const FLAT_VEL: f32 = 1.32 / 3.6 / 0.9;

/// The V handling values whose unit in the game is known, and what they are multiplied by.
const UNITS: [(HandlingName, f32); 12] = [
    (HandlingName::Mass, AS_IS),
    (HandlingName::BrakeForce, AS_IS),
    (HandlingName::SteeringLock, DEGREES),
    (HandlingName::SuspensionRaise, AS_IS),
    (HandlingName::DriveBiasFront, AS_IS),
    (HandlingName::BrakeBiasFront, AS_IS),
    (HandlingName::HandBrakeForce, AS_IS),
    (HandlingName::TractionBiasFront, AS_IS),
    (HandlingName::LowSpeedTractionLossMult, AS_IS),
    (HandlingName::InitialDriveMaxFlatVel, FLAT_VEL),
    (HandlingName::SuspensionUpperLimit, AS_IS),
    (HandlingName::SuspensionLowerLimit, AS_IS),
];

/// `vehicles.meta`'s `type` of a bike and of a car.
const BIKE_TYPE: &str = "VEHICLE_TYPE_BIKE";
const CAR_TYPE: &str = "VEHICLE_TYPE_CAR";

/// V's vehicle classes the game's catalogue has an entry of, by name, in the enum of the model
/// field `vehicleClass` (each name's hash found in 1.0.2.1's `lights_and_vehicleinfo`; V's
/// `VC_OPEN_WHEEL` is not): set as they are.
const CLASSES: [&str; 22] = [
    "VC_COMPACT",
    "VC_SEDAN",
    "VC_SUV",
    "VC_COUPE",
    "VC_MUSCLE",
    "VC_SPORT_CLASSIC",
    "VC_SPORT",
    "VC_SUPER",
    "VC_MOTORCYCLE",
    "VC_OFF_ROAD",
    "VC_INDUSTRIAL",
    "VC_UTILITY",
    "VC_VAN",
    "VC_CYCLE",
    "VC_BOAT",
    "VC_HELICOPTER",
    "VC_PLANE",
    "VC_SERVICE",
    "VC_EMERGENCY",
    "VC_MILITARY",
    "VC_COMMERCIAL",
    "VC_RAIL",
];

/// The fields of a `vehicles.meta` item that are taken: the model and its dictionary (the files
/// converted), its handling record, sound, class and kind.
const TAKEN: [MetaTag; 6] = [
    MetaTag::ModelName,
    MetaTag::TxdName,
    MetaTag::HandlingId,
    MetaTag::AudioNameHash,
    MetaTag::VehicleClass,
    MetaTag::Type,
];

/// What the log says of a file with nothing of the car's.
const NOTHING: &str = "nothing of the car's in it";

/// What of `carvariations.meta`'s item names the car's light set and siren set in `carcols.meta`.
const LIGHT_IDS: [MetaTag; 2] = [MetaTag::LightSettings, MetaTag::SirenSettings];

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Xml(MetaFile, xml::Error),
    /// A file, by its path, is not UTF-8.
    NotText(String),
    /// `handling.meta` has several records and nothing says which is the car's.
    Which(Vec<String>),
    /// A value is not a number.
    Value(HandlingName, String),
}

/// The text of each of `items`, out of `text`, the document they are in.
fn texts(text: &str, items: &[Node<'_, '_>]) -> Vec<String> {
    items.iter().map(|i| text[i.range()].to_owned()).collect()
}

/// `xml`, the elements of the V file `file` that are the car's, as its rows; or a line for the
/// log when it has none.
fn rows(car: &mut Car, file: MetaFile, xml: Vec<String>) -> Option<String> {
    if xml.is_empty() {
        return Some(format!("{file}: {NOTHING}"));
    }
    car.shared.extend(xml.into_iter().map(|x| TableRows {
        table: TableId::V(file),
        rows: RowSet::Xml(x),
    }));
    None
}

/// The car's item of `vehicles.meta` or `carvariations.meta` (`modelName` is `model`).
fn model_item<'a, 'i>(doc: &'a Document<'i>, model: &str) -> Option<Node<'a, 'i>> {
    items(doc)
        .find(|i| child(*i, MetaTag::ModelName).is_some_and(|m| m.eq_ignore_ascii_case(model)))
}

/// What of the car's `vehicles.meta` item `item` the game has a field for: its sound and its class
/// (`CLASSES`) into `car`. Lines for the log: a class the game has no entry of, and the fields
/// with no known counterpart in the game, left out.
fn vehicle_values(car: &mut Car, item: Node<'_, '_>) -> Vec<String> {
    let mut left = Vec::new();
    car.sound = child(item, MetaTag::AudioNameHash)
        .filter(|s| !s.is_empty())
        .map(|s| ModelName::new(&s.to_ascii_lowercase()));
    if let Some(class) = child(item, MetaTag::VehicleClass) {
        if CLASSES.contains(&class) {
            car.catalogue.fields.push(Set {
                rows: Rows::Model,
                field: MetaTag::VehicleClass.as_str().to_owned(),
                value: Value::Enum(class.to_owned()),
            });
        } else {
            left.push(format!(
                "{}: vehicleClass {class}: no such class in the game, left out",
                MetaFile::Vehicles
            ));
        }
    }
    let other: Vec<&str> = xml::elements(item)
        .map(|e| e.tag_name().name())
        .filter(|t| MetaTag::of(t).is_none_or(|n| !TAKEN.contains(&n)))
        .collect();
    if !other.is_empty() {
        left.push(format!(
            "{}: {} fields with no known counterpart in the game, left out ({})",
            MetaFile::Vehicles,
            other.len(),
            other.join(", ")
        ));
    }
    left
}

/// The value attribute of the child element `name` of `n` (`<lightSettings value="12" />`).
fn value_of<'a>(n: Node<'a, '_>, name: MetaTag) -> Option<&'a str> {
    xml::element(n, name.as_str()).and_then(|c| c.attribute(MetaTag::Value.as_str()))
}

/// The car's metadata besides its handling: its `vehicles.meta` and `carvariations.meta` items, and
/// the `carcols.meta` kits named after it and lights its variations name, as [`TableId::V`] rows.
/// Its handling id, when `vehicles.meta` names it. Lines for the log.
fn metadata<'t>(
    car: &mut Car,
    model: &str,
    text: &dyn Fn(MetaFile) -> Result<Option<&'t str>, Error>,
    left: &mut Vec<String>,
) -> Result<Option<String>, Error> {
    let mut handling_id = None;
    if let Some(t) = text(MetaFile::Vehicles)? {
        let doc = parse(MetaFile::Vehicles, t)?;
        let item = model_item(&doc, model);
        handling_id = item
            .and_then(|i| child(i, MetaTag::HandlingId))
            .map(str::to_owned);
        left.extend(item.map_or_else(
            || vec![format!("{}: {NOTHING}", MetaFile::Vehicles)],
            |i| vehicle_values(car, i),
        ));
    }
    let mut lights = Vec::new();
    if let Some(t) = text(MetaFile::Variations)? {
        let doc = parse(MetaFile::Variations, t)?;
        let item = model_item(&doc, model);
        if let Some(i) = item {
            lights.extend(
                LIGHT_IDS
                    .iter()
                    .filter_map(|n| value_of(i, *n))
                    .map(str::to_owned),
            );
        }
        left.extend(rows(
            car,
            MetaFile::Variations,
            texts(t, &item.into_iter().collect::<Vec<_>>()),
        ));
    }
    if let Some(t) = text(MetaFile::Carcols)? {
        let doc = parse(MetaFile::Carcols, t)?;
        let model = model.to_ascii_lowercase();
        let own: Vec<_> = items(&doc)
            .filter(|i| {
                child(*i, MetaTag::KitName).is_some_and(|k| k.to_ascii_lowercase().contains(&model))
                    || value_of(*i, MetaTag::Id).is_some_and(|id| lights.iter().any(|l| l == id))
            })
            .collect();
        left.extend(rows(car, MetaFile::Carcols, texts(t, &own)));
    }
    Ok(handling_id)
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Xml(n, e) => write!(f, "{n}: {e}"),
            Self::NotText(n) => write!(f, "{n}: not UTF-8"),
            Self::Which(names) => write!(
                f,
                "{}: records {} and no {} naming the car's",
                MetaFile::Handling,
                names.join(", "),
                MetaFile::Vehicles
            ),
            Self::Value(field, v) => {
                write!(f, "{}: {field} {v:?} is not a number", MetaFile::Handling)
            }
        }
    }
}

impl std::error::Error for Error {}

/// The metadata file a path names by its base name, any case (`data/Handling.meta` -> `Handling`). An
/// archive's entry is named `<archive>:<entry>` (`dlc.rpf:handling.meta`).
fn file_of(path: &str) -> Option<MetaFile> {
    let base = path.rsplit(['/', '\\', ':']).next().unwrap_or(path);
    MetaFile::of(&base.to_ascii_lowercase())
}

/// The text of the child element `name` of `n`.
fn child<'a>(n: Node<'a, '_>, name: MetaTag) -> Option<&'a str> {
    xml::element(n, name.as_str())
        .and_then(|c| c.text())
        .map(str::trim)
}

fn items<'a, 'i>(doc: &'a Document<'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    doc.descendants()
        .filter(|n| n.has_tag_name(MetaTag::Item.as_str()))
}

fn parse(file: MetaFile, text: &str) -> Result<Document<'_>, Error> {
    xml::parse(text).map_err(|e| Error::Xml(file, e))
}

/// The values of the handling record `record` with a known field and unit into `car`. Lines for
/// the log: the values left out.
fn values(car: &mut Car, record: Node<'_, '_>) -> Result<Vec<String>, Error> {
    let mut left = Vec::new();
    let mut unnamed = Vec::new();
    let mut unknown_unit = Vec::new();
    for field in xml::elements(record) {
        let tag = field.tag_name().name();
        let Some(value) = field.attribute(MetaTag::Value.as_str()) else {
            continue;
        };
        let Some((name, (record, paths))) =
            HandlingName::of(tag).and_then(|n| crate::ir::named(n).map(|place| (n, place)))
        else {
            unnamed.push(tag.to_owned());
            continue;
        };
        let Some((_, scale)) = UNITS.iter().find(|(n, _)| *n == name) else {
            unknown_unit.push(format!("{tag} {value}"));
            continue;
        };
        let v: f32 = value
            .parse()
            .map_err(|_| Error::Value(name, value.to_owned()))?;
        let v = v * scale;
        car.handling
            .fields
            .extend(paths.iter().map(|p| HandlingField {
                record,
                path: (*p).to_owned(),
                values: vec![v],
            }));
    }
    if !unknown_unit.is_empty() {
        left.push(format!(
            "{}: {}: unit in the game not known, left out",
            MetaFile::Handling,
            unknown_unit.join(", ")
        ));
    }
    if !unnamed.is_empty() {
        left.push(format!(
            "{}: {} values with no known field in the game, left out ({})",
            MetaFile::Handling,
            unnamed.len(),
            unnamed.join(", ")
        ));
    }
    Ok(left)
}

/// What the V model `model` is by the `type` of its `vehicles.meta` item, one of `files` (path,
/// bytes): a car or a bike; `None` without the file, the item, or a type of the two.
///
/// # Errors
/// `vehicles.meta` is not text or XML.
pub fn body<P: AsRef<str>, B: AsRef<[u8]>>(
    model: &str,
    files: &[(P, B)],
) -> Result<Option<Body>, Error> {
    let Some((p, b)) =
        (files.iter()).find(|(p, _)| file_of(p.as_ref()) == Some(MetaFile::Vehicles))
    else {
        return Ok(None);
    };
    let text =
        std::str::from_utf8(b.as_ref()).map_err(|_| Error::NotText(p.as_ref().to_owned()))?;
    let doc = parse(MetaFile::Vehicles, text)?;
    let kind = model_item(&doc, model).and_then(|i| child(i, MetaTag::Type));
    Ok(match kind {
        Some(k) if k.eq_ignore_ascii_case(BIKE_TYPE) => Some(Body::Bike),
        Some(k) if k.eq_ignore_ascii_case(CAR_TYPE) => Some(Body::Car),
        _ => None,
    })
}

/// Fills `car` (the V model `model`) with what its mod's metadata `files` (path, bytes) give,
/// read where they are.
///
/// Its handling record's values with a known field (`vehicles.meta` names the record, or
/// `handling.meta` has one). Lines for the log: what is left out.
///
/// # Errors
/// A file is not XML or text, the car's record is not known, or a value is not a number.
pub fn read<P: AsRef<str>, B: AsRef<[u8]>>(
    car: &mut Car,
    model: &str,
    files: &[(P, B)],
) -> Result<Vec<String>, Error> {
    let mut left = Vec::new();
    let text = |name: MetaFile| {
        files
            .iter()
            .find(|(p, _)| file_of(p.as_ref()) == Some(name))
            .map(|(p, b)| {
                std::str::from_utf8(b.as_ref()).map_err(|_| Error::NotText(p.as_ref().to_owned()))
            })
            .transpose()
    };
    let handling_id = metadata(car, model, &text, &mut left)?;
    let Some(t) = text(MetaFile::Handling)? else {
        return Ok(left);
    };
    let doc = parse(MetaFile::Handling, t)?;
    let records: Vec<_> = items(&doc)
        .filter(|i| child(*i, MetaTag::HandlingName).is_some())
        .collect();
    let record = match &handling_id {
        Some(id) => records.iter().find(|i| {
            child(**i, MetaTag::HandlingName).is_some_and(|n| n.eq_ignore_ascii_case(id))
        }),
        None if records.len() == 1 => records.first(),
        None => {
            let names = records
                .iter()
                .filter_map(|i| child(*i, MetaTag::HandlingName));
            return Err(Error::Which(names.map(str::to_owned).collect()));
        }
    };
    let Some(record) = record else {
        left.push(format!(
            "{}: no record {}",
            MetaFile::Handling,
            handling_id.unwrap_or_default()
        ));
        return Ok(left);
    };
    left.extend(values(car, *record)?);
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Format;
    use crate::model::Component;

    fn car() -> Car {
        Car::added("fusion", &Component::new(Format::S21, "p".into(), "Fusion"))
    }

    fn file(name: &str, text: &str) -> (String, Vec<u8>) {
        (name.to_owned(), text.as_bytes().to_vec())
    }

    #[test]
    fn an_archive_s_entry_by_its_own_name() {
        assert_eq!(
            file_of(r"C:\mods\dlc.rpf:Handling.meta"),
            Some(MetaFile::Handling)
        );
        assert_eq!(file_of("dlc.rpf:vehicles.meta"), Some(MetaFile::Vehicles));
    }

    #[test]
    fn the_car_s_record_by_its_handling_id_and_known_fields_only() {
        let handling = r#"<CHandlingDataMgr><HandlingData>
            <Item type="CHandlingData"><handlingName>OTHER</handlingName>
              <fMass value="9.0" /></Item>
            <Item type="CHandlingData"><handlingName>FUSION</handlingName>
              <fMass value="1500.0" /><fInitialDriveForce value="0.3" />
              <fSteeringLock value="40.0" /><fInitialDriveMaxFlatVel value="150.0" />
              <fSuspensionRaise value="0.1" /><fEngineInertia value="1.2" /></Item>
            </HandlingData></CHandlingDataMgr>"#;
        let vehicles = r"<CVehicleModelInfo__InitDataList><InitDatas><Item>
            <modelName>Fusion</modelName><handlingId>FUSION</handlingId>
            <audioNameHash>JUGULAR</audioNameHash>
            </Item></InitDatas></CVehicleModelInfo__InitDataList>";
        let files = [
            file("data/handling.meta", handling),
            file("data/vehicles.meta", vehicles),
            file("data/carcols.meta", "<x/>"),
        ];
        let mut c = car();
        let left = read(&mut c, "fusion", &files).unwrap();
        let set: Vec<(&str, f32)> = c
            .handling
            .fields
            .iter()
            .map(|f| (f.path.as_str(), f.values[0]))
            .collect();
        let want = [
            ("23762435", 1500.0),
            ("d9cd734b", 0.698_131_7),
            ("b52d7a76", 61.111_11),
            ("a7494918[0].72d22009", 0.1),
            ("a7494918[1].72d22009", 0.1),
        ];
        assert_eq!(set.len(), want.len(), "{set:?}");
        for ((p, v), (q, w)) in set.iter().zip(want) {
            assert_eq!(*p, q);
            assert!((v - w).abs() < 1e-4, "{p}: {v} is not {w}");
        }
        assert_eq!(c.shared, Vec::<TableRows>::new());
        assert_eq!(left.len(), 3, "{left:?}");
        assert!(left[1].contains("fEngineInertia 1.2"), "{left:?}");
        assert_eq!(c.sound.as_deref(), Some("jugular"));
    }

    #[test]
    fn the_class_as_the_catalogue_s_and_other_fields_left_out_by_name() {
        let vehicles = |class: &str| {
            format!(
                r"<CVehicleModelInfo__InitDataList><InitDatas><Item>
                <modelName>fusion</modelName><txdName>fusion</txdName>
                <gameName>FUSION</gameName><vehicleClass>{class}</vehicleClass>
                <type>VEHICLE_TYPE_CAR</type><wheelType>VWT_SPORT</wheelType>
                </Item></InitDatas></CVehicleModelInfo__InitDataList>"
            )
        };
        let mut c = car();
        let left = read(
            &mut c,
            "fusion",
            &[file("vehicles.meta", &vehicles("VC_SEDAN"))],
        )
        .unwrap();
        assert_eq!(
            c.catalogue.fields,
            [Set {
                rows: Rows::Model,
                field: "vehicleClass".into(),
                value: Value::Enum("VC_SEDAN".into()),
            }]
        );
        assert_eq!(
            left,
            [
                "vehicles.meta: 2 fields with no known counterpart in the game, left out (gameName, wheelType)"
            ]
        );
        let mut c = car();
        let files = [file("vehicles.meta", &vehicles("VC_OPEN_WHEEL"))];
        let left = read(&mut c, "fusion", &files).unwrap();
        assert_eq!(c.catalogue.fields, Vec::<Set>::new());
        assert_eq!(
            left[0],
            "vehicles.meta: vehicleClass VC_OPEN_WHEEL: no such class in the game, left out"
        );
        let left = read(&mut car(), "other", &files).unwrap();
        assert_eq!(left, ["vehicles.meta: nothing of the car's in it"]);
    }

    #[test]
    fn a_bike_or_a_car_by_its_vehicles_meta_type() {
        let vehicles = r"<CVehicleModelInfo__InitDataList><InitDatas>
            <Item><modelName>hsp217</modelName><type>VEHICLE_TYPE_BIKE</type></Item>
            <Item><modelName>fusion</modelName><type>VEHICLE_TYPE_CAR</type></Item>
            <Item><modelName>buzzard</modelName><type>VEHICLE_TYPE_HELI</type></Item>
            </InitDatas></CVehicleModelInfo__InitDataList>";
        let files = [file("dlc.rpf:common/data/vehicles.meta", vehicles)];
        let of = |m: &str| body(m, &files).unwrap();
        assert_eq!(of("HSP217"), Some(Body::Bike));
        assert_eq!(of("fusion"), Some(Body::Car));
        assert_eq!(of("buzzard"), None);
        assert_eq!(of("other"), None);
        assert_eq!(body::<&str, &[u8]>("hsp217", &[]).unwrap(), None);
        let broken = [file("vehicles.meta", "<a>")];
        assert!(body("hsp217", &broken).is_err());
    }

    #[test]
    fn several_records_and_no_vehicles_meta_is_refused() {
        let handling = r"<a><Item><handlingName>A</handlingName></Item>
            <Item><handlingName>B</handlingName></Item></a>";
        let r = read(&mut car(), "x", &[file("handling.meta", handling)]);
        assert!(matches!(r, Err(Error::Which(n)) if n == ["A", "B"]));
        assert_eq!(
            read::<&str, &[u8]>(&mut car(), "x", &[]).unwrap(),
            Vec::<String>::new()
        );
    }

    #[test]
    fn the_car_s_variations_kits_and_lights_as_rows() {
        let variations = r#"<CVehicleModelInfoVariation><variationData><Item>
            <modelName>fusion</modelName><lightSettings value="5" /></Item>
            <Item><modelName>other</modelName><lightSettings value="6" /></Item>
            </variationData></CVehicleModelInfoVariation>"#;
        let carcols = r#"<CVehicleModelInfoVarGlobal>
            <Kits><Item><kitName>123_fusion_modkit</kitName></Item>
              <Item><kitName>124_other_modkit</kitName></Item></Kits>
            <Lights><Item><id value="5" /></Item><Item><id value="6" /></Item></Lights>
            </CVehicleModelInfoVarGlobal>"#;
        let files = [
            file("carvariations.meta", variations),
            file("carcols.meta", carcols),
        ];
        let mut c = car();
        assert_eq!(
            read(&mut c, "fusion", &files).unwrap(),
            Vec::<String>::new()
        );
        let rows: Vec<(&TableId, &RowSet)> = c.shared.iter().map(|t| (&t.table, &t.rows)).collect();
        assert_eq!(rows.len(), 3);
        let xml = |i: usize| match rows[i].1 {
            RowSet::Xml(x) => x.as_str(),
            _ => "",
        };
        assert!(xml(0).contains("fusion") && !xml(0).contains("other"));
        assert!(xml(1).contains("123_fusion_modkit"));
        assert!(xml(2).contains(r#"<id value="5" />"#));
    }
}
