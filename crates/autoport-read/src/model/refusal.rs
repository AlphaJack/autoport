//! Why a component is not loaded and why a pack does not read: variants a caller can match, written
//! out by `Display` where a host prints them.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// An error of any of the crate's steps, kept whole (its type and source) behind a cheap clone.
///
/// Not an `Error` itself, so that any error converts into it with `?` or `.into()`.
#[derive(Debug, Clone)]
pub struct Failure(Arc<dyn std::error::Error + Send + Sync>);

impl Failure {
    /// The error as it was returned.
    #[must_use]
    pub fn error(&self) -> &(dyn std::error::Error + Send + Sync + 'static) {
        &*self.0
    }
}

impl<E: std::error::Error + Send + Sync + 'static> From<E> for Failure {
    fn from(e: E) -> Self {
        Self(Arc::new(e))
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// The same failure, not an equal one: errors have no equality of their own, and a component's
/// [`super::Support`] is compared with `Ready`.
impl PartialEq for Failure {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for Failure {}

/// `error`, of a pack made with another pack installed: the bytes it expects are that pack's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeOver<E> {
    pub error: E,
    /// The other pack's component, as `id / label`.
    pub pack: String,
}

impl<E: fmt::Display> fmt::Display for MadeOver<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}; the bytes it expects are what {} puts there: it was made with that pack installed",
            self.error, self.pack
        )
    }
}

/// Why a component will not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refusal {
    /// An s21 car whose launcher switch `<folder>.dll` is renamed `<folder>.disabled`.
    SwitchedOff,
    /// A bikepack's `pack.json` without `base`.
    NoBikePackDonor,
    /// An `lncar.json` with `enabled: false`, or a car `LNcarLoader`'s `cars.json` turns off.
    LncarOff,
    /// An `lncar.json` without `baseCar`: laid out as an `s21car.json`.
    NoLncarDonor,
    /// A Vehicle Forge `package.json` without a donor.
    NoForgeDonor,
    /// A build recipe without its car or its donor.
    NoRecipeCar,
    /// A `stream` folder of V resources (RSC7) and none of the game's.
    VResources,
    /// A `stream` folder with the same files as this one of the pack (another version of the car).
    SameFiles(PathBuf),
    /// A `patches.txt` of a car the pack's installer data also holds.
    InstallerUsed,
    /// A VI-VehicleMods patch of the PS5 game: its game id and game version.
    Ps5 { id: String, version: String },
    /// A Vehicle Forge package its own checks or files do not pass.
    Forge(Vec<ForgeFault>),
    /// Built, rebuilt or checked, and that failed.
    Failed(Failure),
    /// Its ranges' bytes are not the game's but another pack's.
    MadeOver(MadeOver<Failure>),
    /// An `OpenSix` Lite pack whose car fix loads in its place: the fix, as `id / label`.
    Fixed(String),
    /// A Vehicle Forge package update, read over the package it updates: that one, as `id / label`.
    Updates(String),
    /// A Vehicle Forge package update with no package it updates among the packs: what it needs.
    NoUpdateBase(String),
    /// A vicerpf mod made for Vice City Studio's own vicerpf: its first such file, in the mod.
    StudioAdditions(String),
    /// A mod folder with no manifest inside or around another such folder: that one, in the pack.
    NestedMods(PathBuf),
    /// A Vice City Studio mod of nothing but the studio's own folders.
    StudioOnly,
    /// A Keystone mod in its `.disabled` folder.
    KeystoneOff,
    /// A mod-loader-ext mod whose folder holds a `.disabled` file.
    MarkedOff,
    /// A car of `CarsVIMod`'s showroom: a 3D source.
    Showroom,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SwitchedOff => {
                f.write_str("switched off: its `.dll` switch is renamed `.disabled`")
            }
            Self::NoBikePackDonor => f.write_str("pack.json names no donor (`base`)"),
            Self::LncarOff => {
                f.write_str("switched off: `enabled` is false in lncar.json, or cars.json turns it off")
            }
            Self::NoLncarDonor => f.write_str(
                "lncar.json names no stock car (`baseCar`): its grafts and register are laid out as an s21car.json's; rename it s21car.json",
            ),
            Self::NoForgeDonor => f.write_str("package.json names no donor"),
            Self::NoRecipeCar => f.write_str("the recipe names no car or no donor"),
            Self::VResources => {
                f.write_str("V resources (RSC7: .yft, .ytd); convert them for VI first")
            }
            Self::SameFiles(first) => write!(
                f,
                "same files as {}, another version of the car in this pack: that one is used",
                first.display()
            ),
            Self::InstallerUsed => {
                f.write_str("same car as the pack's installer data, which is used instead")
            }
            Self::Ps5 { id, version } => write!(
                f,
                "made for the PS5 game ({} {version}): byte ranges of its archives, not the PC game's",
                id.to_ascii_uppercase()
            ),
            Self::Forge(faults) => {
                for (i, fault) in faults.iter().enumerate() {
                    if i > 0 {
                        f.write_str("; ")?;
                    }
                    write!(f, "{fault}")?;
                }
                Ok(())
            }
            Self::Failed(e) => write!(f, "{e}"),
            Self::MadeOver(m) => write!(f, "{m}"),
            Self::Fixed(by) => write!(f, "its car fix {by} loads in its place"),
            Self::Updates(base) => {
                write!(f, "an update of {base}: its models load over that car's")
            }
            Self::NoUpdateBase(base) => write!(
                f,
                "an update: it needs {base} in cars/, with the files its manifest.json names"
            ),
            Self::StudioAdditions(file) => write!(
                f,
                "{file}: made for Vice City Studio's own vicerpf (a .vcsadd change, or a file ending in its VCSVIRT, VCSLIKE or VCSDEP tag), which only the studio's installer applies"
            ),
            Self::NestedMods(other) => write!(
                f,
                "another mod's folder, {}, lies inside or around its own, and neither has a vicerpf-mod.json: which files are whose is unclear",
                other.display()
            ),
            Self::StudioOnly => f.write_str(
                "only Vice City Studio's own files (vcs/: its scripts and buttons), no file of the game",
            ),
            Self::KeystoneOff => f.write_str("switched off: it lies in Keystone's .disabled folder"),
            Self::MarkedOff => f.write_str("switched off: its folder holds a .disabled file"),
            Self::Showroom => f.write_str(
                "a 3D source (a .glb and its settings): CarsVIMod's workshop builds the car on the game; open it there",
            ),
        }
    }
}

