//! Startup declarations for add-on vehicles in Autoport's VISE package: Vehicle Forge's "layered"
//! transport (FORMATS.md -> "Vehicle Forge").
//!
//! For each complete add-on in the package's `stream/.../addon/` folders, three `STREAMING_FILE`
//! items, `common:/sdk_addons/<stem>{,_hi,_mid}.zft`, are added to the vehicle changeset
//! ([`TARGET`]) through a vise-vfs `.vpatch.json` ([`PATCH`]), and those paths are served with a
//! second link of every file of the set under [`SDK_DIR`] (vise-vfs Layer 1).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::names::XmlPatchKey;
use crate::text::short_list;
use crate::vise::Staged;
use vicerpf_core::hash::joaat;

/// The changeset the patch edits: the virtual path the game opens.
pub const TARGET: &str = "common:/changesets/ccs_core_vehicle_nonrpf.meta";
/// The patch, relative to the package folder (vise-vfs reads `packages/<id>/patches/`).
pub const PATCH: &str = "patches/vehicles.vpatch.json";
/// Where the declared files are served from, relative to the package folder: `common:/sdk_addons/`.
pub const SDK_DIR: &str = "overrides/common/sdk_addons";
/// Element path of the changeset's file list, as vise-vfs's patch engine resolves it.
const FILE_LIST: &str = "CDataFileMgr__ContentChangeSetDef/fileList";
/// vise-vfs's limit of operations in one patch (`xml_patch_engine.hpp`, `kMaxOpsPerPatch`).
const MAX_OPS: usize = 4096;
/// Longest name of a car.
const MAX_NAME: usize = 48;
/// The table every set has and a tuning part has not.
const SET_TABLE: &str = "_vehicleinfostr.zmt";
/// Why a set with a part missing is left out.
const INCOMPLETE: &str = "needs .zft, _hi.zft, _mid.zft and _vehicleinfostr.zmt";

/// The files of each add-on set, by stem and by suffix ([`vehicle_of`]).
type Sets<'a> = BTreeMap<String, BTreeMap<&'static str, Vec<&'a Staged>>>;

/// What the package gets for its add-ons.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Declared {
    /// Add-ons declared, sorted.
    pub vehicles: Vec<String>,
    /// Second links of their files under [`SDK_DIR`].
    pub links: Vec<Staged>,
    /// The patch text for [`PATCH`]; `None` when there is no add-on.
    pub patch: Option<String>,
    /// Add-on files left out, with why.
    pub refused: Vec<String>,
    /// Tuning parts, `<car>_<part>` beside a set of `<car>` with no table of their own (the V Cars
    /// packs' `zentorno_gta5_zent_spoiler_12`): streamed with their car by name, no car to
    /// declare.
    pub parts: Vec<String>,
}

impl Declared {
    /// One line for all [`Self::parts`], when there are any.
    #[must_use]
    pub fn parts_line(&self) -> Option<String> {
        (!self.parts.is_empty()).then(|| {
            format!(
                "tuning parts: {} streamed with their car by name, not cars of their own ({})",
                self.parts.len(),
                short_list(&self.parts)
            )
        })
    }

    /// Keeps only the add-ons in `keep` (those with catalogue rows), rewriting the patch.
    pub fn keep(&mut self, keep: &[String], mod_id: &str) {
        self.vehicles.retain(|v| keep.contains(v));
        self.links.retain(|l| {
            Path::new(&l.rel)
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(vehicle_of)
                .is_some_and(|(stem, _)| keep.iter().any(|k| k == stem))
        });
        self.patch = if self.vehicles.is_empty() {
            None
        } else {
            patch(&self.vehicles, mod_id)
        };
    }
}

/// The 32-bit key of a type 11 table: Jenkins one-at-a-time of its name without `.zmt`.
///
/// Vehicle Forge `research/metadata_control.py` `hash32`, used for its startup list and its own
/// checks (`stock_vfs.py` `stream_keys`).
#[must_use]
pub fn table_key(name: &str) -> u32 {
    joaat(name)
}

