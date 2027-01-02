//! The game's tables and what of a car each entry holds, found by where a range's bytes are.
//!
//! A raw range of a pack that falls in a table is shared by every car that changes it, and a range
//! tells what of its car it changes by the entry it falls in (`load::mark_tables`).

use std::path::Path;

use vicerpf_core::rpf::Entry;

use autoport_ir::files::Files;
use autoport_ir::game::{Archives, Hit, OpenError, TABLE};
use autoport_ir::hash::name_hash;
use autoport_ir::ir::parts::SHARED;
use autoport_ir::ir::{Aspect, Aspects, Range, lamps};

/// Types of the entries of a car's models and their textures.
const MODELS: [&str; 6] = ["zft", "ztd", "zdr", "zdd", "zbft", "dgtex"];
/// Tables by the name the game hashes for their entry, and what of a car their rows are. Every
/// language archive holds a text table named `global`.
const NAMED: [(&str, Aspect); 4] = [
    ("data/vehiclehandling", Aspect::Handling),
    ("lights_and_vehicleinfo", Aspect::Catalogue),
    ("vehiclecontent", Aspect::Catalogue),
    ("global", Aspect::Labels),
];

/// The game's archives, to look for its tables in.
#[doc(hidden)]
#[derive(Debug)]
pub struct Tables(Archives);

impl Tables {
    /// The game in `game_dir`.
    ///
    /// # Errors
    /// It has no executable, or its archives can't be read.
    #[doc(hidden)]
    pub fn open(fs: &dyn Files, game_dir: &Path) -> Result<Self, OpenError> {
        Archives::open(fs, game_dir).map(Self)
    }

    /// Tells `r` by the entry of the game its bytes fall in: whether a raw range falls in a table
    /// ([`Range::table`]), and what of a car the entry holds ([`Range::aspects`]) when it is one
    /// this knows. A raw range reaching past its entry's bytes tells nothing of it.
    #[doc(hidden)]
    pub fn mark(&mut self, r: &mut Range) {
        let Ok(Hit::Entry { entry, start, .. }) = self.0.hit(&r.file, r.offset) else {
            return;
        };
        let inside = !r.raw || r.end() <= start + entry.stored;
        if r.raw {
            r.table = inside && entry.ty == Some(TABLE);
        }
        if !inside {
            return;
        }
        if let Some(a) = self.holds(&entry) {
            r.aspects = Aspects::of(a);
        }
    }

    /// What of a car entry `e` holds: a table by its key, a model or texture by its type.
    fn holds(&self, e: &Entry) -> Option<Aspect> {
        if let Some(list) = SHARED.iter().find(|l| l.key == e.name) {
            return Some(Aspect::of_table(&list.kind.table()));
        }
        if let Some((_, a)) = NAMED.iter().find(|(n, _)| name_hash(n) == e.name) {
            return Some(*a);
        }
        if e.name == lamps::ENTRY {
            return Some(Aspect::Lamps);
        }
        let ty = e.ty?;
        let ext = self.0.ext(ty)?;
        MODELS.contains(&ext).then_some(Aspect::Models)
    }
}