impl<E: std::error::Error + Send + Sync + 'static> From<E> for Refusal {
    fn from(e: E) -> Self {
        Self::Failed(e.into())
    }
}

/// What keeps a Vehicle Forge package from loading.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ForgeFault {
    /// Its `modelId` is not one VISE takes.
    NotModelId(String),
    /// Its component catalog does not read.
    Catalogue(Failure),
    /// Its handling overrides or its names do not read (`read/forge.rs` `edits`).
    Edits(Failure),
    /// One of Vehicle Forge's own checks (`read::forge::checks`).
    Check(ForgeCheck),
    /// A file whose SHA-256 is not the one `package.json` lists for it.
    NotListed(String),
}

impl fmt::Display for ForgeFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotModelId(name) => write!(f, "{name}: not a model id"),
            Self::Catalogue(e) | Self::Edits(e) => write!(f, "{e}"),
            Self::Check(why) => write!(f, "Vehicle Forge would refuse it: {why}"),
            Self::NotListed(file) => write!(f, "{file}: not the file package.json lists"),
        }
    }
}

/// A check of Vehicle Forge's that a package fails (`read::forge::checks`).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ForgeCheck {
    /// Not one of the donors it builds from.
    Donor(String),
    Build,
    Catalogue,
    ModelId,
    ModelHash,
    InfoKey,
    Files,
    /// `handlingRevision` without a private handling clone.
    RevisionWithoutClone,
    /// `handlingOverrides` without a private handling clone.
    OverridesWithoutClone,
    /// A `handlingOverrides` value outside its limits.
    OverrideValue(String),
    /// A `handlingOverrides` field the donor takes none of.
    OverrideField {
        field: String,
        donor: String,
    },
    Layout {
        layout: String,
        donor: String,
    },
    Class(String),
    OmitVisuals,
    RetainWindows,
    /// A fixed profile with a visual, wheel or paint edit.
    FixedEdit(String),
    /// A fixed profile without a current private handling clone, or with retained windows.
    FixedHandling(String),
    DeviantHandling,
    DeviantEdit,
    Panels,
    /// `donorWheelCatalog` other than 1, or with both the rims and tyres of its own.
    DonorWheels,
}

