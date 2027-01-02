//! The add-on as a VISE package (VISE 1.3.0): what the s21 car has, in the forms vise-vfs builds
//! from the player's own game, so the package loads with VISE alone.
//!
//! - the models: `stream/<name><suffix>.zft`, each with a `.like` naming the donor's model, whose
//!   texture list it takes;
//! - the register rows: a `clone` of the donor's (`tables/tables.json`), its catalogue values
//!   `set`, its `vehicleinfostr` (and `handlinginfo`, with a handling row of its own) its own sheets;
//! - those sheets: the donor's served by name (`entries/entries.json`), with a diff naming the car;
//! - the ray-tracing trees: the donor's under the models' keys (`entries/entries.json`);
//! - the car's name on the content list, its rows of the models list, its walk row and its paint
//!   recipes as `vehicles` and `parts` of `tables/tables.json`, through the IR (`ir::vise::tables`);
//! - its own handling values: a `clone` of the donor's handling item with them `set`, or, when a
//!   clone can't set them, the row the caller built (an `S21PSIN1` part).

use std::collections::BTreeMap;

use autoport_ir::hash::name_hash;
use autoport_ir::ir::vise::{self, CloneRow, PackageClone};
use autoport_ir::ir::vise_package::{StockEntry, entries_files};
use autoport_ir::ir::{self, RowSet, TableId, TableRows};
use autoport_ir::names::PartKind;
use autoport_ir::vise::LIKE;
use autoport_read::read::formats::s21 as files;
use autoport_write::write::catalogue::Stock;

use super::car::{
    COMPACT, Change, Game, LOADED, MERGED, PACKS, SHAPE_FOLDER, SHAPE_VIRT, SHAPES, SHEETS,
    VEHICLES, car_tints, car_walk, check_name, class_sheet, diff, find_class, shape, sheet_entry,
    swapped,
};
use super::model::Model;
use super::sheet::Sheet;
use super::words::h64;
use super::{Refused, SUFFIXES};
use autoport_ir::ir::Renaming;
use autoport_write::write::register::{HandlingRow, Identity, Reg};

/// The folder of the package's streamed files.
const STREAM: &str = "stream";
/// The sheets a register clone names as the car's own, and the one only with a handling row.
const INFO: &str = "vehicleinfostr";
const HANDLING: &str = "handlinginfo";
/// The entry types of a sheet and of a ray-tracing tree.
const SHEET_EXT: &str = "zmt";
const TREE_EXT: &str = "zbft";
/// What the package's manifests say of themselves.
const DESCRIPTION: &str = "autoport convert: a new car over a stock donor";

/// The package's files, by their path in it, but its `vise.mod.json`.
#[derive(Debug)]
pub struct Package {
    /// The class the donor was found in.
    pub class: String,
    pub files: BTreeMap<String, Vec<u8>>,
    /// Lines for the log: what vise-vfs's merge does not take.
    pub left: Vec<String>,
}

