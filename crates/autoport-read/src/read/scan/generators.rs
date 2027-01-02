//! Layouts written by car generators that are not loaders of their own: Vehicle Forge's projects
//! (`.vehicle`, `.vadd`) and installed add-ons (`package.json`), PROJECT OASIS's `.viCAR` and `.oasis`,
//! VI-VehicleMods' `.vmpatch` and `CarsVIMod`'s showroom cars (`index.json`).

use std::io::Read;
use std::path::Path;

use sha2::Digest as _;

use super::names::lower_name;
use crate::model::{CarCopy, Component, CopySource, ForgeFault, Pack, Refusal, Support};
use crate::read::forge::Manifest;
use crate::read::forge::json::field;
use autoport_ir::files::Files;
use autoport_ir::ir::Format;
use autoport_ir::names::{ForgeKey, ProjectKey, ShowroomKey};
use autoport_ir::text;
use autoport_ir::vise;

/// The project inside a `.vadd`.
pub(super) const FORGE_PROJECT: &str = "vehicle.json";
/// Largest Vehicle Forge project read.
const MAX_PROJECT: u64 = 1 << 20;
/// The only project schema Vehicle Forge reads (`studio/project.py`, `validate`).
const PROJECT_SCHEMA: u64 = 1;

/// A Vehicle Forge project: `*.vehicle`, or the `vehicle.json` of a `.vadd`, Vehicle Forge's share
/// file (`studio/project.py`, `export`: the project and its GLB or glTF under `assets/`; Astra XO
/// Modkit writes the same), unpacked or still zipped. A 3D source, not game files: it needs Vehicle
/// Forge's compiler. A `vehicle.json` or `.vadd` that is not such a project is left alone.
pub(super) fn read_forge_project(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let name = lower_name(f);
    let vadd = f
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("vadd"));
    let project = json_of(fs, f, vadd.then_some(FORGE_PROJECT)).filter(|p| {
        field(p, ProjectKey::Schema).as_u64() == Some(PROJECT_SCHEMA)
            && field(p, ProjectKey::Model).is_string()
    });
    let model = project
        .as_ref()
        .and_then(|p| field(p, ProjectKey::Model).as_str())
        .map(str::to_ascii_lowercase);
    if model.is_none()
        && !f
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("vehicle"))
    {
        return;
    }
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(s, _)| s)
        .to_owned();
    let mut c = Component::new(
        Format::VehicleForge,
        f.to_path_buf(),
        model.clone().unwrap_or(stem),
    );
    c.adds.extend(model);
    if let Some(template) = project
        .as_ref()
        .and_then(|p| field(p, ProjectKey::Template).as_str())
    {
        c.notes.push(format!(
            "Vehicle Forge project over the template {template}"
        ));
    }
    c.support = Support::Planned("needs Vehicle Forge's compiler");
    pack.components.push(c);
}

/// The JSON of `f`, or of its zip entry `entry` (at most [`MAX_PROJECT`] bytes). `None` when it
/// does not read: a zip that does not open is no project either.
pub(super) fn json_of(fs: &dyn Files, f: &Path, entry: Option<&str>) -> Option<serde_json::Value> {
    let text = if let Some(want) = entry {
        let mut text = None;
        let _unreadable = crate::read::unpack::zip_entries(fs, f, |name, is_dir, r| {
            if is_dir || name != want {
                return Ok(true);
            }
            let mut t = String::new();
            r.take(MAX_PROJECT)
                .read_to_string(&mut t)
                .map_err(crate::read::unpack::Error::Io)?;
            text = Some(t);
            Ok::<_, crate::read::unpack::Error>(false)
        });
        text
    } else {
        fs.open(f).ok().and_then(|h| {
            let mut t = String::new();
            h.take(MAX_PROJECT).read_to_string(&mut t).ok().map(|_| t)
        })
    };
    text.and_then(|t| serde_json::from_str(&t).ok())
}

/// The project inside an `.oasis`.
pub(super) const OASIS_PROJECT: &str = "project.json";
/// The only `.oasis` project version OASIS writes (`src/ui/11-oasis-home.js`).
const OASIS_VERSION: u64 = 1;
/// The `module` of a car's project.
const OASIS_MODULE: &str = "vehicles";

