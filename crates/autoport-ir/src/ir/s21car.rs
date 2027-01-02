//! An s21carloader car's `s21car.json`, decoded (`read/formats/s21.rs`): its grafts (new archive
//! entries cloned `like` a stock one) and its parts of the shared lists. FORMATS.md -> "s21carloader
//! car".

use crate::ir::RowSet;
use crate::ir::hzsound::Reference;
use crate::ir::s21::Diff;
use crate::names::PartKind;

/// The resource type of a model (`.zft`).
pub const MODEL_TYPE: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Car {
    pub name: String,
    pub grafts: Vec<Graft>,
    pub parts: Vec<Part>,
    /// The kinds of the parts s21 does not know, as the file spells them: left out.
    pub unknown_parts: Vec<String>,
    pub register: Option<String>,
    /// `S21PTCH1` texture patches (file names).
    pub patches: Vec<String>,
    /// Whether the car goes on the game's car list (`vehiclecontent`): hazey's cars say
    /// `"content": false`, having no sheets of their own there (hazeybuild `main.rs`).
    pub content: bool,
    /// `"live_dials"`: zVipeer's `0-zvipeer-cars.dll` puts the car on the game's list of live
    /// dials (`data/dials`) at start, its donor's row under the car's model key, as a shared graft
    /// of its own; Autoport adds the same row (`write/valet.rs`).
    pub live_dials: bool,
    /// The stock car whose engine sound it takes (`crate::sound`): `"sound"` (hazey's cars, for
    /// `hazeyloader.dll`) or `"audio"` (`LNcarLoader`'s `LNbuild`).
    pub sound: Option<String>,
    /// `"native_sound"`: its own sound in the game's audio (Hazey Car Loader 2.1's `.hzsound`).
    pub native_sound: Option<Reference>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graft {
    pub file: String,
    pub archive: Option<String>,
    pub name: String,
    /// Resource type; absent for an entry that replaces one already in the archive.
    pub ty: Option<u32>,
    pub like: Option<String>,
    pub path: String,
    /// For an `S21DIFF1` file: the entry it changes, when not the one in `like`.
    pub from: Option<String>,
    pub from_archive: Option<String>,
    /// Bytes of a resource's virtual block (0: not a resource).
    pub virt: u64,
    /// Names (64-bit keys, hex) of textures the entry needs besides its donor's.
    pub needs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kind: PartKind,
    pub path: String,
}

/// What a graft with no `like` makes: a car's go with the shared tables; a loader's shared grafts
/// are stock entries replaced by loose files of their names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Tables,
    Loose,
}

impl Over {
    /// Whether the car's new entries, built `self`, take graft `g`: with [`Over::Tables`] those
    /// made like another entry, with [`Over::Loose`] those replacing their own.
    #[must_use]
    pub fn takes(self, g: &Graft) -> bool {
        g.like.is_some() == (self == Self::Tables)
    }
}

/// The file a graft names, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraftFile {
    /// The entry's bytes.
    Bytes(Vec<u8>),
    /// An `S21DIFF1` over the game's entry the graft is made from.
    Diff(Diff),
}

/// An entry a car replaces whole (a graft with no `like`), with the rows its file decodes to: an
/// `S21DIFF1` over another entry than the one it replaces is made whole from that entry once the
/// game is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Whole {
    pub graft: Graft,
    pub rows: RowSet,
}

/// A model's levels of detail, after its name.
const LODS: [&str; 3] = ["_hi", "_mid", "_lo"];

impl Car {
    /// The stock car its new models are made like: the first model graft whose `like` is a stock
    /// model's key, without its level of detail (`jugular_hi` -> `jugular`).
    #[must_use]
    pub fn like_donor(&self) -> Option<String> {
        (self.grafts.iter())
            .filter(|g| g.ty == Some(MODEL_TYPE))
            .find_map(|g| {
                let like = g.like.as_deref()?;
                let key = crate::text::hex64(like)?;
                let name = crate::game::stock::resource_name(key, [])?;
                let base = LODS.iter().find_map(|l| name.strip_suffix(l));
                Some(base.unwrap_or(&name).to_owned())
            })
    }
}
