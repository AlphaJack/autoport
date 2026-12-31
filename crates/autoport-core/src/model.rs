//! What a pack holds, independent of the format it came in.

use std::fmt;
use std::path::{Path, PathBuf};

mod refusal;

pub use refusal::{Failure, ForgeCheck, ForgeFault, MadeOver, PackError, Refusal};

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
    /// VI-VehicleMods' car patch (`.vmpatch`, `VIMODPT1`): byte ranges of the PS5 game's archive.
    VmPatch,
    /// A car recipe (`installer/car.json`): tables and stream parts built from the game at start.
    CarRecipe,
    /// An `OpenSix` vehicle pack (`.o6veh`), alone or in a package (`.o6mod`): a new vehicle whose
    /// models are made from a stock donor's.
    OpenSixVehicle,
    /// An `LNcarLoader` add-on (`lncar.json` with `baseCar`): a stock car copied, with its models.
    Lncar,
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
            Self::ViseStream => "vise-vfs files",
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
            Self::VmPatch => "VI-VehicleMods car patch",
            Self::CarRecipe => "car.json recipe",
            Self::OpenSixVehicle => "OpenSix vehicle pack",
            Self::Lncar => "LNcarLoader add-on",
        })
    }
}

/// How far `Autoport` can take a component today.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Support {
    /// Can be served now, given the game's files.
    Ready,
    /// Read and understood; serving it needs a later milestone.
    Planned(&'static str),
    /// Will not be loaded, and why.
    Refused(Refusal),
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
    /// The raw bytes fall in a table of the game (entry type [`crate::read::game::TABLE`]):
    /// data many cars share, such as the light dots, not a car's own model. Two cars' table
    /// ranges don't clash: the table is merged ([`crate::write::tables`]). Set from the game
    /// before planning ([`crate::load::mark_tables`]).
    pub table: bool,
}

impl Range {
    #[must_use]
    pub fn end(&self) -> u64 {
        self.offset.saturating_add(self.len)
    }
}

/// One car's worth of a pack in one format.
#[derive(Debug, Clone)]
pub struct Component {
    pub format: Format,
    pub path: PathBuf,
    /// A name for the UI: the car's id or the file's name.
    pub label: String,
    /// Stock models this replaces (spawn names, lowercase), when known.
    pub replaces: Vec<String>,
    /// New models this adds (names, or `0x...` keys when only the hash is known).
    pub adds: Vec<String>,
    /// Shared tables this changes by key (`dials`, `vehicleinfo`, ...).
    pub tables: Vec<String>,
    pub ranges: Vec<Range>,
    pub support: Support,
    pub notes: Vec<String>,
    /// Files `Autoport` built for it from the game's own data (rebuilt resources), when it has.
    pub built: Option<PathBuf>,
    /// A new car made with vicerpf's `car copy` (`carcopy.rs`), when it is one.
    pub copy: Option<CarCopy>,
    /// Stock textures vise-vfs holds for the pack's models, by name hash (`.needs` sidecars,
    /// `package::needs`): the name-only entries of Czft `.ctex` files, and the `needs` of an s21
    /// car's new entries, with their donor's list when the `.like` sidecar names it by key only.
    pub requests: Vec<u64>,
    /// The 32-bit names of the records this adds to the game's vehicle register (an s21 car's own
    /// kits, texts and the rest), compared for clashes (`plan.rs`).
    pub records: Vec<u32>,
    /// Other folders its data may lie in, in turn: its pack's top (the archive's unpacked copy
    /// for an archive), the pack folder holding that archive when it was inside one, then the cars
    /// folder (data dropped loose there).
    pub outer: Vec<PathBuf>,
    /// The stock car whose engine sound its new car takes, when the pack names one (an s21 car's
    /// `sound` or `audio`): `crate::sound`.
    pub sound: Option<String>,
    /// The stock car its new car is made like, when its files say (an s21 car's model grafts).
    pub like: Option<String>,
    /// The copy of its pack's shared files its own plugin puts in place at start, when it has one
    /// (the V Cars packs').
    pub staged: Option<StagedCopy>,
    /// Whole game files its pack's installer would put in the game's `mods/` folder for it, served
    /// as they are (a Vehicle Forge package's prepared audio metadata, `registry/<variant>/mods/`).
    pub loose: Vec<LooseFile>,
}

/// A whole game file a pack serves through vise-vfs's loose mount (`mods/<path>`, Autoport's
/// `overrides/<path>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LooseFile {
    /// The file in the pack.
    pub path: PathBuf,
    /// Its path below the mount, a component each (`audio`, `config`, `game_common.dat581.rel`).
    pub at: Vec<String>,
    /// Its size.
    pub len: u64,
}

/// A copy of a pack's shared files its plugin puts in place at start.
///
/// The V Cars packs 1.3: `mods/gta5cars/<NNNN-name>/files/<path>.bin`, `files/` standing for the
/// pack's root. FORMATS.md -> "vise-vfs files".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedCopy {
    /// The folder's number (`NNNN`): of the copies of all kept packs, the highest is used.
    pub order: u32,
    /// Its `files/` folder.
    pub files: PathBuf,
    /// The component's folder below the pack's root (`mods/stream`), the same below [`Self::files`].
    pub at: PathBuf,
}

