//! PROJECT OASIS's independent cars' own files, read.
//!
//! The game's tables their pack ships whole (`read/scan/independent.rs`), by the table of the game
//! each one is, their own record, and the layout a plugin of their pack gives them at runtime.
//! `write/shared.rs` reads those tables as the rows they append to the game's;
//! `load/independent.rs` runs both. FORMATS.md -> "OASIS independent install".

use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;

use crate::model::Component;
use crate::read::scan::independent::{ADDON, record_name};
use crate::read::scan::scripts::name_of;
use autoport_ir::error::{self, FileError};
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir::TableId;
use autoport_ir::names::STREAM;

/// The tables' type.
const TABLE: &str = "zmt";
/// The content list, by its name.
const CONTENT: &str = "vehiclecontent";
/// The handling table, by its name.
const HANDLING: &str = "vehiclehandling";
/// What starts a class sheet's name (`vehicles_cars_coupe`).
const CLASS: &str = "vehicles_cars_";

/// The model field the boot plugins set in the game's model info when it is 0.
///
/// At +0x36C of the model info (`subaru_boot.cpp` `layout`). Its name is not known: this is its
/// hash in the catalogue's schema (the key at +1068 of a model definition, `0x92FF53C0` in most
/// stock sedans).
pub const STORAGE_LAYOUT: &str = "_0x37B841D6";
/// The sedans' layout the boot plugins set (`kSedanLayout`).
pub const SEDAN: u32 = 0x92FF_53C0;

/// Why a file of the pack does not read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    File(#[from] FileError),
}

type R<T> = Result<T, Error>;

/// A table the pack ships whole beside its cars.
#[doc(hidden)]
#[derive(Debug)]
pub struct Table {
    /// Its path in the pack.
    pub file: PathBuf,
    /// Its file name.
    pub name: String,
    /// The game's table it is, and that table's path as a vicerpf mod names it; `None` for a
    /// table whose rows Autoport does not read.
    pub at: Option<(TableId, String)>,
}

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
///
/// # Errors
/// It does not read.
#[doc(hidden)]
pub fn file(fs: &dyn Files, path: &Path) -> R<bytes::Bytes> {
    Ok(fs.read(path).map_err(error::at(path))?)
}

/// The pack's tables of the component `c`: its folder's `.zmt` files, sorted.
#[doc(hidden)]
pub fn tables(fs: &dyn Files, c: &Component) -> Vec<Table> {
    let mut files: Vec<PathBuf> = (files_under(fs, &c.path).into_iter())
        .filter(|f| f.parent() == Some(c.path.as_path()))
        .filter(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case(TABLE)))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|file| {
            let name = name_of(&file);
            let stem = name
                .rsplit_once('.')
                .map_or(name.as_str(), |(s, _)| s)
                .to_ascii_lowercase();
            let at = table_of(&stem);
            Table { file, name, at }
        })
        .collect()
}

/// Car `id` of `c`'s own record (`addon/vm<name>.zmt`).
///
/// # Errors
/// It does not read.
#[doc(hidden)]
pub fn record(fs: &dyn Files, c: &Component, id: &str) -> R<bytes::Bytes> {
    file(fs, &c.path.join(ADDON).join(record_name(id)))
}
