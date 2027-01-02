//! New cars from packs, put in the game with vicerpf's `car copy` (`carcopy.rs`) and as s21build
//! does (`s21cars.rs`), and room for every added model (`gameconfig.rs`).
//!
//! Before planning, [`build`] makes each waiting car-copy component's vicerpf mod files (a vicerpf
//! mod folder; an installer's `liste.txt` over `car copy`; the models and own records of a Czft
//! add-on, a `.bikepack`, a Vehicle Forge or an `LNcarLoader` add-on, over `car copy` of its
//! donor) and its add-on files: read by `read/copies.rs`, made by `write/copies.rs`. After
//! planning, [`shared()`] puts the kept ones into the game's tables together and raises the
//! vehicle model pool (`write/shared.rs`). FORMATS.md -> "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::path::Path;

use crate::{load::independent, load::s21cars};
use autoport_ir::cache::copy::PIECE;
use autoport_ir::cache::copy::RECORDS;
use autoport_ir::cache::{Cache, Kept};
use autoport_ir::error::FileError;
use autoport_ir::files::Host;
use autoport_ir::ir::{Base, Car, Format, Kind, Origin, Renaming};
use autoport_read::model::{CarCopy, Component, CopySource, Pack, StagedCopy, Support};
use autoport_read::read::cars::OriginOf;
use autoport_read::read::cars::valet_roofs;
use autoport_read::read::copies::{self as read, NewCars};
use autoport_read::read::from_game::fresh;
use autoport_write::write::carcopy::{self, Game};
use autoport_write::write::catalogue;
use autoport_write::write::copies::{self as write, Built};
use autoport_write::write::czft;
use autoport_write::write::lncar;
use autoport_write::write::oasis;
use autoport_write::write::package::{Made, made_for};
use autoport_write::write::shared::{self, Room};

use autoport_write::write::shared::Shared;

mod sources;
use autoport_ir::files;
use autoport_ir::ir;
use autoport_write::write::forge;
use sources::{mod_files, no_car_mod};

