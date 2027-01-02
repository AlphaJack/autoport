//! Where a car's data comes from: the layout of the pack it was read from, and the byte ranges of the
//! game's files it changes, served as the pack stores them.

use std::fmt;
use std::path::PathBuf;

use super::Aspects;

/// The layouts car packs ship in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Format {
    /// an installer's `.dat` of raw archive ranges (Kagasaki: `M4CYMOD1`, `REVUMOD1`, `GT3MOD01`, ...).
    RangeDat,
    /// hazey's installer `car.dat` (`AUTOPAK1`), raw archive ranges for several files.
    AutoPak,
    /// `patches.txt` (`VIda`, vodka-carpacks): decoded resources served at archive offsets.
    PatchesTxt,
    /// s21carloader car folder (`s21car.json`).
    S21,
    /// `.s21diff` files dropped into another s21 car's folder (shared lists such as dials).
    S21Shared,
    /// The grafts of s21carloader's or `LNcarLoader`'s `shared/shared.json`: stock entries replaced.
    S21Grafts,
    /// vise-vfs loose files (`mods/stream/...`, `mods/<mount>/...`).
    ViseStream,
    /// Czft replacement files (`carloader/<model>_hi.zft`, `<model>.ctex`; `CarsVIMod`: `CarsVIMod/cars/`).
    CzftReplace,
    /// Czft add-on (`carloader/new/<car>/` or an installer's `car/<car>/car.txt`).
    CzftAddon,
    /// vicerpf-modloader (`vicerpf-mod.json`, or an installer's `modifs.zip` + `liste.txt`).
    Vicerpf,
    /// Vehicle Forge project (`*.vehicle`).
    VehicleForge,
    /// Valoria's `recipe.bin` (`VRV1`), rebuilt against the player's own archive.
    Recipe,
    /// Holovatts' `.bikepack` (a zip: `pack.json` + `bike/` files), an add-on bike for Czft.
    BikePack,
    /// an s21 car packed inside its own Windows DLL (`<car>.dll` holding `s21car.json`).
    S21Dll,
    /// one archive range as an XOR delta against the stock bytes (RDTK's `.delta`, `.pmdelta`).
    XorDelta,
    /// model files by stock name lying loose in a pack (an installer copies them to vise-vfs).
    LooseModels,
    /// vise-textures `.dgtex` files.
    ViseTextures,
    /// `<offset>.<before>` + `<offset>.<after>` pairs of raw archive bytes.
    BeforeAfter,
    /// A build recipe (`MVP1`, Principe Multivia): files rebuilt from stock models of the game.
    BuildRecipe,
    /// `OpenSix` Lite: archive entries redirected to data appended to a game file.
    OpenSixLite,
    /// An `OpenSix` Lite pack's car fix: its own list, and DFX2 edits (`edits-*.bin`) of the data
    /// that pack appends.
    OpenSixFix,
    /// a PROJECT OASIS add-on (`.viCAR`: `workshop.json`, Vehicle Forge's add-on set in `resources/`).
    OasisAddon,
    /// a PROJECT OASIS project (`.oasis`: `project.json` and `source.glb`), a 3D source.
    OasisProject,
    /// A PROJECT OASIS independent install (`mods/stream/vi-workshop-independent/`): new cars with
    /// no donor, their models and startup records in `addon/`, and the game's tables they grow
    /// shipped whole beside them.
    OasisIndependent,
    /// VI-VehicleMods' car patch (`.vmpatch`, `VIMODPT1`): byte ranges of the PS5 game's archive.
    VmPatch,
    /// A car recipe (`installer/car.json`): tables and stream parts built from the game at start.
    CarRecipe,
    /// An `OpenSix` vehicle pack (`.o6veh`), alone or in a package (`.o6mod`): a new vehicle whose
    /// models are made from a stock donor's.
    OpenSixVehicle,
    /// An `LNcarLoader` add-on (`lncar.json` with `baseCar`): a stock car copied, with its models.
    Lncar,
    /// Whole game files served at their path in a mount (`<mount>:/<path>`), as vise-vfs's loose
    /// mount serves its `overrides/<mount>/<path>`: a ViceHook package's loose
    /// `data/<mount>/<path>`, which vicerpf's loader serves the same way.
    MountedFiles,
    /// A mod-loader-ext mod (`mods/<mod>/rpf/`, `files/`): whole archives and files of the game
    /// folder, served in place of the game's as [`Format::MountedFiles`] are.
    LoaderExt,
    /// A car of `CarsVIMod`'s showroom (`index.json` and a `.glb`): a 3D source.
    Showroom,
    /// What vise-vfs takes from a VISE package a pack ships (`packages/<id>/`) besides its
    /// `stream/` and `textures/`: byte ranges (`ranges/ranges.json`), whole game files
    /// (`overrides/<mount>/<path>`) and patches (`patches/`).
    VisePackage,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::RangeDat => "byte-range .dat",
            Self::AutoPak => "AUTOPAK car.dat",
            Self::PatchesTxt => "patches.txt",
            Self::S21 => "s21 add-on",
            Self::S21Shared => "s21 shared list",
            Self::S21Grafts => "s21 shared grafts",
            Self::ViseStream | Self::VisePackage => "VISE package",
            Self::CzftReplace => "Czft replacement",
            Self::CzftAddon => "Czft add-on",
            Self::Vicerpf => "vicerpf mod",
            Self::VehicleForge => "Vehicle Forge project",
            Self::Recipe => "VRV1 recipe",
            Self::BikePack => "bikepack add-on",
            Self::S21Dll => "s21 car in a DLL",
            Self::XorDelta => "XOR range delta",
            Self::LooseModels => "loose models",
            Self::ViseTextures => "vise-textures",
            Self::BeforeAfter => "before/after blocks",
            Self::BuildRecipe => "MVP1 build recipe",
            Self::OpenSixLite => "OpenSix Lite redirects",
            Self::OpenSixFix => "OpenSix Lite car fix",
            Self::OasisAddon => "OASIS add-on",
            Self::OasisProject => "OASIS project",
            Self::OasisIndependent => "OASIS independent install",
            Self::VmPatch => "VI-VehicleMods car patch",
            Self::CarRecipe => "car.json recipe",
            Self::OpenSixVehicle => "OpenSix vehicle pack",
            Self::Lncar => "LNcarLoader add-on",
            Self::MountedFiles => "loose game files",
            Self::LoaderExt => "mod-loader-ext files",
            Self::Showroom => "CarsVIMod showroom car",
        })
    }
}

