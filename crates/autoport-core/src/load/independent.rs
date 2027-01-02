//! PROJECT OASIS's independent cars (`read/scan/independent.rs`) as the car IR.
//!
//! New cars with no donor, their rows of the game's tables the pack ships whole read as row changes
//! of the game's own (`write/shared.rs`), and the layout a plugin of the pack gives them at runtime
//! (`read/independent.rs`) set in their own record (`write/catalogue/`). FORMATS.md -> "OASIS
//! independent install".

use autoport_ir::files::Files;
use autoport_ir::ir::catalogue::{Rows, Set, Value};
use autoport_ir::ir::{Car, Format, RowSet, TableRows};
use autoport_ir::log;
use autoport_read::model::{Component, Pack};
use autoport_read::read::cars::CarOf;
use autoport_read::read::independent::{self as read, SEDAN, STORAGE_LAYOUT, Table};
use autoport_read::read::scan::independent::{ADDON, badges, boot_plugin, record_name};
use autoport_read::read::scan::scripts::name_of;
use autoport_write::write::carcopy::Game;
use autoport_write::write::catalogue;
use autoport_write::write::shared::{self, Files as Staged};

/// Why the boot storage is left out.
const STORAGE_WHY: &str = "needs a VISE call that turns on a vehicle's boot storage (its loadout and storage bits, which the plugin sets in the game's memory); the script's events to it go unanswered";
/// Why the badges are left out.
const BADGES_WHY: &str = "needs vise-textures to serve new texture keys a model asks for (OASIS's workshop-badges.asi hooks the game's texture lookups for them)";

/// Why a table or the record of the pack does not go in.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Read(#[from] read::Error),
    #[error("{0}")]
    Write(#[from] shared::Error),
    /// The car's own record does not take the field.
    #[error("its own record: {0}")]
    Record(#[source] catalogue::Error),
}

/// The new car of OASIS's independent component `c`, with no donor: its rows of each table its
/// folder ships whole, read against the game's tables of `game` (a table that does not read is
/// left out, logged), and its layout when a plugin of its pack sets one ([`layout`]).
fn car(game: &mut Game, c: &Component) -> Option<Car> {
    let id = c.adds.first()?;
    let mut car = Car::added(id, c);
    for Table { file, name, at } in read::tables(game.files(), c) {
        let Some((table, path)) = at else {
            tracing::warn!(
                reason = "not a table whose rows Autoport reads",
                "{id}: {name}: left out"
            );
            continue;
        };
        let rows = (|| -> Result<_, Error> {
            let pack = read::file(game.files(), &file)?;
            Ok(shared::appended_rows(game, &path, &pack)?)
        })();
        match rows {
            Ok(a) => {
                tracing::info!(
                    "{id}: {name}: its rows read as those it appends to the game's table"
                );
                car.shared.push(TableRows {
                    table,
                    rows: RowSet::PsinAppend(a),
                });
            }
            Err(e) => tracing::warn!(reason = %e, "{id}: {name}: left out"),
        }
    }
    car.catalogue.fields.extend(layout(game.files(), c, id));
    Some(car)
}

/// The layout a boot plugin of `c`'s pack ([`boot_plugin`]) gives car `id` in the game, as a value
/// of its own record.
///
/// [`SEDAN`] in [`STORAGE_LAYOUT`], when its record has none (0), as the plugin sets it. `None`
/// when its pack ships no such plugin or the record has one.
fn layout(fs: &dyn Files, c: &Component, id: &str) -> Option<Set> {
    let plugin = name_of(&boot_plugin(fs, c)?);
    let got = read::record(fs, c, id)
        .map_err(Error::Read)
        .and_then(|b| catalogue::own_hashes(&b, STORAGE_LAYOUT).map_err(Error::Record));
    match got {
        Ok(v) if !v.is_empty() && v.iter().all(|h| *h == 0) => {
            tracing::info!(
                "{id}: {}: its layout set to the sedans', as {plugin} sets it in the game",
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
                "{id}: {}: its layout kept, as {plugin} keeps one the record has",
                record_name(id)
            );
            None
        }
        Err(e) => {
            tracing::warn!(reason = %e, "{id}: its layout of {plugin} left out");
            None
        }
    }
}

/// Car `car` of `c`'s own record with the values set in it ([`Car::catalogue`]), by its file name;
/// `None` when it sets none or they do not go in (logged).
fn record(fs: &dyn Files, c: &Component, car: &Car) -> Option<(String, Vec<u8>)> {
    if car.catalogue.fields.is_empty() {
        return None;
    }
    let name = record_name(&car.id);
    let set = read::record(fs, c, &car.id)
        .map_err(Error::Read)
        .and_then(|b| catalogue::set_own(&b, &car.catalogue.fields).map_err(Error::Record));
    match set {
        Ok(b) => Some((name, b)),
        Err(e) => {
            tracing::warn!(reason = %e, "{}: {name}: its layout left out", car.id);
            None
        }
    }
}

/// OASIS's independent cars of `oasis` ([`car`]), each one's own record with the values set in it
/// put in `files` ([`record`]).
pub(crate) fn cars(game: &mut Game, oasis: &[&Component], files: &mut Staged) -> Vec<Car> {
    let mut out = Vec::new();
    for c in oasis {
        let Some(car) = car(game, c) else {
            continue;
        };
        if let Some((name, b)) = record(game.files(), c, &car) {
            files.insert(shared::staged_path(&format!("{ADDON}/{name}")), b);
        }
        out.push(car);
    }
    out
}

/// What of the independent cars of `packs` needs a VISE feature it has not, logged at each start:
/// the boot storage a plugin of their pack turns on ([`boot_plugin`]) and OASIS's badges.
pub(crate) fn left_out(fs: &dyn Files, packs: &[Pack]) {
    for pack in packs {
        let _pack = log::pack(&pack.id).entered();
        let cars = (pack.components.iter()).filter(|c| c.format == Format::OasisIndependent);
        for c in cars {
            let Some(id) = c.adds.first() else {
                continue;
            };
            let _car = log::car(c.format, id).entered();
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
