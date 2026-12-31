//! A car of any format, as the rows it puts in the game's tables (the car mod IR).
//!
//! [`crate::model::Component`] is a load plan: byte ranges and a recipe, the car's data left in
//! the pack's files for each writer to read. A [`Car`] holds what readers decode from those files:
//! named fields where the code names them ([`HandlingField`], [`CatalogueField`]), a table's own
//! row encoding where it does not ([`RowSet`]), and the byte ranges that stay undecoded
//! ([`Car::raw`]). No field is invented: a value without a known name stays raw.
//!
//! Readers fill it per format; the writers (the package's staging, an s21 car, a VISE package)
//! read it. What is left to move onto it: PLAN.md -> "Car mod IR".

use std::path::PathBuf;

use vicerpf_cars::newcar::{self, HandlingValue};
use vicerpf_core::hash::joaat;

use crate::model::{Component, Format, Range};
use crate::names::{HandlingName, MetaFile};

pub mod audio;
pub mod catalogue;
pub mod glow;
mod name;
pub mod parts;
pub mod runtime;
pub mod s21;
pub mod vise;

pub use name::ModelName;

/// A value of a handling record, by its record type and the field's path in it
/// (`newcar::HandlingValue`: `a7494918[0].72d22009`).
pub type HandlingField = HandlingValue;

/// A field of a new car's catalogue rows, by its name in the table's own schema.
pub type CatalogueField = catalogue::Set;

/// Handling fields by name (Vehicle Forge's, `compiler/handling_catalog.py` `FIELDS`, and those
/// vicerpf's `gta5 handling` carries over, `src/gta5.rs`) -> (record type, the field's path in it,
/// as `.bikepack` handling keys). Each place is a field of the game's handling schema, found once
/// on 1.0.2.1's `vehiclehandling`; the five both name are at the same places in both.
/// The suspension fields are set on both axles, as Vehicle Forge and vicerpf do.
const FIELDS: [(HandlingName, u32, &[&str]); 13] = [
    (HandlingName::Mass, 0xB4E0_F8B0, &["23762435"]),
    (HandlingName::EngineInertia, 0x88D3_A1A3, &["4effc576"]),
    (HandlingName::BrakeForce, 0xEDF4_8412, &["e490391b"]),
    (HandlingName::SteeringLock, 0xEDF4_8412, &["d9cd734b"]),
    (
        HandlingName::SuspensionRaise,
        0xC746_F5ED,
        &["a7494918[0].72d22009", "a7494918[1].72d22009"],
    ),
    (HandlingName::DriveBiasFront, 0xEDF4_8412, &["bd115d49"]),
    (HandlingName::BrakeBiasFront, 0xEDF4_8412, &["14552442"]),
    (HandlingName::HandBrakeForce, 0xEDF4_8412, &["4317f291"]),
    (HandlingName::TractionBiasFront, 0xEDF4_8412, &["26689441"]),
    (
        HandlingName::LowSpeedTractionLossMult,
        0xEDF4_8412,
        &["c2d58f77"],
    ),
    (
        HandlingName::InitialDriveMaxFlatVel,
        0x6FDD_2F18,
        &["b52d7a76"],
    ),
    (
        HandlingName::SuspensionUpperLimit,
        0xC746_F5ED,
        &["a7494918[0].f1ca7f6c", "a7494918[1].f1ca7f6c"],
    ),
    (
        HandlingName::SuspensionLowerLimit,
        0xC746_F5ED,
        &["a7494918[0].4e8cb375", "a7494918[1].4e8cb375"],
    ),
];