/// Where data for a range comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataRef {
    pub path: PathBuf,
    pub offset: u64,
    pub len: u64,
    /// The stored bytes are a zlib stream (2-byte header, then deflate).
    pub zlib: bool,
    /// The stored bytes are a delta: the bytes to serve are the game's own XOR these.
    pub xor: bool,
}

/// The whole game file a pack was made for, when it records that rather than the range's bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStock {
    pub size: u64,
    /// SHA-256 of the whole stock file (checked once per file and cached).
    pub sha256: Option<[u8; 32]>,
}

/// Bytes of a game file the component changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Range {
    /// File name relative to the game folder, `/`-separated, e.g. `levels.rpf`.
    pub file: String,
    pub offset: u64,
    /// Length on disk for raw ranges; length of the decoded resource for `decoded` ones.
    pub len: u64,
    /// The bytes are what the archive stores (raw). Otherwise they are a decoded resource served
    /// to a read that starts at `offset`.
    pub raw: bool,
    /// SHA-256 of the game's own bytes there, when the pack records it.
    pub old_sha256: Option<[u8; 32]>,
    /// SHA-256 of the bytes served, when the pack records it.
    pub new_sha256: Option<[u8; 32]>,
    pub file_stock: Option<FileStock>,
    pub data: DataRef,
    /// The raw bytes fall in a table of the game (entry type [`crate::game::TABLE`]):
    /// data many cars share, such as the light dots, not a car's own model. Two cars' table
    /// ranges don't clash: the table is merged (`write::tables`). Set from the game
    /// before planning (`load::mark_tables`).
    pub table: bool,
    /// What of a car the entry its bytes fall in holds (its models, its handling rows, ...), as
    /// the game tells before planning (`load::mark_tables`): [`Aspects::ALL`] until then.
    pub aspects: Aspects,
}

impl Range {
    #[must_use]
    pub fn end(&self) -> u64 {
        self.offset.saturating_add(self.len)
    }

    /// What of a car its bytes may change: what the entry they fall in holds, of what its game
    /// file may hold ([`Aspects::in_file`]). Two packs replacing one car clash on it only
    /// when both change the same part of it (`plan.rs`).
    #[must_use]
    pub fn changes(&self) -> Aspects {
        let told = self.aspects.and(Aspects::in_file(&self.file));
        if told.is_empty() {
            Aspects::in_file(&self.file)
        } else {
            told
        }
    }

    /// What the ranges `ranges` change ([`Self::changes`]), with `besides`.
    #[must_use]
    pub fn all_changes<'a>(
        ranges: impl IntoIterator<Item = &'a Self>,
        besides: Aspects,
    ) -> Aspects {
        (ranges.into_iter()).fold(besides, |a, r| a.or(r.changes()))
    }
}