/// A PROJECT OASIS project, `.oasis`: a stored zip of `project.json` (`"version": 1`, `"module":
/// "vehicles"`, the car's id at `settings.values.id`) and `source.glb`, unpacked or still zipped. A 3D
/// source, not game files: OASIS has to build it. A `project.json` of anything else is left alone.
pub(super) fn read_oasis_project(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let zipped = f
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("oasis"));
    let Some(project) = json_of(fs, f, zipped.then_some(OASIS_PROJECT)).filter(|p| {
        field(p, ProjectKey::Version).as_u64() == Some(OASIS_VERSION)
            && field(p, ProjectKey::Module) == OASIS_MODULE
    }) else {
        return;
    };
    let values = field(field(&project, ProjectKey::Settings), ProjectKey::Values);
    let id = field(values, ProjectKey::Id)
        .as_str()
        .filter(|id| vise::valid(id))
        .map(str::to_owned);
    let mut c = Component::new(
        Format::OasisProject,
        f.to_path_buf(),
        id.clone().unwrap_or_else(|| lower_name(f)),
    );
    c.adds.extend(id);
    c.support = Support::Planned("a 3D source: PROJECT OASIS has to build it");
    pack.components.push(c);
}

/// `CarsVIMod`'s showroom list (`Lqpv/CarsVIMod-Showroom`).
pub(super) const SHOWROOM: &str = "index.json";
/// The only showroom list version.
const SHOWROOM_VERSION: u64 = 1;
/// The extension of a showroom car's model.
const GLB: &str = "glb";

/// `CarsVIMod`'s showroom list, `index.json` (`"version": 1`, `cars`): each car a 3D source, a `.glb`
/// (`file`), and the settings `CarsVIMod`'s workshop builds it with on the player's game (`made`: the
/// stock car it is built on, its size, its name). Not game files: each car is refused. An
/// `index.json` of anything else is left alone.
pub(super) fn read_showroom(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(doc) = json_of(fs, f, None)
        .filter(|d| field(d, ShowroomKey::Version).as_u64() == Some(SHOWROOM_VERSION))
    else {
        return;
    };
    for car in field(&doc, ShowroomKey::Cars)
        .as_array()
        .into_iter()
        .flatten()
    {
        let text = |k: ShowroomKey| field(car, k).as_str().filter(|s| !s.is_empty());
        let made = field(car, ShowroomKey::Made);
        let (Some(model), true) = (
            text(ShowroomKey::File).filter(|m| {
                Path::new(m)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(GLB))
            }),
            made.is_object(),
        ) else {
            continue;
        };
        let id = text(ShowroomKey::Id).map(str::to_ascii_lowercase);
        let label = text(ShowroomKey::Title).or(id.as_deref()).unwrap_or(model);
        let mut c = Component::new(Format::Showroom, f.to_path_buf(), label);
        c.adds.extend(id);
        let on = field(made, ShowroomKey::Car)
            .as_str()
            .unwrap_or("a stock car");
        c.notes
            .push(format!("{model}, built on {on} by CarsVIMod's workshop"));
        c.support = Support::Refused(Refusal::Showroom);
        pack.components.push(c);
    }
}

/// Largest `workshop.json` read (OASIS refuses one over 64 KiB).
const MAX_WORKSHOP: u64 = 64 * 1024;
/// The only `workshop.json` version OASIS reads.
const WORKSHOP_VERSION: u64 = 1;
/// The `route` of an add-on.
const WORKSHOP_ADDON: &str = "addon";

