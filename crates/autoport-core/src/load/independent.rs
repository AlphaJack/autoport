//! PROJECT OASIS's independent cars (`read/scan/independent.rs`) as the car IR: new cars with no
//! donor, their rows of the game's tables the pack ships whole read as row changes of the game's
//! own, and the layout a plugin of the pack gives them at runtime set in their own record.
//! FORMATS.md -> "OASIS independent install".

use std::fmt;
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;

use crate::error::{self, FileError};
use crate::files::{Files, files_under};
use crate::ir::catalogue::{Rows, Set, Value};
use crate::ir::s21::Append;
use crate::ir::{Car, Format, RowSet, TableId, TableRows};
use crate::model::{Component, Pack};
use crate::names::STREAM;
use crate::read::scan::independent::{ADDON, badges, boot_plugin, record_name};
use crate::read::scan::scripts::name_of;
use crate::write::carcopy::{self, Game};
use crate::write::catalogue;
use crate::write::s21build::{
    self,
    psin_diff::{Against, psin_fragment},
};

/// The tables' type.
const TABLE: &str = "zmt";
/// The content list, by its name.
const CONTENT: &str = "vehiclecontent";
/// The handling table, by its name.
const HANDLING: &str = "vehiclehandling";
/// What starts a class sheet's name (`vehicles_cars_coupe`).
const CLASS: &str = "vehicles_cars_";

/// The model field the boot plugins set in the game's model info (at +0x36C, `subaru_boot.cpp`
/// `layout`) when it is 0: its name is not known, this is its hash in the catalogue's schema (the
/// key at +1068 of a model definition, `0x92FF53C0` in most stock sedans).
pub const STORAGE_LAYOUT: &str = "_0x37B841D6";
/// The sedans' layout the boot plugins set (`kSedanLayout`).
pub const SEDAN: u32 = 0x92FF_53C0;

/// Why the boot storage is left out.
const STORAGE_WHY: &str = "needs a VISE call that turns on a vehicle's boot storage (its loadout and storage bits, which the plugin sets in the game's memory); the script's events to it go unanswered";
/// Why the badges are left out.
const BADGES_WHY: &str = "needs vise-textures to serve new texture keys a model asks for (OASIS's workshop-badges.asi hooks the game's texture lookups for them)";

/// Why a table of the pack is not read as rows.
#[derive(Debug)]
pub enum Error {
    File(FileError),
    /// The game's table is not found or does not read.
    Game(carcopy::Error),
    /// The pack's table is not the game's with rows appended.
    Rows(s21build::Error),
    /// The car's own record does not take the field.
    Record(catalogue::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(e) => write!(f, "{e}"),
            Self::Game(e) => write!(f, "the game's: {e}"),
            Self::Rows(e) => write!(f, "{e}"),
            Self::Record(e) => write!(f, "its own record: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// The game's table a file of the pack named `name` (its stem, lowercase) is: the table, and its
/// path as a vicerpf mod names it (`stream/<name>` for a class sheet, found by name).
fn table_of(name: &str) -> Option<(TableId, String)> {
    match name {
        CONTENT => Some((
            TableId::Content,
            format!("{}/{CONTENT}.{TABLE}", newcar::METADATA),
        )),
        HANDLING => Some((TableId::Handling, newcar::HANDLING.to_owned())),
        _ if name.starts_with(CLASS) => Some((
            TableId::ClassSheet(name.to_owned()),
            format!("{STREAM}{name}.{TABLE}"),
        )),
        _ => None,
    }
}

/// The file at `path` of the pack.
fn read(fs: &dyn Files, path: &Path) -> Result<bytes::Bytes, Error> {
    fs.read(path).map_err(error::at(path)).map_err(Error::File)
}

/// The rows the pack's table `file` appends to the game's at `path`.
fn rows(game: &mut Game, file: &Path, path: &str) -> Result<Append, Error> {
    let pack = read(game.files(), file)?;
    let (_, stock) = game.stock_forms(path).map_err(Error::Game)?;
    let table = Against {
        stock: &stock,
        pack: &pack,
    };
    psin_fragment(table).map_err(Error::Rows)
}

/// The pack's tables of the component `c`: its folder's `.zmt` files.
fn tables(fs: &dyn Files, c: &Component) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = (files_under(fs, &c.path).into_iter())
        .filter(|f| f.parent() == Some(c.path.as_path()))
        .filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case(TABLE)))
        .collect();
    out.sort();
    out
}