/// The handling field `name`: its record type and its paths in it.
#[must_use]
pub(crate) fn named(name: HandlingName) -> Option<(u32, &'static [&'static str])> {
    FIELDS
        .iter()
        .find(|(n, ..)| *n == name)
        .map(|(_, record, paths)| (*record, *paths))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Car {
    pub id: ModelName,
    pub kind: Kind,
    pub handling: Rows<HandlingField>,
    pub catalogue: Rows<CatalogueField>,
    /// Its rows of every other shared table.
    pub shared: Vec<TableRows>,
    /// Its files (models, texture dictionaries, ...) by name, where their bytes are.
    pub assets: Vec<Named>,
    /// What is not decoded: byte ranges of the game's files, served as they are (or rebuilt into
    /// their archive entries where the host serves no ranges). A component's ranges are on its
    /// first car only, so they are served once.
    pub raw: Vec<Range>,
    /// Stock textures vise-vfs is asked to hold (`.needs` sidecars), by name hash.
    pub needs: Vec<u64>,
    /// The 32-bit names of the records it puts in the game's vehicle register (its own kits,
    /// texts and the rest), compared for clashes (`plan.rs`).
    pub records: Vec<u32>,
    /// The stock car whose engine sound it takes, when its files name one (`crate::sound`).
    pub sound: Option<ModelName>,
    /// What its component changes in the game's sound objects, read off the whole
    /// `game_common.dat581.rel` it ships ([`crate::read::audio`]); on the car that had the file.
    pub audio: Option<audio::Sounds>,
    /// What it does as the game runs, which a script of the package applies.
    pub runtime: Option<runtime::Runtime>,
    /// Points of light it adds to its lamps, which the s21 writer puts in its model item.
    pub glow: Option<glow::Glow>,
    pub from: Origin,
}

/// A car file's bytes by where they are: read when a writer needs them, not held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asset {
    /// `len` bytes of the file `path` from `offset` (a whole file: 0 and its length).
    File {
        path: PathBuf,
        offset: u64,
        len: u64,
    },
    /// An entry of an archive file (a V `dlc.rpf`), by its name, lowercase, as the converter's
    /// `read::archive::files` lists it (nested archives' entries among them).
    Entry { archive: PathBuf, entry: String },
    /// An entry of a zip file, by its name in the zip (a `.bikepack`'s `bike/<car>.zft`); read with
    /// `read::unpack`.
    Zip { zip: PathBuf, entry: String },
}

/// A car's file by name (`fusion_hi.zft`, `fusion.ytd`) and where its bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub asset: Asset,
}

/// Whether a car takes a stock car's place or comes next to them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    Replace {
        stock: ModelName,
    },
    /// A new car; `donor` is the stock car its rows start from, when it has one.
    AddOn {
        donor: Option<ModelName>,
    },
    /// Changes of the game that name no car (a vicerpf mod with no new car, s21 shared lists,
    /// byte ranges of a model not known); `id` is the component's label.
    Unnamed,
}

/// What a vehicle is, for the donor it is made over: a car goes over a stock car, a bike over a
/// stock bike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Car,
    Bike,
}

impl std::fmt::Display for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Car => "car",
            Self::Bike => "bike",
        })
    }
}

/// A car's rows of one table: where they start from, and its own fields set over them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows<F> {
    pub base: Base,
    pub fields: Vec<F>,
}

impl<F> Rows<F> {
    /// Rows that start from `base`, with no field of their own.
    #[must_use]
    pub const fn from(base: Base) -> Self {
        Self {
            base,
            fields: Vec::new(),
        }
    }
}

/// Where a car's rows of a table start from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Base {
    /// The game's own row: a replacement keeps it; a new car without a donor has none, until
    /// a reader gives it its own.
    Stock,
    /// A copy of the donor's rows (`car copy`, `write::catalogue::extend`).
    CloneDonor,
    /// The pack's own rows.
    Given(RowSet),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRows {
    pub table: TableId,
    pub rows: RowSet,
}

/// A shared table, by what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableId {
    /// `lights_and_vehicleinfo`.
    Catalogue,
    /// `vehiclecontent`.
    Content,
    Handling,
    /// A vehicle class sheet (`vehicles_cars_sedan`), by name.
    ClassSheet(String),
    /// The compact class sheet s21 cars' models go in (s21 part `models`).
    Models,
    /// The wheels list (s21 part `rims`).
    Rims,
    /// The walk list (s21 part `walk`).
    Walk,
    /// The rig set manager (s21 part `rig`).
    Rig,
    /// The paint recipes (s21 part `tints`).
    Tints,
    /// A table by the path a vicerpf mod names it with (`data.rpf/data/vehiclehandling.zmt`).
    Path(String),
    /// A V metadata file (`carvariations.meta`): rows `convert` reads that no game table takes
    /// yet.
    V(MetaFile),
    /// A language's text table (`american`, `global`), each language archive's own.
    Text {
        language: String,
        table: String,
    },
    /// Any other table, by its game file, archive and entry key.
    Entry {
        file: String,
        archive: u64,
        key: u64,
    },
}

impl TableId {
    /// The table a vicerpf mod names by `path`.
    #[must_use]
    pub fn at(path: &str) -> Self {
        if path == newcar::HANDLING {
            Self::Handling
        } else {
            Self::Path(path.to_owned())
        }
    }

    /// The path a vicerpf mod names it by, when it has one.
    #[must_use]
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Handling => Some(newcar::HANDLING),
            Self::Path(p) => Some(p),
            _ => None,
        }
    }
}

