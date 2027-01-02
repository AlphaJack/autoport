//! The tables a Czft add-on's installer ships beside the car's folder, found for its writer
//! (`write/czft.rs`).

use std::path::{Path, PathBuf};

use crate::read::scan::CarTxt;
use autoport_ir::files::Files;
use autoport_ir::names::{CZFT_CATALOGUE as CATALOGUE, CZFT_HANDLING as HANDLING};

/// The car's settings in its folder, and the one naming its group.
const CAR_TXT: &str = "car.txt";
const GROUP: &str = "group";

/// The installer's tables next to a car's folder that are read, each when the pack has it.
#[derive(Debug, Default)]
pub struct Tables {
    pub handling: Option<PathBuf>,
    pub catalogue: Option<PathBuf>,
    /// The class file of the car's group (`car.txt` `group=`).
    pub class: Option<PathBuf>,
}

impl Tables {
    #[must_use]
    pub fn paths(&self) -> Vec<PathBuf> {
        (self
            .handling
            .iter()
            .chain(&self.catalogue)
            .chain(&self.class))
        .cloned()
        .collect()
    }
}

/// The installer's tables next to the car's folder `dir`.
#[must_use]
pub fn tables(fs: &dyn Files, dir: &Path) -> Tables {
    let Some(up) = dir.parent() else {
        return Tables::default();
    };
    let there = |p: PathBuf| Some(p).filter(|p| fs.is_file(p));
    let text = fs.read_string(&dir.join(CAR_TXT)).unwrap_or_default();
    let group = CarTxt(&text).get(GROUP);
    Tables {
        handling: there(up.join(HANDLING)),
        catalogue: there(up.join(CATALOGUE)),
        class: group
            .filter(|g| !g.contains(['/', '\\']) && !g.contains(".."))
            .and_then(|g| there(up.join(format!("{}.zmt", g.to_ascii_lowercase())))),
    }
}