/// The new car of OASIS's independent component `c`, with no donor: its rows of each table its
/// folder ships whole, read against the game's tables of `game` (a table that does not read is
/// left out, logged), and its layout when a plugin of its pack sets one ([`layout`]).
pub(crate) fn car(game: &mut Game, c: &Component) -> Option<Car> {
    let id = c.adds.first()?;
    let _car = crate::log::car(c.format, id).entered();
    let mut car = Car::added(id, c);
    for f in tables(game.files(), c) {
        let file = name_of(&f);
        let stem = file
            .rsplit_once('.')
            .map_or(file.as_str(), |(s, _)| s)
            .to_ascii_lowercase();
        let Some((table, path)) = table_of(&stem) else {
            tracing::warn!(
                file = file.as_str(),
                reason = "not a table whose rows Autoport reads",
                "left out"
            );
            continue;
        };
        match rows(game, &f, &path) {
            Ok(a) => {
                tracing::info!(
                    file = file.as_str(),
                    "its rows read as those it appends to the game's table"
                );
                car.shared.push(TableRows {
                    table,
                    rows: RowSet::PsinAppend(a),
                });
            }
            Err(e) => tracing::warn!(file = file.as_str(), reason = %e, "left out"),
        }
    }
    car.catalogue.fields.extend(layout(game.files(), c, id));
    Some(car)
}

/// The layout a boot plugin of `c`'s pack ([`boot_plugin`]) gives car `id` in the game, as a value
/// of its own record: [`SEDAN`] in [`STORAGE_LAYOUT`], when its record has none (0), as the plugin
/// sets it. `None` when its pack ships no such plugin or the record has one.
fn layout(fs: &dyn Files, c: &Component, id: &str) -> Option<Set> {
    let plugin = name_of(&boot_plugin(fs, c)?);
    let record = c.path.join(ADDON).join(record_name(id));
    let got = read(fs, &record)
        .and_then(|b| catalogue::own_hashes(&b, STORAGE_LAYOUT).map_err(Error::Record));
    match got {
        Ok(v) if !v.is_empty() && v.iter().all(|h| *h == 0) => {
            tracing::info!(
                file = plugin.as_str(),
                "its layout set in its own record ({}) to the sedans', as the plugin sets it in the game",
                record_name(id)
            );
            Some(Set {
                rows: Rows::Model,
                field: STORAGE_LAYOUT.to_owned(),
                value: Value::Hash(SEDAN),
            })
        }
        Ok(_) => {
            tracing::info!(
                file = plugin.as_str(),
                "its own record has a layout already, kept as the plugin keeps it"
            );
            None
        }
        Err(e) => {
            tracing::warn!(file = plugin.as_str(), reason = %e, "its layout left out");
            None
        }
    }
}

/// Car `car` of `c`'s own record with the values set in it ([`Car::catalogue`]), by its file name;
/// `None` when it sets none or they do not go in (logged).
pub(crate) fn record(fs: &dyn Files, c: &Component, car: &Car) -> Option<(String, Vec<u8>)> {
    if car.catalogue.fields.is_empty() {
        return None;
    }
    let name = record_name(&car.id);
    let path = c.path.join(ADDON).join(&name);
    let set = read(fs, &path)
        .and_then(|b| catalogue::set_own(&b, &car.catalogue.fields).map_err(Error::Record));
    match set {
        Ok(b) => Some((name, b)),
        Err(e) => {
            tracing::warn!(file = name.as_str(), reason = %e, "its layout left out");
            None
        }
    }
}

/// What of the independent cars of `packs` needs a VISE feature it has not, logged at each start:
/// the boot storage a plugin of their pack turns on ([`boot_plugin`]) and OASIS's badges.
pub(crate) fn left_out(fs: &dyn Files, packs: &[Pack]) {
    for pack in packs {
        let _pack = crate::log::pack(&pack.id).entered();
        let cars = (pack.components.iter()).filter(|c| c.format == Format::OasisIndependent);
        for c in cars {
            let Some(id) = c.adds.first() else {
                continue;
            };
            let _car = crate::log::car(c.format, id).entered();
            if let Some(p) = boot_plugin(fs, c) {
                let file = name_of(&p);
                tracing::warn!(
                    file = file.as_str(),
                    reason = STORAGE_WHY,
                    "its boot storage left out"
                );
            }
            if let Some((table, n)) = badges(fs, c) {
                let file = name_of(&table);
                tracing::warn!(
                    file = file.as_str(),
                    reason = BADGES_WHY,
                    "its {n} badge texture(s) left out"
                );
            }
        }
    }
}