impl fmt::Display for ForgeCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Donor(d) => write!(f, "donor {d:?} is not one of its donors"),
            Self::Build => f.write_str("build is not 1.0.2.1"),
            Self::Catalogue => f.write_str("componentCatalog is not its donor's startup profile"),
            Self::ModelId => f.write_str("modelId is not a model id"),
            Self::ModelHash => f.write_str("modelHash is not the model id's"),
            Self::InfoKey => f.write_str("infoKey is not its vehicleinfostr's"),
            Self::Files => f.write_str("files are not its set"),
            Self::RevisionWithoutClone => {
                f.write_str("handlingRevision without a private handling clone")
            }
            Self::OverridesWithoutClone => {
                f.write_str("handlingOverrides without a private handling clone")
            }
            Self::OverrideValue(k) => write!(f, "handlingOverrides {k} is not a value it takes"),
            Self::OverrideField { field, donor } => {
                write!(
                    f,
                    "handlingOverrides {field} is not one it takes for {donor}"
                )
            }
            Self::Layout { layout, donor } => {
                write!(f, "occupantLayout {layout} is not one {donor} takes")
            }
            Self::Class(c) => write!(f, "vehicleClass {c} is not one it offers"),
            Self::OmitVisuals => {
                f.write_str("omitVisuals names an attachment it does not take off")
            }
            Self::RetainWindows => f.write_str("retainDonorWindows is not true or false"),
            Self::FixedEdit(d) => write!(f, "{d} takes no visual, wheel or paint edit"),
            Self::FixedHandling(d) => write!(
                f,
                "{d} needs a current private handling clone and no retained windows"
            ),
            Self::DeviantHandling => {
                f.write_str("deviant needs retained windows and a current private handling clone")
            }
            Self::DeviantEdit => f.write_str("deviant takes no fit edit"),
            Self::Panels => {
                f.write_str("retained windows need all four moving panels of every model")
            }
            Self::DonorWheels => f.write_str(
                "donorWheelCatalog is not 1, or the car has the rims and tyres of its own",
            ),
        }
    }
}

/// Why a pack, or a file of it, does not read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PackError {
    /// No file of it is in a layout Autoport knows.
    NoLayout,
    /// The archive dropped in the packs folder does not unpack.
    Unpack(Failure),
    /// A file that looks like a known layout does not read as one.
    Unread { path: PathBuf, error: Failure },
    /// A bikepack whose `pack.json` has no name.
    Unnamed(PathBuf),
    /// A build recipe too big to read whole.
    TooBig(PathBuf),
    /// Before/after blocks, and no installer script names their archive.
    NoBlockArchive,
    /// An XOR delta, and no installer script names its archive.
    NoDeltaArchive(PathBuf),
}

impl PackError {
    /// `path` did not read: `error`.
    #[must_use]
    pub fn unread(path: impl Into<PathBuf>, error: impl Into<Failure>) -> Self {
        Self::Unread {
            path: path.into(),
            error: error.into(),
        }
    }
}

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLayout => f.write_str("no car files found in a layout Autoport knows"),
            Self::Unpack(e) => write!(f, "could not unpack: {e}"),
            Self::Unread { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Unnamed(path) => write!(f, "{}: pack.json has no name", path.display()),
            Self::TooBig(path) => write!(f, "{}: too big", path.display()),
            Self::NoBlockArchive => {
                f.write_str("before/after blocks, but no script says which archive")
            }
            Self::NoDeltaArchive(path) => write!(
                f,
                "{}: no script says which archive it changes",
                path.display()
            ),
        }
    }
}

impl std::error::Error for PackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unpack(e) | Self::Unread { error: e, .. } => Some(e.error()),
            _ => None,
        }
    }
}