/// The add-on `car` in `class` (else the donor's, looked up) as a VISE package, with the
/// converted `models` by suffix, the light points to 1/`grain`; its register rows cloned from
/// `stock`, the game's register.
///
/// Its own handling values go in a clone of the donor's handling item when a clone sets them all
/// ([`vise::handling_set`]); else the caller has put them in a handling row of its own
/// (`car.shared`), which goes in as a part.
///
/// # Errors
/// A game file can't be read, the car is no add-on over a donor, it has catalogue records of its
/// own, the donor or the name can't be used, or vise-vfs's clone would not take the car.
pub fn package(
    g: &mut dyn Game,
    car: &ir::Car,
    models: &BTreeMap<String, Model>,
    class: Option<&str>,
    grain: u32,
    stock: &Stock,
) -> Result<Package, Refused> {
    let renaming = add_on(car)?;
    let Renaming { donor, name } = renaming;
    let cloned_handling = if car.handling.fields.is_empty() {
        None
    } else {
        vise::handling_set(&car.handling.fields)
    };
    let own_handling = cloned_handling.is_some()
        || ir::s21::parts(car)
            .parts
            .iter()
            .any(|(k, _)| *k == PartKind::Handling);
    let (class, sheet) = match class {
        Some(c) => (c.to_owned(), class_sheet(g, c)?),
        None => find_class(g, donor)?,
    };
    let mut out = model_files(models, renaming)?;
    let mut entries = sheet_entries(g, renaming, own_handling)?;
    entries.extend(tree_entries(g, renaming, &class)?);
    out.append(&mut entries_files(&entries, DESCRIPTION));
    let rows = shared_rows(g, car, (renaming, own_handling), (&sheet, grain))?;
    let mut t = vise::tables(std::slice::from_ref(&rows), &mut |_| None);
    // the register goes to vise-vfs as the clone, with no fragment
    t.hand_register(None);
    let mut clones = vec![(
        name.to_owned(),
        PackageClone::Register(register_clone(stock, renaming, own_handling, car)?),
    )];
    if let Some(set) = cloned_handling {
        let handling = PackageClone::Handling {
            from: donor.to_owned(),
            to: name.to_owned(),
            set,
        };
        clones.push((name.to_owned(), handling));
    }
    let offered = clones.len();
    if t.carry_clones(clones) < offered {
        return Err(Refused::Package(t.left.join("; ")));
    }
    out.append(&mut t.files);
    Ok(Package {
        class,
        files: out,
        left: t.left,
    })
}

/// The names of `car` as an add-on over a donor, with no catalogue records of its own and a name
/// that can be used.
fn add_on(car: &ir::Car) -> Result<Renaming<'_>, Refused> {
    let ir::Kind::AddOn { donor: Some(donor) } = &car.kind else {
        return Err(Refused::NotAddOn(car.id.to_string()));
    };
    let (donor, name) = (donor.as_str(), car.id.as_str());
    let renaming = Renaming { donor, name };
    if ir::s21::parts(car).register.is_some() {
        return Err(Refused::OwnRecords(name.to_owned()));
    }
    if let Some(why) = check_name(renaming) {
        return Err(Refused::Name(why));
    }
    Ok(renaming)
}

/// The converted `models` by suffix as the car's streamed files, each with a `.like` naming the
/// donor's model.
fn model_files(
    models: &BTreeMap<String, Model>,
    renaming: Renaming<'_>,
) -> Result<BTreeMap<String, Vec<u8>>, Refused> {
    let Renaming { donor, name } = renaming;
    let mut out = BTreeMap::new();
    for s in SUFFIXES {
        let m = models
            .get(s)
            .ok_or_else(|| Refused::NoModel(format!("{donor}{s}")))?;
        let path = format!("{STREAM}/{name}{s}.zft");
        out.insert(
            format!("{path}.{LIKE}"),
            format!("{donor}{s}\n").into_bytes(),
        );
        out.insert(path, m.renamed(renaming, s)?);
    }
    Ok(out)
}

/// The car's own sheets (`vehicleinfostr`, and `handlinginfo` with `own_handling`): the donor's
/// served by name, with a diff naming the car.
fn sheet_entries(
    g: &mut dyn Game,
    renaming: Renaming<'_>,
    own_handling: bool,
) -> Result<Vec<StockEntry>, Refused> {
    let Renaming { donor, name } = renaming;
    let mut entries = Vec::new();
    let sheets: &[&str] = if own_handling {
        &[INFO, HANDLING]
    } else {
        &[INFO]
    };
    for k in sheets {
        let what = format!("{donor}/{k}");
        let from = h64(&what);
        let old = g.get(sheet_entry(from), &what)?;
        let mut now = old.clone();
        if swapped(&mut now, renaming) == 0 {
            return Err(Refused::Unnamed(what));
        }
        let changes = diff(Change {
            old: &old,
            now: &now,
        })?;
        let own = format!("{name}_{k}");
        entries.push(StockEntry {
            key: name_hash(&own),
            name: Some(own),
            ext: SHEET_EXT.to_owned(),
            from,
            file: PACKS.to_owned(),
            archive: SHEETS,
            diff: Some(read_back(files::diff(&changes))?),
        });
    }
    Ok(entries)
}

