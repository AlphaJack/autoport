//! The VISE packages in the packs (`ir/vise_package.rs`), checked against the game and merged for
//! Autoport's package, as vise-vfs checks and merges packages at its start.
//!
//! A diff is checked as vise-vfs checks it: the game has its entry, of the type its `ext` names,
//! and the entry is the one the diff was made for (its size and FNV-1a). One that fails is left
//! out alone, with a line. What two packages give for one place is then settled
//! ([`vise_package::settle`]). The models they add are counted for the vehicle model pool
//! ([`Nested::added_past`]).

use std::collections::{BTreeMap, BTreeSet};

use vicerpf_core::hash::joaat;

use crate::write::carcopy::{Game, Keyed};
use crate::write::s21build::{self, register};
use autoport_ir::ir::s21::Fragment;
use autoport_ir::ir::vise::PackageClone;
use autoport_ir::ir::vise_package::{self, Package, Settled, StockDiff, StockEntry};
use autoport_ir::ir::{Base, Car, RowSet, TableId};

/// What of the VISE packages goes to vise-vfs in their packs' packages, past the cars.
#[derive(Debug, Default)]
pub struct Carried {
    /// Their `clone` rows, by package id ([`autoport_ir::ir::vise::Tables::carry_clones`]).
    pub clones: Vec<(String, PackageClone)>,
    /// Their stock entries under new keys (`entries/entries.json`), by package id.
    pub entries: Vec<(String, StockEntry)>,
    /// The pack of each package, by its id (its car's [`autoport_ir::ir::Origin::pack`]).
    pub packs: BTreeMap<String, String>,
}

impl Carried {
    /// The pack of the package `id`; empty when not known.
    #[must_use]
    pub fn pack_of(&self, id: &str) -> &str {
        self.packs.get(id).map_or("", String::as_str)
    }
}

/// The VISE packages, merged: their cars, what goes with them, and what was left out or joined.
#[derive(Debug, Default)]
pub struct Nested {
    /// Their cars, which go after the other cars.
    pub cars: Vec<Car>,
    pub carried: Carried,
    /// What was left out or joined, for the log.
    pub notes: Vec<String>,
    /// The models they add ([`Models`]).
    pub models: Models,
}

/// The models the VISE packages add.
#[derive(Debug, Default)]
pub struct Models {
    /// The names (joaat) of their content list's cars, register clones and register fragments'
    /// records.
    pub names: BTreeSet<u32>,
    /// The records of fragments whose names do not read (the game's register does not).
    pub unnamed: usize,
}

impl Nested {
    /// How many models the VISE packages add past `added` (the other add-ons' names), for the
    /// vehicle model pool: each of [`Models`] once.
    #[must_use]
    pub fn added_past(&self, added: &[&str]) -> usize {
        let others: BTreeSet<u32> = added.iter().map(|name| joaat(name)).collect();
        self.models.names.difference(&others).count() + self.models.unnamed
    }
}

/// `packages`, their diffs checked against `game`, settled.
#[must_use]
pub fn nested(game: &mut Game, packages: Vec<Package>) -> Nested {
    let mut notes = Vec::new();
    let mut checked = Vec::new();
    let packs = (packages.iter())
        .map(|p| (p.id.clone(), p.car.from.pack.clone()))
        .collect();
    for mut p in packages {
        let mut kept = Vec::new();
        for d in std::mem::take(&mut p.diffs) {
            match stock(game, &d) {
                Ok(()) => kept.push(d),
                Err(why) => notes.push(format!(
                    "{}: diffs[{}] 0x{:016x}: {why}; left out, as vise-vfs skips it",
                    p.id, d.index, d.key
                )),
            }
        }
        p.diffs = kept;
        checked.push(p);
    }
    let Settled {
        cars,
        clones,
        entries,
        notes: settled,
    } = vise_package::settle(checked);
    notes.extend(settled);
    let models = models(game, &cars, &clones);
    Nested {
        cars,
        carried: Carried {
            clones,
            entries,
            packs,
        },
        notes,
        models,
    }
}

/// The models the VISE packages' `cars` and `clones` add ([`Models`]).
fn models(game: &mut Game, cars: &[Car], clones: &[(String, PackageClone)]) -> Models {
    let mut out = Models::default();
    for car in cars {
        for t in &car.shared {
            if let (TableId::Content, RowSet::Names(names)) = (&t.table, &t.rows) {
                out.names.extend(names.iter().map(|name| joaat(name)));
            }
        }
        let Base::Given(RowSet::Register(fragment)) = &car.catalogue.base else {
            continue;
        };
        match record_names(game, fragment) {
            Some(names) => out.names.extend(names),
            None => out.unnamed += fragment.records.len(),
        }
    }
    for (_, c) in clones {
        if let PackageClone::Register(row) = c {
            out.names.insert(joaat(&row.to));
        }
    }
    out
}

/// The names of the records `fragment` adds, by the schemas of the game's register; `None` when
/// the register or the fragment does not read.
fn record_names(game: &mut Game, fragment: &Fragment) -> Option<Vec<u32>> {
    let at = Keyed {
        file: super::PACKS,
        archive: super::SHEETS,
        key: super::REGISTER,
    };
    let (archive, entry) = game.keyed(at, None).ok()?;
    let stock = game.archives().read_entry(archive, &entry).ok()?;
    let schemas = register::schemas(&stock).ok()?;
    register::record_names(&schemas, fragment).ok()
}

/// Why vise-vfs skips diff `d`, when it does: the game has no such entry, it is of another type
/// than the diff's, or it is not the entry the diff was made for.
fn stock(game: &mut Game, d: &StockDiff) -> Result<(), Skip> {
    let at = Keyed {
        file: &d.file,
        archive: d.archive,
        key: d.key,
    };
    let (archive, entry) = game.keyed(at, None).map_err(|_| Skip::Missing)?;
    let archives = game.archives();
    let ext = entry.ty.and_then(|ty| archives.ext(ty));
    if ext != Some(d.ext.as_str()) {
        return Err(Skip::Type(ext.unwrap_or_default().to_owned()));
    }
    let bytes = archives
        .read_entry(archive, &entry)
        .map_err(|_| Skip::Missing)?;
    s21build::apply_diff(&d.diff, &bytes).map_err(|_| Skip::Stock)?;
    Ok(())
}

/// Why vise-vfs skips a diff.
#[derive(Debug, thiserror::Error)]
enum Skip {
    #[error("the game has no such entry, or it does not read")]
    Missing,
    #[error("the game's entry is of the type '{0}', not the one given")]
    Type(String),
    #[error("not the expected game entry (other game version?)")]
    Stock,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packages_models_count_once_past_the_other_add_ons() {
        let nested = Nested {
            models: Models {
                names: [joaat("vpa"), joaat("vpb")].into(),
                unnamed: 1,
            },
            ..Nested::default()
        };
        // joaat takes no case: VPA is vpa
        assert_eq!(nested.added_past(&["VPA", "other"]), 2);
        assert_eq!(nested.added_past(&[]), 3);
    }
}
