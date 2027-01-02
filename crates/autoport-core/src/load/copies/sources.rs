//! The files of the mods the copies are built from: a mod folder or `modifs.zip`, a pack's models
//! with their records, a Czft add-on's rows, a build recipe, an installer's `liste.txt`; each read
//! by `read/copies.rs` and made over `car copy` by `write/copies.rs`.

use std::path::Path;

use super::{Error, R};
use autoport_ir::ir::Format;
use autoport_ir::ir::Renaming;
use autoport_read::model::{CarCopy, Component, CopySource};
use autoport_read::read::copies as read;
use autoport_read::read::czft;
use autoport_read::read::formats::opensix_pack::Place;
use autoport_write::write::carcopy::Game;
use autoport_write::write::copies::{self as write, Files, NewCar, Records};
use autoport_write::write::forge;
use autoport_write::write::{lncar, oasis};

/// A vicerpf mod with no new car but entries of the game's archives: put in the game's tables
/// with the car copies.
pub(super) fn no_car_mod(c: &Component) -> bool {
    c.copy.is_none() && c.format == Format::Vicerpf
}

/// The vicerpf mod files of `c`; what of the pack is left out goes in `log`.
pub(super) fn mod_files(
    game: &mut Game,
    c: &Component,
    copy: &CarCopy,
    log: &mut Vec<String>,
) -> R<Files> {
    let car = NewCar {
        name: &copy.name,
        shown: &copy.shown,
    };
    let made = |game: &mut Game| -> R<Files> {
        let donor = copy.donor.as_deref().ok_or(Error::NoDonor)?;
        Ok(write::made(game, donor, car)?)
    };
    match &copy.source {
        CopySource::ModFolder => Ok(read::folder_files(game.files(), &c.path)?),
        CopySource::Models => {
            let mut files = made(game)?;
            let resources = c.path.join(oasis::RESOURCES);
            // OASIS's data files are its donor's with a link cleared: the copy's are used
            let (dir, records) = if c.format == Format::OasisAddon {
                (&resources, Records::Copy)
            } else {
                (&c.path, Records::Own)
            };
            let own = read::own_files(game.files(), dir, (copy.name.as_str(), records), &files)?;
            files.extend(own);
            // a package update's models, over its own (`load/forge_update.rs`)
            if let Some(over) = &c.updated {
                let own =
                    read::own_files(game.files(), over, (copy.name.as_str(), records), &files)?;
                files.extend(own);
            }
            // a Vehicle Workshop package's own wheels and levels of detail
            if let Some(w) = &c.workshop {
                for (at, path) in &w.files {
                    files.insert(at.clone(), read::file(game.files(), path)?);
                }
                for (at, text) in &w.texts {
                    files.insert(at.clone(), text.clone().into_bytes());
                }
            }
            // an installed Vehicle Forge add-on's own handling values
            if records == Records::Own
                && let Some(edits) = &c.forge
            {
                forge::apply(&mut files, edits).map_err(Error::ForgeEdits)?;
            }
            if c.format == Format::CzftAddon {
                log.extend(czft_rows(game, &mut files, &c.path, copy)?);
            }
            Ok(files)
        }
        CopySource::ZipModels => {
            let mut files = made(game)?;
            let (own, manifest) = read::zip_files(game.files(), c, copy, &files)?;
            write::over_bikepack(&mut files, own, manifest.as_deref(), &copy.name)?;
            Ok(files)
        }
        CopySource::Recipe(recipe) => Ok(write::recipe_files(game, recipe, car)?),
        CopySource::OpenSix(item) => {
            let mut files = made(game)?;
            let place = Place {
                file: &c.path,
                item: item.as_deref(),
            };
            let (models, shape) = read::opensix_models(game.files(), place)?;
            write::over_opensix(&mut files, models, &shape, &copy.name)?;
            Ok(files)
        }
        CopySource::Lncar(manifest) => {
            let mut files = made(game)?;
            lncar::over_copy(game.files(), &c.path, manifest, &mut files, log)?;
            Ok(files)
        }
        CopySource::Liste(installer) => {
            let copied = made(game)?;
            Ok(write::liste_files(game, installer, &copied)?)
        }
    }
}

/// A Czft add-on's own catalogue records, handling row and class items, from the installer's
/// tables next to its folder `dir`, over those of its copy `copy`. Lines for the log.
fn czft_rows(game: &mut Game, files: &mut Files, dir: &Path, copy: &CarCopy) -> R<Vec<String>> {
    let car = copy.name.as_str();
    let mut said = Vec::new();
    let tables = czft::tables(game.files(), dir);
    if let Some(t) = &tables.catalogue {
        let pack = read::file(game.files(), t)?;
        said.extend(write::czft_records(game, files, &pack)?);
    }
    if let Some(t) = &tables.handling {
        let pack = read::file(game.files(), t)?;
        said.extend(write::czft_handling(game, files, &pack, car)?);
    }
    if let Some(t) = &tables.class {
        let pack = read::file(game.files(), t)?;
        let names = Renaming {
            donor: copy.donor.as_deref().unwrap_or_default(),
            name: car,
        };
        said.extend(write::czft_class(files, &pack, names)?);
    }
    Ok(said)
}
