//! s21carloader cars built at start, as s21build does, and staged as loose files.
//!
//! [`build`] reads each waiting s21 car (`read/s21cars.rs`) and makes its new entries (its grafts
//! with a `like`, `S21DIFF1` files applied to the game's entries) into add-on files under
//! `cache/s21/<key>/addon/` (`write/s21cars.rs`), staged by the package as car copy's are.
//! [`edits`] gives, for the kept cars together, the changes of the game's shared tables (the
//! register, the car list, the lists built from the cars' parts, and entries a car replaces
//! whole), which `copies.rs` applies with car copy's and stages whole. FORMATS.md -> "s21carloader
//! car". The combining logic is s21build's (`s21build.rs`).

use std::path::Path;

use crate::load::native_sound;
use autoport_ir::cache::s21::STAMP;
use autoport_ir::cache::{Cache, Kept};
use autoport_ir::error::FileError;
use autoport_ir::files;
use autoport_ir::files::Host;
use autoport_ir::ir::s21car::Over;
use autoport_ir::ir::{Car, Format};
use autoport_read::model::{Component, CopySource, Pack, Support};
use autoport_read::read::s21cars::{self as read, Folders};
use autoport_write::write::carcopy::{self, Edit, Game};
use autoport_write::write::rebuild;
use autoport_write::write::s21cars::{self as write, Opened};
use autoport_write::write::shared;
use autoport_write::write::valet;
use autoport_write::write::valet_lamps::Request;