/// The ray-tracing trees of the car's models: the donor's of `class`, under the models' keys.
fn tree_entries(
    g: &mut dyn Game,
    renaming: Renaming<'_>,
    class: &str,
) -> Result<Vec<StockEntry>, Refused> {
    let Renaming { donor, name } = renaming;
    let mut entries = Vec::new();
    let shapes = h64(&format!("{VEHICLES}{class}{SHAPE_FOLDER}"));
    for (s, virt) in SUFFIXES.iter().zip(SHAPE_VIRT) {
        shape(g, donor, virt, s, shapes)?;
        entries.push(StockEntry {
            key: h64(&format!("{name}{s}")),
            name: None,
            ext: TREE_EXT.to_owned(),
            from: h64(&format!("{donor}{s}")),
            file: SHAPES.to_owned(),
            archive: shapes,
            diff: None,
        });
    }
    Ok(entries)
}

/// The car's rows of the shared tables, with no catalogue or handling values of its own (the
/// register clone sets them): its name on the content list, its rows of the models list (from
/// the class `sheet`, light points to 1/`grain`), its walk row and its paint recipes, under the
/// names the register clone gives the styles.
fn shared_rows(
    g: &mut dyn Game,
    car: &ir::Car,
    names: (Renaming<'_>, bool),
    sheet: (&[u8], u32),
) -> Result<ir::Car, Refused> {
    let (sheet, grain) = sheet;
    let (renaming, own_handling) = names;
    let Renaming { donor, name } = renaming;
    let donor_info = g.get(
        sheet_entry(h64(&format!("{donor}/{}", LOADED[0]))),
        "vehicleinfo",
    )?;
    let merged = g.get(sheet_entry(MERGED), "the game's register of cars")?;
    let handling = if own_handling {
        HandlingRow::Own
    } else {
        HandlingRow::Donor
    };
    let register = Reg::new(merged)?;
    let id = Identity::new(&donor_info, &register, renaming, handling)?;
    let mut rows = car.clone();
    rows.catalogue.fields.clear();
    rows.handling.fields.clear();
    rows.shared.push(TableRows {
        table: TableId::Content,
        rows: RowSet::Names(vec![name.to_owned()]),
    });
    let compact_bytes = class_sheet(g, COMPACT)?;
    let compact = Sheet::new(&compact_bytes)?;
    let piece = Sheet::new(sheet)?.piece(&compact, renaming, grain)?;
    rows.shared
        .push(PartKind::Models.rows(RowSet::PsinAppend(read_back(files::append(&piece))?)));
    if let Some(w) = car_walk(g, renaming)? {
        rows.shared
            .push(PartKind::Walk.rows(RowSet::Walk(read_back(files::walk(&w))?)));
    }
    let tints = car_tints(g, renaming, &id.renamed)?;
    rows.shared
        .push(PartKind::Tints.rows(RowSet::Tints(read_back(files::tints(tints))?)));
    Ok(rows)
}

/// `r`, the reading back of a file the car's rows were written as, refused when it fails.
fn read_back<T>(r: Result<T, files::Error>) -> Result<T, Refused> {
    r.map_err(|e| {
        Refused::Package(format!(
            "a part written for the car does not read back: {e}"
        ))
    })
}

/// The register clone of `car` from the donor in the game's register `stock`, with its own
/// catalogue values, naming its own `handlinginfo` with `own_handling`.
fn register_clone(
    stock: &Stock,
    names: Renaming<'_>,
    own_handling: bool,
    car: &ir::Car,
) -> Result<CloneRow, Refused> {
    let name = names.name.to_owned();
    let mut s = stock.clone();
    s.donors.insert(name.clone(), names.donor.to_owned());
    if own_handling {
        s.handling.insert(name.clone());
    }
    s.sets.insert(name.clone(), car.catalogue.fields.clone());
    let mut cloned = s.clones(&[name]);
    match (cloned.rows.pop(), cloned.kept.pop()) {
        (Some(row), _) => Ok(row),
        (None, Some((n, why))) => Err(Refused::Package(format!(
            "{n}: vise-vfs's register clone does not take it: {why}"
        ))),
        (None, None) => Err(Refused::Package("no register clone".to_owned())),
    }
}
