//! What an s21 car's Valet `valet.ini` asks, decoded (`read/formats/valet.rs`); `write/valet.rs`
//! puts it in the game's tables. FORMATS.md -> "Valet (`valet.ini`)".

use std::collections::BTreeSet;

use crate::ir::glow::Glow;

/// The file, in the car's folder; Valet's own lamp and glow files beside it.
pub const FILE: &str = "valet.ini";
pub const LIGHTS: &str = "valet_lights.txt";
pub const GLOW: &str = "valet_glow.txt";
/// The section and key of the car's 64-bit name code, `[car] code`.
pub const CAR: &str = "car";
pub const CODE: &str = "code";
/// `valet_glow.txt`'s lines: `bar <lamp code, hex> <first point> <how many>` and
/// `point <x> <y> <z> <how far along the bar>`, each from the line's start.
pub const BAR: &str = "bar";
/// A whole share of a dent: as the game has it.
pub const WHOLE: f32 = 1.0;

/// Why a `valet.ini`, or its `valet_glow.txt`, asks nothing of Valet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// No `[car] code`: Valet leaves the car alone.
    #[error("{FILE}: no [{CAR}] {CODE}, left alone", FILE = FILE, CAR = CAR, CODE = CODE)]
    NoCode,
    /// `valet_glow.txt` names no lamp (no `bar` line): Valet adds no points.
    #[error("{GLOW}: no points of light added; it has no {BAR} line", GLOW = GLOW, BAR = BAR)]
    NoBars,
    /// A bar of `valet_glow.txt` names points past its last: Valet adds none.
    #[error("{GLOW}: no points of light added; {BAR} {lamp:08x} names points it does not have", GLOW = GLOW, BAR = BAR)]
    PastPoints { lamp: u32 },
}

/// A catalogue item of the car's own: `[item]`, or a mod shop part's (`[part<n>]`).
///
/// Valet copies the stock item `copy`'s rows under `code`, naming `kit` in place of the kit or part
/// `copy` names, and the price, unlock and award rows of `prices` (of `copy` when none is given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its section, as `item` or `part3`.
    pub section: String,
    /// Its internal name; its code is the hash of it.
    pub id: String,
    pub code: u32,
    /// The stock item it is a copy of.
    pub copy: u32,
    /// `[item]` `prices`: the item whose prices it gets; none: `copy`'s.
    pub prices: Option<u32>,
    /// `[item]` `kit`, `[part<n>]` `part`: the kit or part it names.
    pub kit: u32,
    /// What is wrong with it, when Valet would not add it.
    pub fault: Option<&'static str>,
}

/// A section that asks Valet for something, with no values Autoport takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ask {
    /// `[gauges] on`, with a donor: needles on the dials.
    Gauges,
    /// `[roof] on`: room for more convertibles.
    Roof,
    /// `[spoiler]` with a joint to hang on: a spoiler that moves with the speed.
    Spoiler,
    /// `[dents] print`: dents scaled.
    Dents,
    /// `[keep] print` with joints: parts that stay on.
    Keep,
}

/// `[dents]`: the share of a dent that shows at the front and rear (`ends`) and at the doors
/// (`middle`), from 0 (none) to 1 (as the game has it), the player's `<car>.ini` over the car's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shares {
    pub ends: f32,
    pub middle: f32,
}

impl Shares {
    /// Whether Valet takes them: each from 0 to 1, one below 1 (`f_read_car`, `f_dents`).
    #[must_use]
    pub fn taken(self) -> bool {
        let share = 0.0..=WHOLE;
        share.contains(&self.ends)
            && share.contains(&self.middle)
            && (self.ends < WHOLE || self.middle < WHOLE)
    }
}

/// What a `valet.ini` asks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Valet {
    /// The car's 64-bit name code, and its donor's.
    pub code: u64,
    pub donor: u64,
    /// `[sound] like`: a game car's engine sound, by name.
    pub sound: Option<String>,
    pub asks: BTreeSet<Ask>,
    pub item: Option<Item>,
    pub parts: Vec<Item>,
    /// `[names]`: texts by their label's 32-bit name.
    pub texts: Vec<(u32, String)>,
    /// `[dents]` `ends` and `middle`, with [`Ask::Dents`].
    pub dents: Option<Shares>,
    /// `[keep]` `joints`: the model's joint numbers whose parts stay on, with [`Ask::Keep`].
    pub joints: Vec<i64>,
}

impl Valet {
    /// Whether it asks for `what`.
    #[must_use]
    pub fn wants(&self, what: Ask) -> bool {
        self.asks.contains(&what)
    }
}

/// A `valet.ini` read, and Valet's `valet_glow.txt` beside it, decoded for the car's code, when it
/// is there.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub valet: Valet,
    pub glow: Option<Result<Glow, Error>>,
}