/// A vehicle name Autoport declares: `[a-z0-9][a-z0-9_]{1,47}`.
///
/// Vehicle Forge's rule (`stock_vfs.py` `stream_keys`) wants a letter first, but vise-vfs's startup manifest takes a
/// digit there (`stream_hook.hpp`, `parse_startup_resource_manifest`), and s21 cars such as
/// `205evo2` are named so.
#[doc(hidden)]
#[must_use]
pub fn valid_name(stem: &str) -> bool {
    let b = stem.as_bytes();
    (2..=MAX_NAME).contains(&b.len())
        && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

/// The data files a new car's record names by the hash of their path; a car copy
/// (`carcopy.rs`) stages them as `<car>_<file>.zmt`.
pub const CAR_FILES: [&str; 6] = [
    "vehicleinfo",
    "vehicleclass",
    "vehicleinfostr",
    "hullinfo",
    "handlinginfo",
    "lights",
];

/// Bytes of a name hash as a resource stores it, at a 4-byte boundary.
const HASH_LEN: usize = size_of::<u32>();

/// A new car's data file: the car, and the file (`vehicleinfo`, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarFile<'a> {
    pub car: &'a str,
    pub file: &'a str,
}

impl CarFile<'_> {
    /// Its name as a loose file: `<car>_<file>`.
    ///
    /// vicerpf names it `<car>/<file>` inside the rebuilt archive; a loose file can't have that
    /// name, and vise-vfs registers an `addon/0x<key>` file only for a type looked up by 64-bit
    /// key, which a data file (`.zmt`, 32-bit keys) is not.
    #[must_use]
    pub fn loose_name(self) -> String {
        format!("{}_{}", self.car, self.file)
    }
}

/// Puts `car`'s data files under their loose names: in `bytes` (one of its files), the hashes of
/// `<car>/<file>` become those of `<car>_<file>`.
#[doc(hidden)]
pub fn rename_paths(bytes: &mut [u8], car: &str) {
    for f in CAR_FILES {
        let (old, new) = (
            joaat(&format!("{car}/{f}")),
            joaat(&CarFile { car, file: f }.loose_name()),
        );
        for at in (0..bytes.len().saturating_sub(HASH_LEN - 1)).step_by(HASH_LEN) {
            if bytes[at..at + HASH_LEN] == old.to_le_bytes() {
                bytes[at..at + HASH_LEN].copy_from_slice(&new.to_le_bytes());
            }
        }
    }
}

/// The car of a car copy's data file `name` (lower case): `<car>_<file>.zmt`, `<file>` one of
/// [`CAR_FILES`].
fn car_file_car(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".zmt")?;
    CAR_FILES.iter().find_map(|f| {
        stem.strip_suffix(f)
            .and_then(|car| car.strip_suffix('_'))
            .filter(|car| !car.is_empty())
    })
}

/// Whether `rel` is in a folder named `addon` (any case).
fn in_addon(rel: &Path) -> bool {
    rel.parent()
        .and_then(Path::file_name)
        .is_some_and(|n| n.eq_ignore_ascii_case("addon"))
}

/// The vehicle a package file `rel` is part of, when it is an add-on's: a model or table of its
/// set (`vehicle_of`) or a car copy's data file, lower case.
#[must_use]
pub fn addon_vehicle(rel: &str) -> Option<String> {
    let rel = Path::new(rel);
    let name = rel
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|_| in_addon(rel))?
        .to_ascii_lowercase();
    vehicle_of(&name)
        .map(|(stem, _)| stem)
        .or_else(|| car_file_car(&name))
        .map(str::to_owned)
}

/// The vehicle a file name belongs to and whether it is a model (`.zft`) or a table (`.zmt`).
#[doc(hidden)]
#[must_use]
pub fn vehicle_of(name: &str) -> Option<(&str, &'static str)> {
    for suffix in [
        "_vehicleinfostr.zmt",
        "_handlinginfo.zmt",
        "_hi.zft",
        "_mid.zft",
        ".zft",
    ] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return Some((stem, suffix));
        }
    }
    None
}

