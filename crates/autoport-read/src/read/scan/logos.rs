//! Real Car Logos' `logos.pak` (`LOGOPAK1`, `read/formats/logos.rs`): one component.
//!
//! Built from the game at start (`load/logos.rs`). Its installer (`logos-installer.exe`) and
//! loader (`carswap.dll`) are set aside as the pack's other programs are.

use std::path::Path;
use std::sync::Arc;

use super::names::folder_label;
use crate::model::{Component, Pack, PackError, Support};
use crate::read::formats::logos::{self, HEAD_AT};
use autoport_ir::files::Files;
use autoport_ir::ir::Format;
use autoport_ir::ir::logos::{LogoPak, MAGIC};

/// Why the component waits until start.
const BUILT: &str = "its changed entries and pictures are made from the game at start";

/// Whether `f` is a `logos.pak`: a file that starts with [`MAGIC`].
pub(super) fn is_pak(fs: &dyn Files, f: &Path) -> bool {
    super::walk::sniff_magic(fs, f, MAGIC)
}

/// The `logos.pak` `f` as a component of `pack`, or an error of the pack when it does not read.
pub(super) fn read(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let first = fs.read_at(f, 0, MAGIC.len() + size_of::<u64>());
    let head = first
        .map_err(|e| PackError::unread(f, e))
        .and_then(|b| logos::head_len(&b).map_err(|e| PackError::unread(f, e)))
        .and_then(|n| {
            let n = usize::try_from(n).unwrap_or(usize::MAX);
            fs.read_at(f, HEAD_AT, n)
                .map_err(|e| PackError::unread(f, e))
        })
        .and_then(|h| logos::read(&h, f).map_err(|e| PackError::unread(f, e)));
    match head {
        Ok(p) => pack.components.push(component(pack, f, p)),
        Err(e) => pack.errors.push(e),
    }
}

fn component(pack: &Pack, f: &Path, p: LogoPak) -> Component {
    let mut c = Component::new(Format::LogoPak, f.to_path_buf(), folder_label(pack, f));
    let places: usize = p.pictures.iter().map(|x| x.places.len()).sum();
    c.notes.push(format!(
        "{} stock entries changed (models, sheets, text tables) and {places} pictures of {} texture pools",
        p.entries.len(),
        p.pictures.len()
    ));
    c.support = Support::Planned(BUILT);
    c.logos = Some(Arc::new(p));
    c
}
