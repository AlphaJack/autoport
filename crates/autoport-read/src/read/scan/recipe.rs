//! A car recipe (`installer/car.json`): read at the scan, built from the game at start
//! (`from_game.rs`).

use std::path::{Path, PathBuf};

use super::ReadError;
use super::names::lower_name;
use crate::model::{Component, Pack, PackError, Support};
use crate::read::formats::car_json;
use autoport_ir::files::Files;
use autoport_ir::ir::Format;
use autoport_ir::ir::car_recipe::Recipe;

/// Largest `installer/car.json` read; the M2's is 84 KB.
const MAX_CAR_RECIPE: u64 = 16 << 20;
/// What a car recipe's component waits for.
pub(super) const CAR_RECIPE: &str = "built from the game's files at start (the pack's car recipe)";

/// Whether `f` is a car recipe: `car.json` in an `installer` folder.
#[doc(hidden)]
#[must_use]
pub fn is_car_recipe(f: &Path) -> bool {
    lower_name(f) == car_json::FILE
        && f.parent()
            .and_then(Path::file_name)
            .is_some_and(|d| d.eq_ignore_ascii_case(car_json::DIR))
}

/// Reads the car recipe `f`.
///
/// # Errors
/// The recipe can't be read, is too big or isn't one.
#[doc(hidden)]
pub fn car_recipe(fs: &dyn Files, f: &Path) -> Result<Recipe, ReadError> {
    if fs.meta(f).map_err(ReadError::Io)?.len > MAX_CAR_RECIPE {
        return Err(ReadError::TooBig);
    }
    let text = fs.read_string(f).map_err(ReadError::Io)?;
    car_json::read(&text).map_err(ReadError::CarRecipe)
}

/// The folder a car recipe's files are relative to: `files` beside its `installer` folder.
#[doc(hidden)]
#[must_use]
pub fn recipe_root(f: &Path) -> PathBuf {
    let pack = f.parent().and_then(Path::parent).unwrap_or(f);
    pack.join(car_json::FILES)
}

/// `rel` (`cars/M2/patches.txt`, `/` between its folders) below `root`, a component at a time.
#[doc(hidden)]
#[must_use]
pub fn rel_path(root: &Path, rel: &str) -> PathBuf {
    rel.split(['/', '\\'])
        .filter(|c| !c.is_empty() && *c != "." && *c != "..")
        .fold(root.to_path_buf(), |p, c| p.join(c))
}

/// The pack's files a car recipe `f` lists, and the tables it builds, as paths.
pub(super) fn recipe_files(f: &Path, r: &Recipe) -> Vec<PathBuf> {
    let root = recipe_root(f);
    (r.files.iter())
        .chain(r.tables.iter().map(|t| &t.file))
        .map(|rel| rel_path(&root, rel))
        .collect()
}

/// A car recipe: its tables and stream parts are built from the game at start (`from_game`).
pub(super) fn read_car_recipe(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let r = match car_recipe(fs, f) {
        Ok(r) => r,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let mut c = Component::new(Format::CarRecipe, f.to_path_buf(), r.name.clone());
    c.notes.push(format!(
        "{} table(s) and {} stream part(s) built from the game's files over the {}",
        r.tables.len(),
        r.parts.len(),
        r.donor
    ));
    c.support = Support::Planned(CAR_RECIPE);
    pack.components.push(c);
}
