//! A car of any format, as the rows it puts in the game's tables (the car mod IR).
//!
//! A pack's component is a load plan: byte ranges and a recipe, the car's data left in the pack's
//! files. A [`Car`] holds what readers decode from those files: named fields where the code names
//! them ([`HandlingField`], [`CatalogueField`]), a table's own row encoding where it does not
//! ([`RowSet`]), and the byte ranges that stay undecoded ([`Car::raw`]). No field is invented: a
//! value without a known name stays raw.
//!
//! Readers fill it per format; the writers (the package's staging, an s21 car, a VISE package)
//! read it.

use std::collections::BTreeMap;
use std::path::PathBuf;

use vicerpf_cars::newcar::{self, HandlingValue};

use crate::error::{self, FileError};
use crate::files::Files;
use crate::names::{HandlingName, MetaFile};
use crate::span::Span;

mod aspect;
pub mod audio;
pub mod car_recipe;
pub mod catalogue;
pub mod class_shape;
pub mod copy;
pub mod ctex;
pub mod dfx2;
pub mod engine;
pub mod forge_update;
pub mod glow;
pub mod installer;
pub mod lamps;
pub mod lncar;
mod name;
pub mod opensix;
pub mod parts;
pub mod recipe;
pub mod runtime;
pub mod s21;
pub mod s21car;
pub mod script;
pub mod shared;
mod source;
pub mod valet;
pub mod vise;
pub mod vise_package;
pub mod vrv1;
pub mod workshop;

pub use aspect::{Aspect, Aspects};
pub use name::{ModelName, Renaming};
pub use source::{DataRef, FileStock, Format, Range};

/// A value of a handling record, by its record type and the field's path in it
/// (`newcar::HandlingValue`: `a7494918[0].72d22009`).
pub type HandlingField = HandlingValue;

/// A field of a new car's catalogue rows, by its name in the table's own schema.
pub type CatalogueField = catalogue::Set;

/// A Vehicle Forge installed add-on's own edits of its car copy, decoded from its `package.json`
/// (`read/forge.rs` `edits`); `write/forge.rs` puts them in the copy.
#[derive(Debug, Clone, Default)]
pub struct ForgeEdits {
    /// Its `handlingOverrides`, as fields of the handling records.
    pub handling: Vec<HandlingField>,
    /// Its names for the text tables, by label key, none empty; `None` when it names none (no
    /// label version).
    pub texts: Option<Vec<(String, String)>>,
    /// Whether the copy's class file keeps the donor's wheel header under the car's name.
    pub wheel_header: WheelHeader,
}

/// The donor's wheel header in a Vehicle Forge car's component catalogue.
///
/// `06b510a2`: its wheel mounts and sizes. Vehicle Forge binds it only with `donorWheelCatalog`
/// (`research/startup_component.py` `prepare`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WheelHeader {
    #[default]
    Donor,
    Off,
}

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
#[doc(hidden)]
#[must_use]
pub fn named(name: HandlingName) -> Option<(u32, &'static [&'static str])> {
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
    /// What of it its component changes, as its reader tells ([`Aspects::ALL`] when it does not):
    /// two replacements of one stock car clash only on what both change (`plan.rs`).
    pub changes: Aspects,
    /// The stock car whose engine sound it takes, when its files name one (`crate::sound`).
    pub sound: Option<ModelName>,
    /// What its component changes in the game's sound objects, read off the whole
    /// `game_common.dat581.rel` it ships (`autoport_read::read::audio`); on the car that had the file.
    pub audio: Option<audio::Sounds>,
    /// What it does as the game runs, which a script of the package applies.
    pub runtime: Option<runtime::Runtime>,
    /// Catalogue items it adds (Valet's `[item]` and `[part<n>]`), which the package's
    /// `modshop/` gives VISE (`write/modshop.rs`).
    pub items: Vec<valet::Item>,
    /// Its own recorded engine sound, which a script of the package plays.
    pub engine: Option<engine::EngineSound>,
    /// Points of light it adds to its lamps, which the s21 writer puts in its model item.
    pub glow: Option<glow::Glow>,
    /// Its pack's own VISE scripts, which the package runs: on the pack's first kept car.
    pub script: Option<script::PackScript>,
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

/// The bytes of `assets` that are files ([`Asset::File`]), by name; the rest are no vicerpf
/// mod's files.
///
/// # Errors
/// A file does not read.
pub fn asset_files(
    fs: &dyn Files,
    assets: &[Named],
) -> Result<BTreeMap<String, Vec<u8>>, FileError> {
    let mut out = BTreeMap::new();
    for n in assets {
        if let Asset::File { path, offset, len } = &n.asset {
            let b = read_part(
                fs,
                path,
                Span {
                    at: *offset,
                    len: *len,
                },
            )
            .map_err(error::at(path))?;
            out.insert(n.name.clone(), b);
        }
    }
    Ok(out)
}

/// `len` bytes of the file at `path` from `offset`.
fn read_part(fs: &dyn Files, path: &std::path::Path, span: Span<u64>) -> std::io::Result<Vec<u8>> {
    let Span { at: offset, len } = span;
    let len = usize::try_from(len)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    fs.read_at(path, offset, len).map(Vec::from)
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
    /// The live displays' list (s21 part `screens`): `data.rpf` entry `aa7997c3187b98b9`, a row
    /// per model keyed by its 64-bit name code.
    Screens,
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
    /// An `S21REG01` fragment, decoded (`s21build::register::merge`).
    Register(s21::Fragment),
    /// An `S21PSIN1` append, decoded (`s21build::lists::psin_append`).
    PsinAppend(s21::Append),
    /// A vicerpf `*.patch.json` (`patch::apply_text`).
    XmlPatch(String),
    /// An `S21DIFF1` over the stock entry of its table, and the entry's virtual size after it (0:
    /// the stock's).
    Diff { diff: s21::Diff, virt: u64 },
    /// The whole entry, and its virtual size. Kept as the pack's bytes: it takes the stock entry's
    /// place whole, whatever table it is (s21 grafts, a PROJECT OASIS handling file), so nothing
    /// merges rows into it and no decoder of each table's layout is needed.
    Whole { bytes: bytes::Bytes, virt: u64 },
    /// A walk list entry, added by its key (`s21build::register::walk_merge`).
    Walk(s21::WalkEntry),
    /// Tint items, XML text, put after the last (`s21build::lists::tints_merge`).
    Tints(String),
    /// Items of the rig set manager, put before its end marker (`s21build::lists::rig_merge`):
    /// their `RBF0` encoding, as s21build takes them, with no item layout known to split them by.
    RigItems(Vec<u8>),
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

impl Car {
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
            changes: Aspects::ALL,
            sound: None,
            audio: None,
            runtime: None,
            items: Vec::new(),
            engine: None,
            glow: None,
            script: None,
            from,
        }
    }
}

impl Origin {
    /// `pack / label`, as the log names a component.
    #[must_use]
    pub fn name(&self) -> String {
        format!("{} / {}", self.pack, self.label)
    }
}
