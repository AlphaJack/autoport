//! What a pack holds, independent of the format it came in.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use autoport_ir::ir::engine::EngineSound;
use autoport_ir::ir::forge_update::ForgeUpdate;
use autoport_ir::ir::vise_package::Package;
use autoport_ir::ir::{Aspects, ForgeEdits, Format, Range, installer, lncar, recipe};

mod refusal;

pub use refusal::{Failure, ForgeCheck, ForgeFault, MadeOver, PackError, Refusal};

/// How far `Autoport` can take a component today.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Support {
    /// Can be served now, given the game's files.
    Ready,
    /// Read and understood, not served as read: built at start (then [`Support::Ready`] or
    /// [`Support::Refused`]), or waiting on what it lacks. Why, as the log says it.
    Planned(&'static str),
    /// Will not be loaded, and why.
    Refused(Refusal),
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
    /// What of each car it names it changes besides its byte ranges, which tell their own
    /// ([`Range::changes`]), as its reader tells: [`Aspects::ALL`] when it does not. Two
    /// replacements of one stock car clash only on what both change (`plan.rs`).
    pub changes: Aspects,
    /// Other folders its data may lie in, in turn: its pack's top (the archive's unpacked copy
    /// for an archive), the pack folder holding that archive when it was inside one, then the cars
    /// folder (data dropped loose there).
    pub outer: Vec<PathBuf>,
    /// The stock car whose engine sound its new car takes, when the pack names one (an s21 car's
    /// `sound` or `audio`): `autoport_runtime::sound`.
    pub sound: Option<String>,
    /// The stock car its new car is made like, when its files say (an s21 car's model grafts).
    pub like: Option<String>,
    /// The copy of its pack's shared files its own plugin puts in place at start, when it has one
    /// (the V Cars packs').
    pub staged: Option<StagedCopy>,
    /// Whole game files its pack's installer would put in the game's `mods/` folder for it, served
    /// as they are (a Vehicle Forge package's prepared audio metadata, `registry/<variant>/mods/`;
    /// a ViceHook package's loose `data/<mount>/<path>`).
    pub loose: Vec<LooseFile>,
    /// A Vehicle Forge installed add-on's own edits of its car copy, decoded from its
    /// `package.json` when scanned (`read/forge.rs` `edits`).
    pub forge: Option<ForgeEdits>,
    /// Its car's own recorded engine sound, when the pack ships one (a hazey sound pack).
    pub engine: Option<EngineSound>,
    /// What a Vehicle Forge package update says of the package it updates, when it is one (the
    /// Revuelto's C69): paired with that package when loaded (`load/forge_update.rs`).
    pub update: Option<ForgeUpdate>,
    /// The folder of the models of the update paired with it, read over its own.
    pub updated: Option<PathBuf>,
    /// A VISE package's rows of the shared tables and stock entries under new keys (its `tables/`
    /// and `entries/`), decoded when scanned (`read/scan/vise_package.rs`), when it has any.
    pub vise: Option<Arc<Package>>,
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
/// pack's root. FORMATS.md -> "VISE package (`stream/`, `.dgtex`)".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedCopy {
    /// The folder's number (`NNNN`): of the copies of all kept packs, the highest is used
    /// ([`Self::chosen`]).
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

    /// The copy used of those `components` have, as the packs' plugin (`gta5cars-<pack>.asi`)
    /// picks one of the installed copies: the highest [`Self::order`], of equals the greatest
    /// folder name (bytewise, `0010-vigilante` over `0010-pack2`), the first of the same folder.
    pub fn chosen<'a>(components: impl Iterator<Item = &'a Component>) -> Option<&'a Self> {
        components
            .filter_map(|c| c.staged.as_ref())
            .min_by_key(|s| std::cmp::Reverse((s.order, s.folder())))
    }

    /// The copy's folder name (`0018-supercars`, the parent of [`Self::files`]), as bytes.
    fn folder(&self) -> &[u8] {
        (self.files.parent().and_then(Path::file_name)).map_or(&[], |n| n.as_encoded_bytes())
    }
}

/// A new car vicerpf's `car copy` makes, or a vicerpf mod made from one.
#[derive(Debug, Clone, PartialEq)]
pub struct CarCopy {
    pub name: String,
    /// The name players see.
    pub shown: String,
    /// The stock car it is copied from; `None` for a vicerpf mod folder, which is the copy.
    pub donor: Option<String>,
    pub source: CopySource,
}

/// What a pack puts over the `car copy` output.
#[derive(Debug, Clone, PartialEq)]
pub enum CopySource {
    /// Nothing: the component's folder is a vicerpf mod, the copy itself.
    ModFolder,
    /// An installer's `modifs.zip` (the component's path) with its `liste.txt`, decoded.
    Liste(Arc<installer::Installer>),
    /// The pack's own models, `<name>.zft`, `_mid`, `_hi` in the component's folder.
    Models,
    /// The pack's own models in the component's zip (a `.bikepack`), in any folder of it.
    ZipModels,
    /// An `MVP1` recipe (the component's path), decoded, built from `car copy` of each donor it
    /// names.
    Recipe(Arc<recipe::Build>),
    /// An `OpenSix` vehicle pack's models: the component's file, or its entry of this path when the
    /// file is a package (`.o6mod`).
    OpenSix(Option<String>),
    /// An `lncar.json` (the component's folder holds it), decoded: the models it names over the
    /// copy's.
    Lncar(Arc<lncar::Lncar>),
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
            changes: Aspects::ALL,
            outer: Vec::new(),
            sound: None,
            like: None,
            staged: None,
            loose: Vec::new(),
            forge: None,
            engine: None,
            update: None,
            updated: None,
            vise: None,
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
    /// A PengVIn plugin (`.so`) with code of its own, as the F1 pack's `libf1_sound.so`: not
    /// loaded.
    LinuxPlugin,
    /// A Luau script: runs under VISE when the user installs it there.
    Luau,
    /// A Luau script of VISE's flat layout, `scripts/<name>.luau`: the VISE package runs it with
    /// its pack's car (`ir::script`).
    PackScript,
    /// A `.lua` script: for another runtime (`FiveM`, `AmericasM`); VISE's script loader takes only
    /// `.luau` (vise-menu `is_valid_luau_filename`).
    Lua,
    /// A loader the pack bundles (`LOADERS` in `scan.rs`).
    ///
    /// VODKA-CarPacks, s21carloader, its forks and its Linux port, carloader, an `xinput1_4.dll`
    /// proxy, VISE's own files or a VISE folder of its own.
    BundledLoader,
    /// A loose file of a ViceHook package below `data/` that vise-vfs serves at no game path, but
    /// vicerpf's loader (`vicerpf_mods.dll`) may: at the top of `data/`, in `data/textures/` or
    /// `data/.vise_cache/`, or in a folder named `patches` or `.disabled`.
    MountedFile,
    /// A file of a VISE package's `assets/`, which only its own scripts load.
    PackageAssets,
    /// A mod in a file of its own, read as a pack of its own: VI Car Studio's one-file mod
    /// (`.dll`, `.so`) or a Keystone data mod's zipped vicerpf package.
    Wrapped,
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