/// A PROJECT OASIS `.viCAR`'s `workshop.json` (`desktop/GaragePackage.cs`, `Validate`). `route`
/// `replace`: the models are in `mods/stream/<id>/`, read as a VISE package (`stream/`). `addon`: the car `<id>`
/// as Vehicle Forge's add-on set in `resources/`, with no template named (OASIS finds the donor from
/// the `_vehicleinfostr.zmt`). The whole package is the component, so its badges stay with it.
pub(super) fn read_oasis(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(doc) = fs.open(f).ok().and_then(|h| {
        let mut t = String::new();
        h.take(MAX_WORKSHOP).read_to_string(&mut t).ok()?;
        serde_json::from_str::<serde_json::Value>(&t).ok()
    }) else {
        return;
    };
    let id = field(&doc, ProjectKey::Id)
        .as_str()
        .filter(|id| vise::valid(id));
    let (Some(id), Some(dir)) = (id, f.parent()) else {
        return;
    };
    if field(&doc, ProjectKey::Version).as_u64() != Some(WORKSHOP_VERSION)
        || field(&doc, ProjectKey::Route) != WORKSHOP_ADDON
    {
        return;
    }
    // its own models over `car copy` of the donor, found at build (`write/oasis.rs`)
    let mut c = Component::new(Format::OasisAddon, dir.to_path_buf(), id);
    c.adds.push(id.to_owned());
    c.notes.push(
        "PROJECT OASIS add-on: its models over a car copy of the stock car its _vehicleinfostr.zmt was made from; its data files are left out".into(),
    );
    c.copy = Some(CarCopy {
        name: id.to_owned(),
        shown: id.to_owned(),
        donor: None,
        source: CopySource::Models,
    });
    c.support = Support::Planned(super::COPY);
    pack.components.push(c);
}

/// The manifest of an add-on Vehicle Forge installed (`research/startup_package.py`, `build`).
pub(super) const FORGE_INSTALLED: &str = "package.json";
/// The only installed-package version Vehicle Forge writes.
const FORGE_INSTALLED_VERSION: u64 = 1;
/// Its fields Autoport uses (`handlingOverrides`, `vehicleClass`, `modelYear`, `occupantLayout`,
/// `paintRGB`, `materials`, the names, the own body's `omitVisuals` and wheels: `write/forge.rs`,
/// `write/catalogue/body.rs`); any other is left out (named in the notes).
const FORGE_USED: [ForgeKey; 19] = [
    ForgeKey::Version,
    ForgeKey::Build,
    ForgeKey::ModelId,
    ForgeKey::ModelHash,
    ForgeKey::Donor,
    ForgeKey::InfoKey,
    ForgeKey::Files,
    ForgeKey::HandlingOverrides,
    ForgeKey::VehicleClass,
    ForgeKey::ModelYear,
    ForgeKey::OccupantLayout,
    ForgeKey::PaintRgb,
    ForgeKey::Materials,
    ForgeKey::LabelVersion,
    ForgeKey::Identity,
    ForgeKey::Localization,
    ForgeKey::OmitVisuals,
    ForgeKey::ImportedWheelAssembly,
    ForgeKey::DonorWheelCatalog,
];
/// Set by Vehicle Forge alongside its own handling clone, which is used.
const FORGE_HANDLING: [ForgeKey; 2] = [ForgeKey::PrivateHandlingInfo, ForgeKey::HandlingRevision];
/// What Vehicle Forge keeps for its own checks (`read/forge/checks.rs`), or a record of what it
/// compiled into the models: no catalogue edit. `componentCatalog` names the donor's component
/// catalogue bound at start, which the car copy's class file is (its body and wheel header under
/// the car's name).
const FORGE_OWN: [ForgeKey; 4] = [
    ForgeKey::ComponentCatalog,
    ForgeKey::StartupBody,
    ForgeKey::RetainDonorWindows,
    ForgeKey::PanelSections,
];

