//! The names that packs and mods spell.
//!
//! A V car mod's metadata files, their XML elements and attributes, the handling fields Vehicle
//! Forge names, and an `s21car.json`'s keys and part kinds. Each name is written once, in a call of
//! `names!` below; code looks one up by its variant, never by a string: a misspelled variant does
//! not compile, a misspelled string finds nothing.

/// What every enum of `names!` has besides its text. A trait, so that an enum of `names!` that is not public
/// need not use every one.
pub trait Name: Sized + 'static {
    /// Every variant, in declaration order.
    const ALL: &'static [Self];

    /// The variant spelled `name`, as the files spell it.
    #[must_use]
    fn of(name: &str) -> Option<Self>;
}

/// Declares the enum `$name`, of visibility `$vis`, with the variant and the text of each name.
#[macro_export]
#[doc(hidden)]
macro_rules! names {
    ($(#[$meta:meta])* $vis:vis $name:ident { $($variant:ident = $text:literal,)* }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis enum $name {
            $(#[doc = concat!("`", $text, "`.")] $variant,)*
        }

        impl $name {
            /// The name as the files spell it.
            #[must_use]
            $vis const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text,)*
                }
            }
        }

        impl $crate::names::Name for $name {
            const ALL: &'static [Self] = &[$(Self::$variant,)*];

            fn of(name: &str) -> Option<Self> {
                match name {
                    $($text => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

names! {
    /// A metadata file of a V car mod, by its base name, lowercase.
    pub MetaFile {
        Handling = "handling.meta",
        Vehicles = "vehicles.meta",
        Variations = "carvariations.meta",
        Carcols = "carcols.meta",
    }
}

names! {
    /// An element or an attribute that a reader looks up: of a V metadata file, or of a table as vicerpf shows it.
    pub MetaTag {
        Item = "Item",
        ModelName = "modelName",
        HandlingId = "handlingId",
        AudioNameHash = "audioNameHash",
        VehicleClass = "vehicleClass",
        TxdName = "txdName",
        HandlingName = "handlingName",
        LightSettings = "lightSettings",
        SirenSettings = "sirenSettings",
        KitName = "kitName",
        Id = "id",
        Value = "value",
        Type = "type",
        Count = "n",
        Key = "key",
    }
}

names! {
    /// A handling field by its V name: Vehicle Forge's (`compiler/handling_catalog.py` `FIELDS`),
    /// those vicerpf's `gta5 handling` carries over (`docs/REFERENCE.md`) and those a Vehicle
    /// Workshop package sets (`package/handling.rs` `AIR`, `GEAR_DOORS`; `handling/tuning.rs`
    /// `FIELDS`, `SUSPENSION`).
    pub HandlingName {
        Mass = "fMass",
        EngineInertia = "fEngineInertia",
        BrakeForce = "fBrakeForce",
        SteeringLock = "fSteeringLock",
        SuspensionRaise = "fSuspensionRaise",
        DriveBiasFront = "fDriveBiasFront",
        BrakeBiasFront = "fBrakeBiasFront",
        HandBrakeForce = "fHandBrakeForce",
        TractionBiasFront = "fTractionBiasFront",
        LowSpeedTractionLossMult = "fLowSpeedTractionLossMult",
        InitialDriveMaxFlatVel = "fInitialDriveMaxFlatVel",
        SuspensionUpperLimit = "fSuspensionUpperLimit",
        SuspensionLowerLimit = "fSuspensionLowerLimit",
        InitialDragCoeff = "fInitialDragCoeff",
        CentreOfMassOffset = "vecCentreOfMassOffset",
        InertiaMultiplier = "vecInertiaMultiplier",
        EngineTorqueMultiplier = "fEngineTorqueMultiplier",
        OilVolume = "fOilVolume",
        SuspensionCompDamp = "fSuspensionCompDamp",
        SuspensionReboundDamp = "fSuspensionReboundDamp",
        AntiRollBarForce = "fAntiRollBarForce",
        Thrust = "fThrust",
        ThrustFallOff = "fThrustFallOff",
        ThrustVectoring = "fThrustVectoring",
        YawMult = "fYawMult",
        YawStabilise = "fYawStabilise",
        SideSlipMult = "fSideSlipMult",
        RollMult = "fRollMult",
        RollStabilise = "fRollStabilise",
        PitchMult = "fPitchMult",
        PitchStabilise = "fPitchStabilise",
        FormLiftMult = "fFormLiftMult",
        AttackLiftMult = "fAttackLiftMult",
        AttackDiveMult = "fAttackDiveMult",
        GearDownDragV = "fGearDownDragV",
        GearDownLiftMult = "fGearDownLiftMult",
        WindMult = "fWindMult",
        MoveRes = "fMoveRes",
        BodyDamageControlEffectMult = "fBodyDamageControlEffectMult",
        TurnRes = "vecTurnRes",
        SpeedRes = "vecSpeedRes",
        GearDoorFrontOpen = "fGearDoorFrontOpen",
        GearDoorRearOpen = "fGearDoorRearOpen",
        GearDoorRearOpen2 = "fGearDoorRearOpen2",
        GearDoorRearMOpen = "fGearDoorRearMOpen",
    }
}

names! {
    /// An s21 part kind (`s21car.json` `parts`), in the order s21build edits its lists.
    ///
    /// The three other class sheets' models and `screens` are the s21carloader Linux port's
    /// (1.3.0, its `s21build`'s `SHARED`).
    pub PartKind {
        Models = "models",
        RaidenModels = "raiden_models",
        FuriaModels = "furia_models",
        SultanModels = "sultan_models",
        Walk = "walk",
        Tints = "tints",
        Rig = "rig",
        Rims = "rims",
        Handling = "handling",
        Screens = "screens",
    }
}

names! {
    /// The extension of an s21 car's own file kinds (s21build `main.rs`, `reg.rs`, `vc.rs`): what
    /// each becomes is `FORMATS.md` -> "s21carloader".
    pub S21File {
        Diff = "s21diff",
        Patch = "s21patch",
        Register = "s21reg",
        Models = "s21models",
        Walk = "s21walk",
        Tints = "s21tints",
        Rig = "s21rig",
        Rims = "s21rims",
        Handling = "s21handling",
        Screens = "s21screens",
    }
}

names! {
    /// A key of an `s21car.json`: of the car, a graft or a part.
    pub S21Key {
        Name = "name",
        Grafts = "grafts",
        Parts = "parts",
        Register = "register",
        Patches = "patches",
        File = "file",
        Archive = "archive",
        Ty = "ty",
        Like = "like",
        Path = "path",
        From = "from",
        FromArchive = "from_archive",
        Virt = "virt",
        Needs = "needs",
        Kind = "kind",
        Content = "content",
        LiveDials = "live_dials",
        Sound = "sound",
        Audio = "audio",
        Model = "model",
    }
}

/// Where a vicerpf mod's language archives are.
pub const LANG: &str = "data.rpf/data/lang/";
/// What ends the name of a vicerpf mod's language archive.
pub const FINAL: &str = "_final.rpf";
/// What ends a mod's labels of a text table.
pub const JSON: &str = ".json";

/// A Czft add-on's installer's handling table and vehicle catalogue, next to the car's folder.
pub const CZFT_HANDLING: &str = "vehiclehandling.zmt";
pub const CZFT_CATALOGUE: &str = "merged.zmt";

/// The file of a Vehicle Forge installed add-on that holds its [`ForgeKey`]s.
pub const FORGE_MANIFEST: &str = "package.json";
/// The zip entry of a `.bikepack` with its settings.
pub const BIKEPACK_MANIFEST: &str = "pack.json";
/// The folder of a `.viCAR`'s models and data files, in its package folder.
pub const OASIS_RESOURCES: &str = "resources";
/// A list of byte ranges of the game's files and the chunks that replace them.
pub const PATCHES_TXT: &str = "patches.txt";

names! {
    /// A key of an add-on's `package.json` as Vehicle Forge installs it (`research/startup_package.py` `build`), or of
    /// one of its objects.
    pub ForgeKey {
        Version = "version",
        Build = "build",
        ModelId = "modelId",
        ModelHash = "modelHash",
        Donor = "donor",
        InfoKey = "infoKey",
        Files = "files",
        HandlingOverrides = "handlingOverrides",
        VehicleClass = "vehicleClass",
        ModelYear = "modelYear",
        OccupantLayout = "occupantLayout",
        PaintRgb = "paintRGB",
        Materials = "materials",
        LabelVersion = "labelVersion",
        Identity = "identity",
        Localization = "localization",
        PrivateHandlingInfo = "privateHandlingInfo",
        HandlingRevision = "handlingRevision",
        StartupBody = "startupBody",
        RetainDonorWindows = "retainDonorWindows",
        PanelSections = "panelSections",
        OmitVisuals = "omitVisuals",
        ImportedWheelAssembly = "importedWheelAssembly",
        DonorWheelCatalog = "donorWheelCatalog",
        ComponentCatalog = "componentCatalog",
        Binding = "binding",
        Profile = "profile",
        Variants = "variants",
        NativePart = "nativePart",
        Linear = "linear",
        Name = "name",
        Manufacturer = "manufacturer",
    }
}

names! {
    /// A key of a Vehicle Workshop package's JSON files (joe85/vehicle-workshop, `package/wheels.rs`,
    /// `package/handling.rs`, `lod.rs`): its `rvr-wheels.txt` and the flight modes of its
    /// `rvr-vtol.txt`, or of its `rvr-ground.txt`'s gearbox.
    pub WorkshopKey {
        Resources = "resources",
        Hashes = "hashes",
        Reference = "reference",
        Lods = "lods",
        Flying = "HANDLING_TYPE_FLYING",
        VerticalFlying = "HANDLING_TYPE_VERTICAL_FLYING",
        GearCount = "gearCount",
        Hydraulics = "__hydraulics",
    }
}

names! {
    /// A key of a car generator's project: Vehicle Forge's (`studio/project.py`), PROJECT OASIS's `project.json`
    /// (`src/ui/11-oasis-home.js`) or `workshop.json` (`desktop/GaragePackage.cs`).
    pub ProjectKey {
        Schema = "schema",
        Model = "model",
        Template = "template",
        Version = "version",
        Module = "module",
        Settings = "settings",
        Values = "values",
        Id = "id",
        Route = "route",
    }
}

names! {
    /// A key of an XOR delta's JSON manifest (`read/formats/xor_delta.rs`).
    pub DeltaKey {
        Offset = "offset",
        Length = "length",
        Files = "files",
        Original = "original",
        Components = "components",
    }
}

names! {
    /// A key of a Vehicle Forge package update's `manifest.json` (Kagasaki's Revuelto C69,
    /// `read/forge/update.rs`).
    pub UpdateKey {
        Model = "model",
        PackagePrefix = "package_prefix",
        Assets = "assets",
        Old = "old",
        New = "new",
        Payload = "payload",
        Variants = "variants",
        Files = "files",
        NewLength = "new_length",
        Length = "length",
        Delta = "delta",
        DeltaSha = "delta_sha",
        Audio = "audio",
        OldReport = "old_report",
        NewReport = "new_report",
        Records = "records",
        LampPositions = "lamp_positions",
    }
}

names! {
    /// A key of a `.bikepack`'s `pack.json`, or of its `credit`.
    pub BikePackKey {
        Name = "name",
        Shown = "title",
        Base = "base",
        Credit = "credit",
        License = "license",
        Handling = "handling",
        Lamps = "lamps",
        Box = "box",
    }
}

names! {
    /// A key of an `OpenSix` package's `package.json` or of one of its items, or of a vehicle
    /// pack's `manifest.json` or of one of its entries (`OpenSix` `Gta6ModPackageManifest`,
    /// `Gta6VehiclePackManifest`).
    pub OpenSixKey {
        Format = "format",
        Items = "items",
        Type = "type",
        File = "file",
        Name = "name",
        Donor = "donor",
        Entries = "entries",
        Entry = "entry",
        Flags = "flags",
        Kind = "kind",
        Shown = "displayName",
        Make = "makeName",
        LampMoves = "lampMoves",
        WheelSizes = "wheelSizes",
        Paints = "paints",
        Rim = "rim",
        SirenMounts = "sirenMounts",
        Size = "size",
        Shift = "shift",
        SeatMove = "seatMove",
        OwnWheels = "ownWheels",
    }
}

names! {
    /// A key of a vicerpf mod's XML patch (`*.patch.json`), or of one of its patches.
    pub PatchKey {
        Patches = "patches",
        Xpath = "xpath",
        Add = "add",
    }
}

names! {
    /// A key of a `vicerpf-mod.json`, or of one of its cars.
    pub VicerpfKey {
        Name = "name",
        Build = "build",
        Cars = "cars",
        Shown = "shown",
        Files = "files",
    }
}

names! {
    /// A key of ViceHook's `vicemod.json` that its installer requires.
    pub ViceModKey {
        Id = "id",
        Name = "name",
        Version = "version",
    }
}

names! {
    /// A key of `cars-metadata.json` (`write/metadata.rs`), or of one of its cars.
    pub CarsKey {
        Schema = "schema",
        Generator = "generator",
        Cars = "cars",
        Model = "model",
        Kind = "kind",
        StockName = "stock_name",
        Pack = "pack",
        Label = "label",
        Format = "format",
    }
}

names! {
    /// A key of a VISE package's `ranges/ranges.json` (`vise.byte_ranges.v1`), or of one of its
    /// ranges.
    pub ByteRangesKey {
        Schema = "schema",
        Description = "description",
        Ranges = "ranges",
        File = "file",
        Offset = "offset",
        Data = "data",
        Expect = "expect",
        ExpectSha256 = "expect_sha256",
        Note = "note",
    }
}

names! {
    /// A key of a VISE package's `vise.mod.json`.
    pub ViseModKey {
        Schema = "schema",
        Id = "id",
        Name = "name",
        Version = "version",
        Description = "description",
        Entry = "entry",
        LoadOrder = "load_order",
    }
}

names! {
    /// A key of a VISE package's `tables/tables.json` (`vise.table_merge.v1`), or of one of its
    /// parts, diffs or clones (`table_merge.hpp` `parse_manifest`).
    pub TableMergeKey {
        Schema = "schema",
        Description = "description",
        Vehicles = "vehicles",
        Register = "register",
        Parts = "parts",
        Diffs = "diffs",
        Clone = "clone",
        Table = "table",
        Data = "data",
        Note = "note",
        Entry = "entry",
        Ext = "ext",
        File = "file",
        Archive = "archive",
        From = "from",
        As = "as",
        Set = "set",
        Sheets = "sheets",
    }
}

names! {
    /// A key of a VISE package's `entries/entries.json` (`vise.stock_entries.v1`), or of one of its
    /// entries (`stock_entries.hpp`).
    pub StockEntriesKey {
        Schema = "schema",
        Description = "description",
        Entries = "entries",
        Key = "key",
        Name = "name",
        Ext = "ext",
        From = "from",
        File = "file",
        Archive = "archive",
        Diff = "diff",
        Note = "note",
    }
}

names! {
    /// A key of a `vise.xml_patch.v1` document, or of one of its operations (`xml_patch_engine.hpp` `fill_op`,
    /// `parse_patch_document`).
    pub(crate) XmlPatchKey {
        Schema = "schema",
        Mod = "mod",
        Target = "target",
        Ops = "ops",
        Op = "op",
        Path = "path",
        DedupeChild = "dedupe_child",
        DedupeValue = "dedupe_value",
        Xml = "xml",
    }
}

names! {
    /// A key of a car recipe (`installer/car.json`): of the car, its tables, parts and files.
    pub CarJsonKey {
        Id = "id",
        Name = "name",
        Donor = "donor",
        Other = "other",
        Tables = "tables",
        Parts = "parts",
        Files = "files",
        File = "file",
        Archive = "archive",
        Size = "size",
        Needed = "needed",
        Without = "without",
        Changes = "changes",
        Extra = "extra",
        Sha = "sha",
        ShaBoth = "shaBoth",
        ShaAlso = "shaAlso",
        Old = "old",
        Patch = "patch",
    }
}

names! {
    /// A key of `LNcarLoader`'s add-on manifest `lncar.json` or of its models, or of its switch list
    /// `cars.json` (`read/formats/lncar.rs`).
    pub LncarKey {
        Name = "name",
        Shown = "displayName",
        BaseCar = "baseCar",
        Audio = "audio",
        Raytracing = "raytracing",
        RtMode = "rtMode",
        Models = "models",
        Zfts = "zfts",
        Hi = "hi",
        Mid = "mid",
        Low = "low",
        Path = "path",
        Virt = "virt",
        Enabled = "enabled",
        Disabled = "disabled",
        AutoEnableNew = "auto_enable_new",
        ModelsPart = "modelsPart",
        ModelsDonor = "modelsDonor",
        Patches = "patches",
        Grafts = "grafts",
        Register = "register",
        Parts = "parts",
    }
}

/// What starts a vicerpf mod's streamed files (models, and stock files by name).
pub const STREAM: &str = "stream/";
/// A vicerpf mod's `<new entry>.like`: the name of the stock entry its new entry is made like.
pub const LIKE: &str = ".like";

/// The language a vicerpf mod path's text table is for, and the table's name: `american`, `global`
/// for `data.rpf/data/lang/american_final.rpf/global.json`.
#[must_use]
pub fn text_table(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix(LANG)?;
    let (archive, file) = rest.split_once('/')?;
    let language = archive.strip_suffix(FINAL)?;
    Some((language, file.strip_suffix(JSON)?))
}

names! {
    /// A sound file of a hazey sound pack (`SOUND/`, Hazey Car Loader 2.0 `code/app/sound.ps1`), by
    /// its name without `.wav`: the four RPM loops, the gear shifts, the effects.
    pub HazeyClip {
        Idle = "idle",
        Low = "low",
        Mid = "mid",
        High = "high",
        Dsg1 = "dsg1",
        Dsg2 = "dsg2",
        Down1 = "down1",
        Down2 = "down2",
        Pop1 = "pop1",
        Pop2 = "pop2",
        Pop3 = "pop3",
        Turbo = "turbo",
        Start = "start",
    }
}

names! {
    /// A key of a hazey sound pack's `sound.json` (Hazey Car Loader 2.0 `SOUND.txt`).
    pub HazeySoundKey {
        Schema = "schema",
        Rpm = "rpm",
        Volume = "volume",
        Model = "model",
    }
}