/// The declarations for the add-on files among `files` (those in a folder named `addon`, any case).
///
/// An add-on is the closed set VISE's startup probe also requires (`stream_hook.hpp`,
/// `parse_startup_resource_manifest`): `<stem>.zft`, `_hi.zft`, `_mid.zft`,
/// `_vehicleinfostr.zmt`, and `_handlinginfo.zmt` when present. A set with a part missing, a file
/// twice, an invalid or stock name is refused whole; other add-ons still go in.
#[must_use]
pub fn declare(files: &[Staged], mod_id: &str) -> Declared {
    let mut out = Declared::default();
    let (sets, loose) = sets(files);
    if !loose.is_empty() {
        out.refused.push(format!(
            "{}: not part of an add-on vehicle set",
            short_list(&loose)
        ));
    }
    for (stem, parts) in &sets {
        match why_left_out(stem, parts) {
            Some(INCOMPLETE) if is_part(stem, parts, &sets) => out.parts.push(stem.clone()),
            Some(why) => out.refused.push(format!("{stem}: {why}")),
            None => {
                for (suffix, f) in parts {
                    out.links.push(Staged {
                        src: f[0].src.clone(),
                        rel: format!("{SDK_DIR}/{stem}{suffix}"),
                        pack: f[0].pack.clone(),
                    });
                }
                out.vehicles.push(stem.clone());
            }
        }
    }
    if !out.vehicles.is_empty() {
        out.patch = patch(&out.vehicles, mod_id);
        if out.patch.is_none() {
            out.refused.push(format!(
                "{} add-ons: more declarations than one vise-vfs patch takes",
                out.vehicles.len()
            ));
            out.vehicles.clear();
            out.links.clear();
        }
    }
    out
}

/// An archetype file's extension: it makes models of its own.
#[doc(hidden)]
pub const ARCHETYPES: &str = "ztyp";
/// A prop's files: an archetype file, and the drawables its models are (`.zdr`), as VISE's
/// custom props ship them.
const PROP_KINDS: [&str; 2] = [ARCHETYPES, "zdr"];

/// The `addon` folders among `files` that hold an archetype file: their `.ztyp` and `.zdr` files
/// are props (models of their own, such as the dashboard parts a pack's script places), no
/// vehicle's.
fn prop_dirs(files: &[Staged]) -> BTreeSet<&Path> {
    files
        .iter()
        .map(|f| Path::new(&f.rel))
        .filter(|rel| in_addon(rel) && prop_kind(rel) == Some(ARCHETYPES))
        .filter_map(Path::parent)
        .collect()
}

/// `rel`'s extension when it is one of a prop's files (`PROP_KINDS`), lowercase.
#[doc(hidden)]
#[must_use]
pub fn prop_kind(rel: &Path) -> Option<&'static str> {
    let e = rel.extension()?;
    PROP_KINDS.into_iter().find(|k| e.eq_ignore_ascii_case(k))
}

/// The add-on sets among `files` (those in a folder named `addon`), and the names of the files
/// there that belong to none (props beside them aside, [`prop_dirs`]).
fn sets(files: &[Staged]) -> (Sets<'_>, Vec<String>) {
    let mut sets = Sets::new();
    let mut loose = Vec::new();
    let props = prop_dirs(files);
    let startup = startup_dirs(files);
    for f in files {
        let rel = Path::new(&f.rel);
        if !in_addon(rel) || rel.parent().is_some_and(|d| startup.contains(d)) {
            continue;
        }
        let Some(name) = rel.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        // a model's texture list (`package::needs`) or donor (`.like`), beside it
        if rel
            .extension()
            .is_some_and(|e| e == crate::vise::NEEDS || e == crate::vise::LIKE)
        {
            continue;
        }
        // a prop beside its archetype file
        if prop_kind(rel).is_some() && rel.parent().is_some_and(|d| props.contains(d)) {
            continue;
        }
        match vehicle_of(&lower) {
            Some((stem, suffix)) => sets
                .entry(stem.to_owned())
                .or_default()
                .entry(suffix)
                .or_default()
                .push(f),
            // a car copy's other data files, which its content list names (`carcopy.rs`)
            None if car_file_car(&lower).is_some() => {}
            None => loose.push(name.to_owned()),
        }
    }
    (sets, loose)
}