/// An add-on as Vehicle Forge installs it (FORMATS.md -> "Vehicle Forge"): its files checked
/// against `package.json`, then built over a car copy of its donor. A `package.json` of anything
/// else is left alone.
pub(super) fn read_forge_installed(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(doc) = json_of(fs, f, None).map(Manifest::from).filter(|d| {
        d.get(ForgeKey::Version).as_u64() == Some(FORGE_INSTALLED_VERSION)
            && d.get(ForgeKey::ModelId).is_string()
            && d.get(ForgeKey::Files).is_object()
    }) else {
        return;
    };
    let (Some(dir), Some(name)) = (f.parent(), doc.get(ForgeKey::ModelId).as_str()) else {
        return;
    };
    let mut c = Component::new(Format::ViseStream, dir.to_path_buf(), name);
    c.adds.push(name.to_owned());
    let donor = doc
        .get(ForgeKey::Donor)
        .as_str()
        .map(str::to_ascii_lowercase);
    let mut why = Vec::new();
    if !vise::valid(name) {
        why.push(ForgeFault::NotModelId(name.to_owned()));
    }
    if let Err(e) = crate::read::forge::catalogue(&doc) {
        why.push(ForgeFault::Catalogue(e.into()));
    }
    match crate::read::forge::edits(&doc) {
        Ok(edits) => c.forge = Some(edits),
        Err(e) => why.push(ForgeFault::Edits(e.into())),
    }
    why.extend(
        crate::read::forge::checks::package(&doc)
            .into_iter()
            .map(ForgeFault::Check),
    );
    for (file, sum) in doc.get(ForgeKey::Files).as_object().into_iter().flatten() {
        let bytes = Path::new(file)
            .file_name()
            .filter(|n| n.to_string_lossy() == *file)
            .and_then(|_| fs.read(&dir.join(file)).ok());
        let want = sum.as_str().and_then(text::hex32);
        let same = bytes.is_some_and(|b| want == Some(sha2::Sha256::digest(b).into()));
        if !same {
            why.push(ForgeFault::NotListed(file.clone()));
        }
    }
    let mut left: Vec<&str> = doc
        .keys()
        .filter(|k| {
            !FORGE_USED.contains(k) && !FORGE_HANDLING.contains(k) && !FORGE_OWN.contains(k)
        })
        .map(ForgeKey::as_str)
        .collect();
    left.extend(doc.other().iter().map(String::as_str));
    left.sort_unstable();
    c.notes.push(format!(
        "Vehicle Forge installed add-on over a car copy of {}: its models and data files over the copy, on its own body",
        donor.as_deref().unwrap_or("no donor")
    ));
    if !left.is_empty() {
        c.notes.push(format!(
            "Vehicle Forge's own edits left out: {}",
            left.join(", ")
        ));
    }
    c.support = match (donor, why.is_empty()) {
        (Some(donor), true) => {
            c.copy = Some(CarCopy {
                name: name.to_owned(),
                // its own name when it has one
                shown: crate::read::forge::labels::names(&doc)
                    .ok()
                    .flatten()
                    .map_or_else(|| name.to_owned(), |n| n.name.1),
                donor: Some(donor),
                source: CopySource::Models,
            });
            Support::Planned(super::COPY)
        }
        (None, _) => Support::Refused(Refusal::NoForgeDonor),
        (_, false) => Support::Refused(Refusal::Forge(why)),
    };
    pack.components.push(c);
}

const VMPATCH_MAGIC: &[u8] = b"VIMODPT1";
/// Where the six string lengths (`u16` each) start in the header.
const VMPATCH_LENGTHS: usize = 108;
/// Header size: the strings follow it.
const VMPATCH_HEAD: usize = 120;
const VMPATCH_STRINGS: usize = 6;
/// The strings' indexes: car, donor, game id, game version.
const VM_CAR: usize = 2;
const VM_DONOR: usize = 3;
const VM_ID: usize = 4;
const VM_VERSION: usize = 5;

/// VI-VehicleMods' car patch (`tools/import/make_patch.py`): `VIMODPT1`, then byte ranges of an archive
/// of the PS5 game (`levels_concat.rpf`). Its strings after the header: app path, container, car,
/// donor, game id, game version.
pub(super) fn read_vmpatch(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let most = VMPATCH_HEAD + VMPATCH_STRINGS * usize::from(u16::MAX);
    let mut head = Vec::new();
    if fs
        .open(f)
        .and_then(|h| h.take(most as u64).read_to_end(&mut head))
        .is_err()
        || head.len() < VMPATCH_HEAD
        || !head.starts_with(VMPATCH_MAGIC)
    {
        return;
    }
    let mut at = VMPATCH_HEAD;
    let strings: Vec<String> = head[VMPATCH_LENGTHS..VMPATCH_HEAD]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|n| {
            let n = usize::from(u16::from_le_bytes(*n));
            let s = head.get(at..at + n).map_or_else(String::new, |b| {
                String::from_utf8_lossy(b).to_ascii_lowercase()
            });
            at += n;
            s
        })
        .collect();
    let label = Some(strings[VM_CAR].clone())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| lower_name(f));
    let mut c = Component::new(Format::VmPatch, f.to_path_buf(), label);
    c.replaces
        .extend(Some(strings[VM_DONOR].clone()).filter(|s| !s.is_empty()));
    c.support = Support::Refused(Refusal::Ps5 {
        id: strings[VM_ID].clone(),
        version: strings[VM_VERSION].clone(),
    });
    pack.components.push(c);
}