/// A vicerpf patch: (table path, text, patch path).
pub type Patch = (String, String, String);

impl TableRows {
    /// The rows as a vicerpf patch, when they are one, of a table with a path.
    #[must_use]
    pub fn patch(&self) -> Option<Patch> {
        match (&self.rows, self.table.path()) {
            (RowSet::XmlPatch(text), Some(p)) => Some((
                p.to_owned(),
                text.clone(),
                format!("{p}{}", vicerpf_cars::patch::SUFFIX),
            )),
            _ => None,
        }
    }
}

/// Rows in the encoding a table's merger takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowSet {
    /// Names added to a list (`vehiclecontent`: `s21build::lists::merge`).
    Names(Vec<String>),
    /// An `S21REG01` fragment (`s21build::register::merge`).
    Register(Vec<u8>),
    /// An `S21PSIN1` append (`s21build::lists::psin_append`).
    PsinAppend(Vec<u8>),
    /// A vicerpf `*.patch.json` (`patch::apply_text`).
    XmlPatch(String),
    /// An `S21DIFF1` over the stock entry of its table, and the entry's virtual size after it (0:
    /// the stock's).
    Diff { bytes: bytes::Bytes, virt: u64 },
    /// The whole entry, and its virtual size.
    Whole { bytes: bytes::Bytes, virt: u64 },
    /// Items s21build merges by the table's own rule (walk entries by key, rig items before the
    /// end marker, tint items after the last).
    Merged(Vec<u8>),
    /// Elements of a V metadata file, as its own XML text.
    Xml(String),
    /// Shown texts by their label's 32-bit name (`texttable::apply`).
    Labels(Vec<(u32, String)>),
}

/// Where a car was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// `None`: a V mod `autoport convert` reads, not a format Autoport loads.
    pub format: Option<Format>,
    pub path: PathBuf,
    /// The component's name for the UI.
    pub label: String,
    /// The id of the pack holding it; empty where none does (a V mod `convert` reads).
    pub pack: String,
}

/// What vicerpf's `car copy` names after the new car besides the car: its kit and its text code.
const COPY_NAMES: [&str; 2] = ["_kit", "_name"];

impl Car {
    /// The cars of a component, as far as its load plan says: who they are, which rows they start
    /// from, their undecoded ranges and register records. A car copy comes first, over its donor;
    /// then each stock car it replaces and each other car it adds; a component that names none is
    /// one [`Kind::Unnamed`] car. Its ranges go with its first car, its records with each.
    #[must_use]
    pub fn of(c: &Component) -> Vec<Self> {
        let mut out = Vec::new();
        if let Some(copy) = &c.copy {
            let donor = copy.donor.as_deref().map(ModelName::new);
            let mut car = Self::from_component(&copy.name, Kind::AddOn { donor }, c);
            car.handling = Rows::from(Base::CloneDonor);
            car.catalogue = Rows::from(Base::CloneDonor);
            out.push(car);
        }
        for stock in &c.replaces {
            let stock = ModelName::new(stock);
            out.push(Self::from_component(
                &stock,
                Kind::Replace {
                    stock: stock.clone(),
                },
                c,
            ));
        }
        for id in &c.adds {
            if !out.iter().any(|car| car.id.eq_ignore_ascii_case(id)) {
                out.push(Self::added(id, c));
            }
        }
        if out.is_empty() {
            out.push(Self::from_component(&c.label, Kind::Unnamed, c));
        }
        if let Some(copy) = &c.copy {
            let names = COPY_NAMES.map(|s| joaat(&format!("{}{s}", copy.name)));
            for car in &mut out {
                car.records.extend(names);
            }
        }
        for car in out.iter_mut().skip(1) {
            car.raw.clear();
        }
        out
    }

    /// [`Car::of`] component `c` of the pack `pack` (its id).
    #[must_use]
    pub fn in_pack(pack: &str, c: &Component) -> Vec<Self> {
        let mut cars = Self::of(c);
        for car in &mut cars {
            pack.clone_into(&mut car.from.pack);
        }
        cars
    }

    /// The new car `id` of component `c`, with no donor and no rows yet: a reader gives them.
    #[must_use]
    pub fn added(id: &str, c: &Component) -> Self {
        Self::from_component(id, Kind::AddOn { donor: None }, c)
    }

    /// Car `id` of component `c`, its rows the game's own, with the component's ranges, texture
    /// needs and records.
    fn from_component(id: &str, kind: Kind, c: &Component) -> Self {
        Self {
            raw: c.ranges.clone(),
            needs: c.requests.clone(),
            records: c.records.clone(),
            sound: c.sound.as_deref().map(ModelName::new),
            handling: Rows::from(Base::Stock),
            catalogue: Rows::from(Base::Stock),
            ..Self::new(id, kind, Origin::of(c))
        }
    }

