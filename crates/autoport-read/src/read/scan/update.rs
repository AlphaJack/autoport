//! A Vehicle Forge package update (the Lamborghini Revuelto's C69): its `payload/` folder is a
//! package (`rvr-package.ini` and `addon/`), read as a car like any ([`super::stream`]), and the
//! `manifest.json` beside it names the package it updates. That car is marked as an update, paired
//! with the package when the packs are loaded (`load/forge_update.rs`). FORMATS.md -> "Vehicle Forge".

use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::model::Component;
use crate::read::forge::update;
use autoport_ir::files::Files;

/// Marks the car read from each of `packages` among `components` whose folder has an update's
/// manifest beside it, for the same car. A `manifest.json` that is no update's (C41's own, another
/// format's) is left alone.
pub(super) fn mark(fs: &dyn Files, components: &mut [Component], packages: &BTreeSet<PathBuf>) {
    for dir in packages {
        let Some(top) = dir.parent() else {
            continue;
        };
        let Ok(text) = fs.read_string(&top.join(update::FILE)) else {
            continue;
        };
        let Ok(u) = update::read(&text, top) else {
            continue;
        };
        let car = (components.iter_mut()).find(|c| {
            c.path.starts_with(dir) && c.copy.as_ref().is_some_and(|copy| copy.name == u.model)
        });
        if let Some(c) = car {
            c.notes.push(format!(
                "an update of the {} package, which {} names by its files' SHA-256: its models go over that package's car",
                u.model,
                update::FILE
            ));
            c.update = Some(u);
        }
    }
}