type R<T> = Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Read(#[from] read::Error),
    #[error("{0}")]
    Write(#[from] write::Error),
    #[error("{0}")]
    Shared(#[from] shared::Error),
    #[error("{0}")]
    Car(#[from] carcopy::Error),
    #[error("{0}")]
    S21(#[from] s21cars::Error),
    #[error("{0}")]
    Oasis(#[source] oasis::Error),
    #[error("{0}")]
    ForgeEdits(#[source] forge::Error),
    #[error("{0}")]
    Czft(#[source] czft::Error),
    #[error("{0}")]
    Lncar(#[from] lncar::Error),
    #[error("{0}")]
    File(#[from] FileError),
    /// The component names no donor car.
    #[error("no donor")]
    NoDonor,
}

/// Makes each waiting car-copy component's vicerpf mod files and add-on files (`addon/`, staged
/// by the package) into `cache/carcopy/<key>`; each becomes ready, or refused with the reason.
/// Lines for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut log = Vec::new();
    let mut game: Option<Game> = None;
    for pack in packs.iter_mut() {
        for c in &mut pack.components {
            let mut copy = c.copy.clone();
            if (copy.is_none() && !no_car_mod(c)) || !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let out = cache.keyed(Kept::CarCopy, &built_name(c));
            let inputs = read::inputs(host, c, game_dir);
            if fresh(host, &out, &inputs) {
                log.push(format!("{} / {}: car copy made earlier", pack.id, c.label));
                c.records = read::own_names(host, &out);
                c.support = Support::Ready;
                c.built = Some(out);
                continue;
            }
            let mut left = Vec::new();
            let made = (|| -> R<usize> {
                let g = match &mut game {
                    Some(g) => g,
                    None => game.insert(Game::open(host, game_dir)?),
                };
                if let Some(copy) = copy.as_mut() {
                    find_donor(host, g, c, copy)?;
                    c.copy = Some(copy.clone());
                }
                let mut files = match &copy {
                    Some(copy) => mod_files(g, c, copy, &mut left)?,
                    None => read::folder_files(host, &c.path)?,
                };
                let own = [PIECE, RECORDS].map(|k| files.remove(k));
                // the shared tables are patched once, for all cars, in `shared`
                let names = copy.as_ref().and_then(|c| {
                    c.donor.as_deref().map(|donor| Renaming {
                        donor,
                        name: &c.name,
                    })
                });
                let addons = write::addons_of(g, &files, names)?;
                let b = Built {
                    files: &files,
                    addons: &addons,
                    own: &own,
                    inputs: &inputs,
                };
                files::apply(host, &out, write::built(&out, &b))?;
                Ok(addons.len())
            })();
            log.extend(
                left.iter()
                    .map(|l| format!("{} / {}: {l}", pack.id, c.label)),
            );
            match made {
                Ok(n) => {
                    log.push(format!(
                        "{} / {}: car copy of {}: {n} add-on files",
                        pack.id,
                        c.label,
                        copy.as_ref()
                            .and_then(|c| c.donor.as_deref())
                            .unwrap_or("a vicerpf mod")
                    ));
                    c.support = Support::Ready;
                    c.records = read::own_names(host, &out);
                    c.built = Some(out);
                }
                Err(e) => {
                    log.push(format!("{} / {}: no car copy: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                }
            }
        }
    }
    log
}

/// The donor of a copy that names none, from the car's own `vehicleinfostr`, made from its
/// donor's: PROJECT OASIS's (in its `resources/`), and a loose add-on set's.
fn find_donor(host: &dyn Host, g: &mut Game, c: &Component, copy: &mut CarCopy) -> R<()> {
    if copy.donor.is_some() {
        return Ok(());
    }
    let donor = match c.format {
        Format::OasisAddon => oasis::donor(g, &oasis::resources(&c.path), &copy.name),
        Format::ViseStream => {
            let sheet = read::set_sheet(host, &c.path, &copy.name).ok_or(Error::NoDonor)?;
            oasis::nearest(g, &sheet)
        }
        _ => return Ok(()),
    };
    copy.donor = Some(donor.map_err(Error::Oasis)?);
    Ok(())
}

/// What a component's copy is cached by: its path, and the vehicle pack in it when it is one of a
/// package's (a package may hold several).
fn built_name(c: &Component) -> String {
    let path = c.path.to_string_lossy();
    match c.copy.as_ref().map(|k| &k.source) {
        Some(CopySource::OpenSix(Some(item))) => format!("{path}#{item}"),
        _ => path.into_owned(),
    }
}

/// Each kept (load order) car copy's catalogue inputs into `stock`, from its built car
/// (`read::copies::built_car`).
///
/// The donor of rows it clones, whether it has its own handling row to link ([`catalogue::AddOn::handling`]), and
/// its own catalogue values ([`catalogue::AddOn::sets`]).
pub fn catalogue_inputs(fs: &dyn files::Files, kept: &[&Component], stock: &mut catalogue::Stock) {
    for c in kept {
        let (Some(copy), Some(built)) = (&c.copy, &c.built) else {
            continue;
        };
        let Ok(car) = read::built_car(fs, c, built) else {
            continue;
        };
        if let (Kind::AddOn { donor: Some(d) }, Base::CloneDonor) = (&car.kind, &car.catalogue.base)
        {
            stock
                .donors
                .entry(copy.name.clone())
                .or_insert_with(|| d.to_string());
        }
        if read::own_handling_info(fs, built, copy) {
            stock.handling.insert(copy.name.clone());
        }
        if !car.catalogue.fields.is_empty() {
            stock.sets.insert(copy.name.clone(), car.catalogue.fields);
        }
    }
}

/// The models the `kept` components add (sorted, once each), and the components that are new cars.
fn new_cars<'a>(kept: &[&'a Component]) -> (Vec<&'a str>, NewCars<'a>) {
    let mut added: Vec<&str> = kept.iter().flat_map(|c| c.add_names()).collect();
    added.sort_unstable();
    added.dedup();
    let chosen = StagedCopy::chosen(kept.iter().copied().filter(|c| c.support == Support::Ready));
    let cars = NewCars {
        staged: chosen.and_then(|s| kept.iter().copied().find(|c| c.staged.as_ref() == Some(s))),
        copies: kept
            .iter()
            .copied()
            .filter(|c| (c.copy.is_some() || no_car_mod(c)) && c.built.is_some())
            .collect(),
        s21: kept
            .iter()
            .copied()
            .filter(|c| s21cars::is_s21(c))
            .collect(),
        independent: kept
            .iter()
            .copied()
            .filter(|c| c.format == Format::OasisIndependent && c.support == Support::Ready)
            .collect(),
        nested: kept.iter().copied().filter(|c| c.vise.is_some()).collect(),
    };
    (added, cars)
}

/// Puts the kept car-copy components in the game's tables together.
///
/// Raises the vehicle model pool to the stock size plus every model the `kept` components (load
/// order, with their packs' ids) add, the VISE packages in the packs' too. Each car's rows that
/// vise-vfs merges go in its pack's package. Written to `cache/carcopy/shared`.
#[must_use]
pub fn shared(
    host: &dyn Host,
    kept: &[(&str, &Component)],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Shared {
    let mut out = Shared::default();
    let packs = Packs(kept.iter().map(|(p, c)| (c.path.as_path(), *p)).collect());
    let kept: Vec<&Component> = kept.iter().map(|(_, c)| *c).collect();
    let (added, cars) = new_cars(&kept);
    if added.is_empty() && cars.copies.is_empty() && cars.s21.is_empty() && cars.nested.is_empty() {
        return out;
    }
    let dir = cache.join("carcopy").join("shared");
    let inputs = read::shared_inputs(host, game_dir, &added, &cars);
    let rows: Vec<String> = cars
        .s21
        .iter()
        .flat_map(|c| c.add_names())
        .map(str::to_owned)
        .collect();
    if fresh(host, &dir, &inputs)
        && let Ok(cached) = read::cached(host, &dir)
        && let Ok(mut log) = read::cached_log(host, &dir)
    {
        log.push("new cars' shared tables made earlier".to_owned());
        return Shared {
            staged: cached.staged,
            serve: cached.serve,
            log,
            catalogue: cached.catalogue,
            rows,
        };
    }
    let done = (|| -> R<()> {
        let mut game = Game::open(host, game_dir)?;
        let (files, changes) = tables(&mut game, (&cars, &packs), &added, &mut out.log)?;
        out.catalogue = shared::catalogue_of(&changes.all);
        shared::ranges(&game, changes, &mut out);
        let ops = shared::cache_ops(&dir, &files, &out, &inputs);
        files::apply(host, &dir, ops)?;
        out.staged = shared::staged_in(&dir, &files);
        Ok(())
    })();
    if let Err(e) = done {
        out.log.push(format!("new cars' shared tables: {e}"));
        out.staged.clear();
        out.serve.clear();
    } else {
        out.rows = rows;
    }
    out
}

/// The rows of the handling table in the copy of a pack's shared files its plugin puts in place
/// (the V Cars packs': the game's with every car of the packs appended), as the `S21PSIN1`
/// fragment that appends them, held by a car of no name of the component `c` with that copy.
/// `None` when the copy has none; logged and left out when it is not the game's with rows
/// appended.
fn staged_handling(game: &mut Game, c: &Component, log: &mut Vec<String>) -> Option<Car> {
    let path = read::staged_handling(game.files(), c)?;
    let rows = (|| -> R<ir::TableRows> {
        let pack = read::file(game.files(), &path)?;
        Ok(shared::staged_rows(game, &pack)?)
    })();
    match rows {
        Ok(rows) => {
            log.push(format!(
                "{}: the handling rows of its pack's shared files merged with the other cars'",
                c.label
            ));
            let mut car = Car::new(&c.label, Kind::Unnamed, Origin::of(c));
            car.shared.push(rows);
            Some(car)
        }
        Err(e) => {
            log.push(format!("{}: left out; {e}", path.display()));
            None
        }
    }
}

/// The shared files by their path in the package, and the game entries they change: the new cars
/// read (the s21 cars', a pack's staged handling rows, OASIS's independent cars', the car
/// copies', the VISE packages' in the packs) and put in the game's tables (`shared::tables`), with
/// the independent cars' own records.
fn tables(
    game: &mut Game,
    (new, packs): (&NewCars<'_>, &Packs<'_>),
    added: &[&str],
    log: &mut Vec<String>,
) -> R<(Made, shared::Changes)> {
    let NewCars {
        copies,
        s21,
        staged,
        independent: oasis,
        nested,
    } = new;
    let mut records = shared::Files::new();
    let mut cars = s21cars::cars(game, s21, log)?;
    cars.extend(staged.and_then(|c| staged_handling(game, c, log)));
    cars.extend(independent::cars(game, oasis, &mut records));
    // car copies after the s21 cars
    let mut own = 0;
    for c in copies {
        let Some(built) = c.built.as_deref() else {
            continue;
        };
        let car = read::copy_car(game.files(), c, built)?;
        own += usize::from(matches!(car.catalogue.base, Base::Given(_)));
        if matches!(car.handling.base, Base::Given(_)) {
            log.push(format!(
                "{}: its own handling file left out; the car copy's row, its donor's, is used",
                car.id
            ));
        }
        cars.push(car);
    }
    if own > 0 {
        log.push(format!(
            "{}: {own} car copies' own records",
            catalogue::NAME
        ));
    }
    // the VISE packages in the packs after the cars, as vise-vfs merges packages in turn
    let packages = (nested.iter())
        .filter_map(|c| c.vise.as_deref().cloned())
        .map(|mut p| {
            packs.mark(&mut p.car);
            p
        })
        .collect();
    let rows = shared::nested(game, packages);
    // the pool's room: the packs' add-ons, and the models the VISE packages add past them
    let room = Room {
        added: added.len() + rows.added_past(added),
        roofs: valet_roofs(game.files(), s21),
    };
    log.extend(rows.notes);
    cars.extend(rows.cars);
    for car in &mut cars {
        packs.mark(car);
    }
    let (mut files, changes) = shared::tables(game, &cars, rows.carried, room, log)?;
    files.append(&mut made_for(None, records));
    Ok((files, changes))
}

/// The pack of each kept component, by its folder.
struct Packs<'a>(BTreeMap<&'a Path, &'a str>);

impl Packs<'_> {
    /// `car`'s pack, when it has none, by the folder of the component it is read from.
    fn mark(&self, car: &mut Car) {
        if car.from.pack.is_empty()
            && let Some(p) = self.0.get(car.from.path.as_path())
        {
            (*p).clone_into(&mut car.from.pack);
        }
    }
}

#[cfg(test)]
mod tests;
