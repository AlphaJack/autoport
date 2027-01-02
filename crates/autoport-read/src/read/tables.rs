//! The game's tables, found by where their bytes are: a raw range of a pack that falls in one is
//! shared by every car that changes it (`load::mark_tables`).

use std::path::Path;

use autoport_ir::files::Files;
use autoport_ir::game::{Archives, Hit, OpenError, TABLE};
use autoport_ir::ir::Range;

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

    /// Whether the raw range `r` falls in a table of the game ([`autoport_ir::ir::Range::table`]).
    #[doc(hidden)]
    pub fn hold(&mut self, r: &Range) -> bool {
        matches!(
            self.0.hit(&r.file, r.offset),
            Ok(Hit::Entry { entry, start, .. })
                if entry.ty == Some(TABLE) && r.end() <= start + entry.stored
        )
    }
}