    /// Car `id` of `kind` read from `from`, its rows where its kind starts them (a replacement's
    /// the stock car's, an add-on's its donor's clone, or none without a donor), nothing raw.
    #[must_use]
    pub fn new(id: &str, kind: Kind, from: Origin) -> Self {
        let base = || match &kind {
            Kind::AddOn { donor: Some(_) } => Base::CloneDonor,
            _ => Base::Stock,
        };
        Self {
            id: ModelName::new(id),
            handling: Rows::from(base()),
            catalogue: Rows::from(base()),
            kind,
            shared: Vec::new(),
            assets: Vec::new(),
            raw: Vec::new(),
            needs: Vec::new(),
            records: Vec::new(),
            sound: None,
            audio: None,
            runtime: None,
            glow: None,
            from,
        }
    }
}

impl Origin {
    /// Where component `c` was read from.
    #[must_use]
    pub fn of(c: &Component) -> Self {
        Self {
            format: Some(c.format),
            path: c.path.clone(),
            label: c.label.clone(),
            pack: String::new(),
        }
    }

    /// `pack / label`, as the log names a component.
    #[must_use]
    pub fn name(&self) -> String {
        format!("{} / {}", self.pack, self.label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CarCopy, CopySource, DataRef};

    #[test]
    fn a_copy_is_an_add_on_over_its_donor_and_a_replacement_keeps_the_stock_rows() {
        let mut c = Component::new(Format::CzftAddon, PathBuf::from("p"), "Car");
        c.requests.push(1);
        c.copy = Some(CarCopy {
            name: "car".into(),
            shown: "Car".into(),
            donor: Some("donor1".into()),
            source: CopySource::Models,
        });
        let [car] = <[Car; 1]>::try_from(Car::of(&c)).unwrap();
        assert_eq!(
            (
                car.id.as_str(),
                &car.kind,
                &car.catalogue.base,
                &car.needs[..]
            ),
            (
                "car",
                &Kind::AddOn {
                    donor: Some("donor1".into())
                },
                &Base::CloneDonor,
                &[1][..]
            )
        );
        let mut r = Component::new(Format::RangeDat, PathBuf::from("r"), "R");
        r.replaces = vec!["Vitello".into(), "other".into()];
        let cars = Car::of(&r);
        let kinds: Vec<&Kind> = cars.iter().map(|c| &c.kind).collect();
        assert_eq!(
            kinds,
            [
                &Kind::Replace {
                    stock: "vitello".into()
                },
                &Kind::Replace {
                    stock: "other".into()
                }
            ]
        );
        assert!(cars.iter().all(|c| c.handling.base == Base::Stock));
        r.ranges = vec![Range {
            file: "a.rpf".into(),
            offset: 0,
            len: 1,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: false,
            data: DataRef {
                path: PathBuf::from("d"),
                offset: 0,
                len: 1,
                zlib: false,
                xor: false,
            },
        }];
        let cars = Car::in_pack("pack", &r);
        let raw: Vec<usize> = cars.iter().map(|c| c.raw.len()).collect();
        assert_eq!(
            (raw, cars[1].from.name()),
            (vec![1, 0], "pack / R".to_owned())
        );
    }

    #[test]
    fn every_component_has_a_car_and_a_copy_its_kit_and_text_records() {
        let mut c = Component::new(Format::S21, PathBuf::from("p"), "P");
        c.adds = vec!["Mine".into()];
        c.records = vec![7];
        let [car] = <[Car; 1]>::try_from(Car::of(&c)).unwrap();
        assert_eq!(
            (car.id.as_str(), &car.kind, &car.records[..]),
            ("mine", &Kind::AddOn { donor: None }, &[7][..])
        );
        let lists = Component::new(Format::S21Shared, PathBuf::from("l"), "Lists");
        let [car] = <[Car; 1]>::try_from(Car::of(&lists)).unwrap();
        assert_eq!((car.id.as_str(), &car.kind), ("lists", &Kind::Unnamed));
        c.copy = Some(CarCopy {
            name: "mine".into(),
            shown: String::new(),
            donor: None,
            source: CopySource::ModFolder,
        });
        let [car] = <[Car; 1]>::try_from(Car::of(&c)).unwrap();
        assert_eq!(car.records, [7, joaat("mine_kit"), joaat("mine_name")]);
    }
}