impl StagedCopy {
    /// The component's folder in the copy.
    #[must_use]
    pub fn dir(&self) -> PathBuf {
        self.files.join(&self.at)
    }

    /// The folder vise-vfs mounts as `mods/` in the copy: the one holding the component's
    /// `stream` folder.
    #[must_use]
    pub fn mount(&self) -> PathBuf {
        self.dir()
            .parent()
            .map_or_else(|| self.files.clone(), Path::to_path_buf)
    }

    /// The copy used of those `components` have: the highest [`Self::order`], the first of equals.
    pub fn chosen<'a>(components: impl Iterator<Item = &'a Component>) -> Option<&'a Self> {
        components
            .filter_map(|c| c.staged.as_ref())
            .min_by_key(|s| std::cmp::Reverse(s.order))
    }
}

/// A new car vicerpf's `car copy` makes, or a vicerpf mod made from one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CarCopy {
    pub name: String,
    /// The name players see.
    pub shown: String,
    /// The stock car it is copied from; `None` for a vicerpf mod folder, which is the copy.
    pub donor: Option<String>,
    pub source: CopySource,
}

/// What a pack puts over the `car copy` output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopySource {
    /// Nothing: the component's folder is a vicerpf mod, the copy itself.
    ModFolder,
    /// An installer's `modifs.zip` (the component's path) with its `liste.txt`.
    Liste,
    /// The pack's own models, `<name>.zft`, `_mid`, `_hi` in the component's folder.
    Models,
    /// The pack's own models in the component's zip (a `.bikepack`), in any folder of it.
    ZipModels,
    /// An `MVP1` recipe (the component's path), built from `car copy` of each donor it names.
    Recipe,
    /// An `OpenSix` vehicle pack's models: the component's file, or its entry of this path when the
    /// file is a package (`.o6mod`).
    OpenSix(Option<String>),
    /// An `lncar.json` (the component's folder holds it): the models it names over the copy's.
    Lncar,
}

impl Component {
    /// The models it adds, as text.
    pub fn add_names(&self) -> impl Iterator<Item = &str> {
        self.adds.iter().map(String::as_str)
    }

    pub fn new(format: Format, path: PathBuf, label: impl Into<String>) -> Self {
        Self {
            format,
            path,
            label: label.into(),
            replaces: Vec::new(),
            adds: Vec::new(),
            tables: Vec::new(),
            ranges: Vec::new(),
            support: Support::Ready,
            notes: Vec::new(),
            built: None,
            copy: None,
            requests: Vec::new(),
            records: Vec::new(),
            outer: Vec::new(),
            sound: None,
            like: None,
            staged: None,
            loose: Vec::new(),
        }
    }
}

/// What a file that is not data is, and why it is left alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Skipped {
    /// An installer or script (`.ps1`, `.py`, `.cmd`, `.bat`, `.exe`, `.sh`).
    Installer,
    /// An empty `<car>.dll` that a Windows launcher uses as an on/off switch.
    Switch,
    /// A Windows plugin (`.dll`, `.asi`) with code of its own: not loaded.
    WindowsPlugin,
    /// A Luau script: runs under VISE when the user installs it there.
    Luau,
    /// A `.lua` script: for another runtime (`FiveM`, `AmericasM`); VISE's script loader takes only
    /// `.luau` (vise-menu `is_valid_luau_filename`).
    Lua,
    /// A Windows loader the pack bundles (`LOADERS` in `scan.rs`: VODKA-CarPacks, s21carloader and
    /// its forks, carloader, an `xinput1_4.dll` proxy, VISE's own files or a VISE folder of its own).
    BundledLoader,
    /// A loose file of a ViceHook package at a game path (`data/<mount>/<path>`, not
    /// `data/stream/`): only vicerpf's loader (`vicerpf_mods.dll`) serves those.
    MountedFile,
    /// A file a Vehicle Forge package's installer prepared for the game's `mods/` folder
    /// (`registry/<variant>/mods/`): the catalogue and handling with the car's rows, which Autoport
    /// builds itself, or another variant's copy.
    Prepared,
}

#[derive(Debug, Clone)]
pub struct SkippedFile {
    pub path: PathBuf,
    pub why: Skipped,
}

/// One entry of the packs folder: a folder or an archive the user dropped there.
#[derive(Debug, Clone)]
pub struct Pack {
    /// The file or folder name in the packs folder.
    pub id: String,
    /// Where its files are (the folder itself, or where the archive was unpacked).
    pub root: PathBuf,
    pub components: Vec<Component>,
    pub skipped: Vec<SkippedFile>,
    /// Problems reading it (bad archive, unknown layout).
    pub errors: Vec<PackError>,
}

/// One file of Autoport's VISE package: where it comes from, and its path inside the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub src: PathBuf,
    pub rel: String,
}
