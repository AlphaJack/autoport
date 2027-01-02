//! The VISE packages in the packs (`ir/vise_package.rs`), checked against the game and merged for
//! Autoport's package, as vise-vfs checks and merges packages at its start.
//!
//! A diff is checked as vise-vfs checks it: the game has its entry, of the type its `ext` names,
//! and the entry is the one the diff was made for (its size and FNV-1a). One that fails is left
//! out alone, with a line. What two packages give for one place is then settled
//! ([`vise_package::settle`]).

use crate::ir::Car;
use crate::ir::vise::PackageClone;
use crate::ir::vise_package::{self, Package, Settled, StockDiff, StockEntry};
use crate::write::carcopy::{Game, Keyed};
use crate::write::s21build;

/// What of the VISE packages goes to vise-vfs as Autoport's package's rows, past the cars.
#[derive(Debug, Default)]
pub struct Carried {
    /// Their `clone` rows, by package id ([`crate::ir::vise::Tables::carry_clones`]).
    pub clones: Vec<(String, PackageClone)>,
    /// Their stock entries under new keys (`entries/entries.json`).
    pub entries: Vec<StockEntry>,
}

/// The VISE packages, merged: their cars, what goes with them, and what was left out or joined.
#[derive(Debug, Default)]
pub struct Nested {
    /// Their cars, which go after the other cars.
    pub cars: Vec<Car>,
    pub carried: Carried,
    /// What was left out or joined, for the log.
    pub notes: Vec<String>,
}

/// `packages`, their diffs checked against `game`, settled.
#[must_use]
pub fn nested(game: &mut Game, packages: Vec<Package>) -> Nested {
    let mut notes = Vec::new();
    let mut checked = Vec::new();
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
    Nested {
        cars,
        carried: Carried { clones, entries },
        notes,
    }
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