type R<T> = Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Read(#[from] read::Error),
    #[error("{0}")]
    Write(#[from] write::Error),
    #[error("{0}")]
    Car(#[from] carcopy::Error),
    #[error("{0}")]
    File(#[from] FileError),
    /// A folder of shared lists is for a car no pack has.
    #[error("{0}: not a file of the car")]
    NotInCar(String),
}

/// Builds each waiting s21 car's add-on files into `cache/s21/<key>`; each becomes ready, or
/// refused with the reason. A folder of shared lists becomes ready when a pack has its car. Lines
/// for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut log = Vec::new();
    let mut opened = Opened::default();
    let cars: Vec<String> = packs
        .iter()
        .flat_map(|p| &p.components)
        .filter(|c| matches!(c.format, Format::S21 | Format::S21Dll))
        .map(|c| c.label.to_ascii_lowercase())
        .collect();
    for pack in packs.iter_mut() {
        let mut added = Vec::new();
        for c in &mut pack.components {
            if !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let out = cache.keyed(Kept::S21, &c.path.to_string_lossy());
            if matches!(c.format, Format::S21 | Format::S21Dll) {
                let patched = out.with_extension("patches");
                let at = Folders {
                    game: game_dir,
                    out: &patched,
                };
                match patches(host, c, at) {
                    Ok(Some(p)) => added.push(p),
                    Ok(None) => {}
                    Err(e) => {
                        log.push(format!("{} / {}: not built: {e}", pack.id, c.label));
                        c.support = Support::Refused(e.into());
                        continue;
                    }
                }
            }
            let made = match c.format {
                Format::S21 | Format::S21Dll | Format::S21Grafts => built_car(
                    host,
                    c,
                    Folders {
                        game: game_dir,
                        out: &out,
                    },
                    &mut opened,
                )
                .map(|(n, cached)| {
                    let what = if c.format == Format::S21Grafts {
                        "s21 shared grafts"
                    } else {
                        "s21 car"
                    };
                    if cached {
                        format!("{what} built earlier ({n} files)")
                    } else {
                        format!("{what}: {n} files")
                    }
                }),
                Format::S21Shared => shared_lists(host, c, &cars, &out),
                _ => continue,
            };
            match made {
                Ok(line) => {
                    log.push(format!("{} / {}: {line}", pack.id, c.label));
                    c.support = Support::Ready;
                    c.built = Some(out);
                }
                Err(e) => {
                    log.push(format!("{} / {}: not built: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                    let label = format!("{} texture patches", c.label);
                    added.retain(|p: &Component| p.label != label);
                }
            }
        }
        pack.components.extend(added);
    }
    log
}

/// Adds each built `LNcarLoader` car's texture patches to its pack.
///
/// Each car's `lncar.json` `patches` become a component of their byte ranges; a car whose patches
/// do not read or are for another game is refused, with the reason. Its car copy is built already
/// (`copies.rs`). Lines for the log.
pub fn build_lncar_patches(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut log = Vec::new();
    for pack in packs.iter_mut() {
        let mut added = Vec::new();
        for c in &mut pack.components {
            if c.format != Format::Lncar || c.support != Support::Ready {
                continue;
            }
            let patched = cache
                .keyed(Kept::S21, &c.path.to_string_lossy())
                .with_extension("patches");
            let at = Folders {
                game: game_dir,
                out: &patched,
            };
            match lncar_patches(host, c, at) {
                Ok(p) => added.extend(p),
                Err(e) => {
                    log.push(format!("{} / {}: not built: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                }
            }
        }
        pack.components.extend(added);
    }
    log
}

/// The car's `S21PTCH1` texture patches as a component of same-length byte ranges of the game's
/// files (`read::s21cars::patches`), their bytes copied to `at.out`.
fn patches(host: &dyn Host, c: &Component, at: Folders<'_>) -> R<Option<Component>> {
    let Some(p) = read::patches(host, c, at)? else {
        return Ok(None);
    };
    Ok(Some(patch_component(host, c, Format::S21, at, p)?))
}

/// The texture patches `p` of car `c` as a component of `format` with their ranges, their bytes
/// copied to `at.out`.
fn patch_component(
    host: &dyn Host,
    c: &Component,
    format: Format,
    at: Folders<'_>,
    p: read::Patches,
) -> R<Component> {
    for (copy, bytes) in &p.copies {
        files::write(host, copy, bytes.as_slice())?;
    }
    let mut t = Component::new(
        format,
        at.out.to_path_buf(),
        format!("{} texture patches", c.label),
    );
    t.ranges = p.ranges;
    t.notes
        .push(format!("{} S21PTCH1 texture patch(es)", p.files));
    Ok(t)
}

/// The `LNcarLoader` car `c`'s texture patches (`lncar.json` `patches`, `S21PTCH1` files as an s21
/// car's), as [`patches`] gives an s21 car's; `None` when it has none. Its car copy is built
/// already (`copies.rs`).
fn lncar_patches(host: &dyn Host, c: &Component, at: Folders<'_>) -> R<Option<Component>> {
    let names = match c.copy.as_ref().map(|k| &k.source) {
        Some(CopySource::Lncar(car)) => car.patches.as_slice(),
        _ => return Ok(None),
    };
    let Some(p) = read::lncar_patches(host, &c.path, names, at)? else {
        return Ok(None);
    };
    Ok(Some(patch_component(host, c, Format::Lncar, at, p)?))
}

/// The car's folder `cache/s21/<key>`, built unless it was for the same inputs: (add-on files,
/// whether it was built before).
fn built_car(
    host: &dyn Host,
    c: &mut Component,
    at: Folders<'_>,
    opened: &mut Opened,
) -> R<(usize, bool)> {
    let Folders {
        game: game_dir,
        out,
    } = at;
    let inputs = read::inputs(host, c, game_dir)?;
    let over = if c.format == Format::S21Grafts {
        Over::Loose
    } else {
        Over::Tables
    };
    if let Some((requests, records)) = read::cached(host, out, &inputs.stamp)? {
        c.requests = requests;
        c.records = records;
        let addon = write::addon_dir(out, over);
        return Ok((rebuild::built_files(host, &addon), true));
    }
    let game = &mut opened.game;
    let g = match game {
        Some(g) => g,
        None => game.insert(Game::open(host, game_dir)?),
    };
    let files = read::graft_files(&inputs.car, &inputs.src, over)?;
    let mut made = write::addons(g, &inputs.car, files, over)?;
    if let Some(found) = &inputs.lamps {
        let want = Request {
            car: &inputs.car.name,
            lamps: &found.lamps,
        };
        write::own_lamps(g, &mut opened.presets, want, &mut made);
    }
    let fragment = read::register(&inputs.car, &inputs.src)?;
    let records = write::record_names(g, fragment.as_ref())?;
    let ops = write::built(out, over, &made, &records, &inputs.stamp);
    files::apply(host, out, ops)?;
    let n = made.files.len();
    c.notes.extend(made.notes);
    c.requests = made.requests;
    c.records = records;
    Ok((n, false))
}

/// A folder of `.s21diff` files for another car: nothing to build; its files take the place of that
/// car's when the shared tables are made. Refused when no pack has that car.
fn shared_lists(host: &dyn Host, c: &Component, cars: &[String], out: &Path) -> R<String> {
    let target = target_of(c);
    if !cars.contains(&target) {
        return Err(Error::NotInCar(format!("no pack has the s21 car {target}")));
    }
    let text = read::stamp_of(host, &c.path);
    files::write(host, &out.join(STAMP), text)?;
    Ok(format!("lists for the s21 car {target}, used with it"))
}

/// The car a folder of shared lists is for: the folder's name.
fn target_of(c: &Component) -> String {
    c.path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().to_ascii_lowercase())
}

/// Whether `c` is a built s21 car or shared lists, whose tables [`edits`] makes.
#[must_use]
pub const fn is_s21(c: &Component) -> bool {
    matches!(c.format, Format::S21 | Format::S21Dll | Format::S21Shared) && c.built.is_some()
}

/// Car `c` with its register fragment, name, parts and the entries it replaces whole (a change
/// file as that entry's diff, applied when the tables are merged); files of `overrides` (folders
/// of shared lists for a car) take the place of the car's own.
fn read_car(
    game: &mut Game,
    c: &Component,
    overrides: &[(String, &Path)],
    log: &mut Vec<String>,
) -> R<Car> {
    let got = read::car(game.files(), c, overrides)?;
    let mut car = got.car;
    log.extend(got.left);
    if let Some(native) = &got.native {
        log.push(native_sound::line(game, &got.s21.name, native));
    }
    log.extend(valet::with_car(
        game,
        &mut car,
        &got.s21,
        got.valet.as_ref(),
    ));
    for w in got.wholes {
        car.shared.push(write::whole(game, w)?);
    }
    Ok(car)
}

/// The kept s21 components `kept` (priority order) as cars; folders of shared lists are read into
/// the car they are for. Lines for the log.
///
/// # Errors
/// A car's files do not read, or a change file over another entry is for other stock bytes.
pub fn cars(game: &mut Game, kept: &[&Component], log: &mut Vec<String>) -> R<Vec<Car>> {
    let overrides: Vec<(String, &Path)> = kept
        .iter()
        .filter(|c| c.format == Format::S21Shared)
        .map(|c| (target_of(c), c.path.as_path()))
        .collect();
    kept.iter()
        .filter(|c| c.format != Format::S21Shared)
        .map(|c| read_car(game, c, &overrides, log))
        .collect()
}

/// The changes of the game's shared tables for the kept s21 components `kept` (priority order):
/// [`cars`] merged ([`shared::merge`]).
///
/// # Errors
/// As [`cars`].
pub fn edits(game: &mut Game, kept: &[&Component], log: &mut Vec<String>) -> R<Vec<Edit>> {
    let cars = cars(game, kept, log)?;
    Ok(shared::merge(&cars, log).edits)
}

#[cfg(test)]
#[path = "s21cars_tests.rs"]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the s21 car, for the golden output's packs"
)]
pub(crate) mod tests;