/// A new car's own `vehicleinfo` record as PROJECT OASIS's independent install names it: `vm` and
/// the 32-bit name of the car `stem`.
#[must_use]
pub fn startup_record(stem: &str) -> String {
    format!("vm{:08x}.zmt", joaat(stem))
}

/// The `addon` folders among `files` with a new car whose own record ([`startup_record`]) is
/// beside its model: PROJECT OASIS's independent cars, which the game's content list loads by
/// their startup records, so they need no declaration.
fn startup_dirs(files: &[Staged]) -> BTreeSet<&Path> {
    let rels: BTreeSet<String> = files.iter().map(|f| f.rel.to_ascii_lowercase()).collect();
    let mut out = BTreeSet::new();
    for f in files {
        let rel = Path::new(&f.rel);
        let Some(dir) = rel.parent() else {
            continue;
        };
        let lower = f
            .rel
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some((stem, ".zft")) = vehicle_of(&lower) else {
            continue;
        };
        let record = format!("{}/{}", dir.to_string_lossy(), startup_record(stem));
        if in_addon(rel) && rels.contains(&record.to_ascii_lowercase()) {
            out.insert(dir);
        }
    }
    out
}

/// Why the set `stem` of `parts` is left out, when it is.
fn why_left_out(stem: &str, parts: &BTreeMap<&'static str, Vec<&Staged>>) -> Option<&'static str> {
    if !valid_name(stem) {
        Some("not a valid vehicle name ([a-z0-9][a-z0-9_]{1,47})")
    } else if crate::game::stock::is_stock(stem) {
        Some("a stock vehicle's name")
    } else if parts.values().any(|v| v.len() > 1) {
        Some("a file is there twice")
    } else if ["", "_hi", "_mid"]
        .iter()
        .any(|s| !parts.contains_key(format!("{s}.zft").as_str()))
        || !parts.contains_key(SET_TABLE)
    {
        Some(INCOMPLETE)
    } else {
        None
    }
}

/// Whether the set `stem` of `parts` is a tuning part of another set's car: no table of its own,
/// and named `<car>_...` after a set with one. Looked up by each `<car>` the name can start with.
fn is_part(stem: &str, parts: &BTreeMap<&'static str, Vec<&Staged>>, sets: &Sets<'_>) -> bool {
    !parts.contains_key(SET_TABLE)
        && stem.match_indices('_').any(|(at, _)| {
            sets.get(&stem[..at])
                .is_some_and(|p| p.contains_key(SET_TABLE))
        })
}

/// The `vise.xml_patch.v1` document declaring each vehicle's three models; `None` past vise-vfs's
/// operation limit.
///
/// One `STREAMING_FILE` item per model, skipped when an item with that file name is already there
/// (`dedupe_child`). Field names are those the patch engine parses
/// (`xml_patch_engine.hpp` `fill_op`, `parse_patch_document`: `mod`, `path`), not its guide's.
#[must_use]
pub fn patch(vehicles: &[String], mod_id: &str) -> Option<String> {
    let ops: Vec<serde_json::Value> = vehicles
        .iter()
        .flat_map(|v| ["", "_hi", "_mid"].map(|s| format!("common:/sdk_addons/{v}{s}.zft")))
        .map(|file| {
            serde_json::json!({
                (XmlPatchKey::Op.as_str()): "append_child",
                (XmlPatchKey::Path.as_str()): FILE_LIST,
                (XmlPatchKey::DedupeChild.as_str()): "filename",
                (XmlPatchKey::DedupeValue.as_str()): file,
                (XmlPatchKey::Xml.as_str()): format!(
                    "<Item><filename>{file}</filename><fileType>STREAMING_FILE</fileType></Item>"
                ),
            })
        })
        .collect();
    (ops.len() <= MAX_OPS).then(|| {
        serde_json::json!({
            (XmlPatchKey::Schema.as_str()): "vise.xml_patch.v1",
            (XmlPatchKey::Mod.as_str()): mod_id,
            (XmlPatchKey::Target.as_str()): TARGET,
            (XmlPatchKey::Ops.as_str()): ops,
        })
        .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn staged(rel: &str) -> Staged {
        Staged {
            src: PathBuf::from("/src").join(rel),
            rel: rel.into(),
            pack: None,
        }
    }

    fn set(dir: &str, stem: &str, handling: bool) -> Vec<Staged> {
        let mut names = vec![
            format!("{stem}.zft"),
            format!("{stem}_hi.zft"),
            format!("{stem}_mid.zft"),
            format!("{stem}_vehicleinfostr.zmt"),
        ];
        if handling {
            names.push(format!("{stem}_handlinginfo.zmt"));
        }
        names
            .iter()
            .map(|n| staged(&format!("{dir}/addon/{n}")))
            .collect()
    }

    /// An OASIS independent car (its models and its own record `vm<name>.zmt` beside them, with
    /// other startup records) needs no declaration and is no refused set; a set beside it still is.
    #[test]
    fn an_independent_car_is_neither_declared_nor_refused() {
        let dir = "stream/w_1/addon";
        let mut files: Vec<Staged> = ["vi_x.zft", "vi_x_hi.zft", "vi_x_mid.zft", "vsfswk0n1.zmt"]
            .iter()
            .map(|n| staged(&format!("{dir}/{n}")))
            .collect();
        files.push(staged(&format!("{dir}/{}", startup_record("vi_x"))));
        assert_eq!(startup_record("vi_subaru_wrx_sti_custom"), "vm62600516.zmt");
        let d = declare(&files, "autoport");
        assert!(d.vehicles.is_empty() && d.refused.is_empty(), "{d:?}");
        files.extend(set("stream/b_2", "mycar", false));
        files.push(staged("stream/b_2/addon/lone.zmt"));
        let d = declare(&files, "autoport");
        assert_eq!(d.vehicles, ["mycar"]);
        assert_eq!(d.refused.len(), 1, "{d:?}");
    }

    #[test]
    fn complete_sets_are_declared() {
        let mut files = set("stream/a_1/vehicles/crf26g", "crf26g", true);
        files.extend(set("stream/b_2", "mycar", false));
        files.push(staged("stream/b_2/akane_hi.zft"));
        let d = declare(&files, "autoport");
        assert_eq!(d.vehicles, ["crf26g", "mycar"]);
        assert_eq!(d.refused, Vec::<String>::new());
        assert_eq!(d.links.len(), 9);
        assert!(d.links.iter().any(|l| {
            l.rel == "overrides/common/sdk_addons/crf26g_handlinginfo.zmt"
                && l.src
                    == Path::new("/src")
                        .join("stream")
                        .join("a_1")
                        .join("vehicles")
                        .join("crf26g")
                        .join("addon")
                        .join("crf26g_handlinginfo.zmt")
        }));
        let json: serde_json::Value = serde_json::from_str(&d.patch.unwrap()).unwrap();
        assert_eq!(json["schema"], "vise.xml_patch.v1");
        assert_eq!(json["mod"], "autoport");
        assert_eq!(json["target"], TARGET);
        let ops = json["ops"].as_array().unwrap();
        assert_eq!(ops.len(), 6);
        assert_eq!(ops[1]["path"], FILE_LIST);
        assert_eq!(ops[1]["dedupe_value"], "common:/sdk_addons/crf26g_hi.zft");
        assert_eq!(
            ops[1]["xml"],
            "<Item><filename>common:/sdk_addons/crf26g_hi.zft</filename><fileType>STREAMING_FILE</fileType></Item>"
        );
    }

    #[test]
    fn incomplete_or_bad_sets_are_refused_whole() {
        let mut files = set("stream/a", "nometa", false);
        files.retain(|f| !f.rel.ends_with("_vehicleinfostr.zmt"));
        files.extend(set("stream/b", "vitello", false));
        files.extend(set("stream/c", "Bad-Name", false));
        files.extend(set("stream/d", "twice", false));
        files.extend(set("stream/e", "twice", false));
        files.push(staged("stream/f/addon/readme.txt"));
        let d = declare(&files, "autoport");
        assert_eq!(d.vehicles, Vec::<String>::new());
        assert_eq!(d.links, []);
        assert_eq!(d.patch, None);
        assert_eq!(d.refused.len(), 5, "{:?}", d.refused);
    }

    #[test]
    fn tuning_parts_and_loose_files_are_one_line_each() {
        let mut files = set("stream/v", "zentorno_gta5", false);
        for n in 0..8 {
            files.push(staged(&format!(
                "stream/v/addon/zentorno_gta5_spoiler_{n}.zft"
            )));
            files.push(staged(&format!("stream/v/addon/0x{n}.zdr")));
        }
        // a table of its own: a car with a part missing, not a part
        let mut broken = set("stream/w", "zentorno_gta5_broken", false);
        broken.retain(|f| !f.rel.ends_with("_hi.zft"));
        files.extend(broken);
        // no `<car>_` before it: a car with a part missing
        files.push(staged("stream/x/addon/zentorno_gta5x.zft"));
        let d = declare(&files, "autoport");
        assert_eq!(d.vehicles, ["zentorno_gta5"]);
        assert_eq!(d.parts.len(), 8, "{:?}", d.parts);
        assert_eq!(
            d.parts_line().unwrap(),
            "tuning parts: 8 streamed with their car by name, not cars of their own \
             (zentorno_gta5_spoiler_0, zentorno_gta5_spoiler_1, zentorno_gta5_spoiler_2, \
             zentorno_gta5_spoiler_3, zentorno_gta5_spoiler_4, zentorno_gta5_spoiler_5 and 2 more)"
        );
        assert_eq!(
            d.refused,
            [
                "0x0.zdr, 0x1.zdr, 0x2.zdr, 0x3.zdr, 0x4.zdr, 0x5.zdr and 2 more: not part of an add-on vehicle set",
                "zentorno_gta5_broken: needs .zft, _hi.zft, _mid.zft and _vehicleinfostr.zmt",
                "zentorno_gta5x: needs .zft, _hi.zft, _mid.zft and _vehicleinfostr.zmt",
            ]
        );
        assert_eq!(declare(&files[..4], "autoport").parts_line(), None);
    }

    /// A `.ztyp` and the `.zdr`s beside it are props: no vehicle, and nothing left out.
    #[test]
    fn props_beside_a_set_are_no_vehicle() {
        let mut files = set("stream/k", "kcar", false);
        files.push(staged("stream/k/addon/dash.ztyp"));
        files.push(staged("stream/k/addon/dash_needle.zdr"));
        let d = declare(&files, "autoport");
        assert_eq!(d.vehicles, ["kcar"]);
        assert!(d.refused.is_empty(), "{:?}", d.refused);
        files.retain(|f| prop_kind(Path::new(&f.rel)) != Some(ARCHETYPES));
        assert_eq!(
            declare(&files, "autoport").refused,
            ["dash_needle.zdr: not part of an add-on vehicle set"]
        );
    }

    #[test]
    fn a_name_may_start_with_a_digit() {
        let d = declare(&set("stream/a", "205evo2", false), "autoport");
        assert_eq!(d.vehicles, ["205evo2"]);
        assert!(valid_name("205evo2") && !valid_name("_x") && !valid_name("Bad-Name"));
    }

    #[test]
    fn nothing_outside_addon_folders() {
        assert_eq!(
            declare(&set("stream/a", "x1", false)[..0], "autoport"),
            Declared::default()
        );
        let files: Vec<_> = set("stream/a", "carx", false)
            .into_iter()
            .map(|mut f| {
                f.rel = f.rel.replace("/addon/", "/");
                f
            })
            .collect();
        assert_eq!(declare(&files, "autoport"), Declared::default());
    }

    #[test]
    fn op_limit() {
        let many: Vec<String> = (0..1365).map(|i| format!("car{i}")).collect();
        assert!(patch(&many, "autoport").is_some());
        let more: Vec<String> = (0..1366).map(|i| format!("car{i}")).collect();
        assert_eq!(patch(&more, "autoport"), None);
    }

    #[test]
    fn table_key_is_joaat() {
        // Jenkins one-at-a-time test vector.
        assert_eq!(table_key("a"), 0xCA2E_9442);
    }
}
