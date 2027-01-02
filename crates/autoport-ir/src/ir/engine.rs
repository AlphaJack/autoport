//! A car's own engine sound: recorded RPM loops and effects, which a script of the VISE package plays
//! with VISE's audio library (`write/engine_sound.rs`), with VISE alone.
//!
//! Readers fill it where a pack ships a hazey sound pack (`SOUND/`, Hazey Car Loader 2.0,
//! `read/scan/hazey_sound.rs`). It is a node of the car IR, beside [`super::Car::sound`], which only
//! names a stock car whose sound a new car takes.

use crate::ir::Asset;
use crate::names::HazeyClip;

/// The RPM loops, from idle up, as `vise.audio.engine_bind` takes them.
pub const LOOPS: [HazeyClip; 4] = [
    HazeyClip::Idle,
    HazeyClip::Low,
    HazeyClip::Mid,
    HazeyClip::High,
];
/// The gear shift sounds: up (`dsg`) and down, two of each, which alternate.
pub const SHIFTS: [HazeyClip; 4] = [
    HazeyClip::Dsg1,
    HazeyClip::Dsg2,
    HazeyClip::Down1,
    HazeyClip::Down2,
];
/// The effects: pops and a turbo sigh when the throttle lifts after a pull, a start on entering.
pub const EFFECTS: [HazeyClip; 5] = [
    HazeyClip::Pop1,
    HazeyClip::Pop2,
    HazeyClip::Pop3,
    HazeyClip::Turbo,
    HazeyClip::Start,
];

/// A car's own engine sound, for the vehicles of one model.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineSound {
    /// The model's 64-bit name code, as `ENTITY::GET_ENTITY_MODEL` gives it.
    pub model: u64,
    /// The loops of [`LOOPS`], in that order, each with the RPM it plays at as recorded.
    pub loops: Vec<(Clip, u32)>,
    /// The RPM at which the highest loop is heard at its own pitch and above which it rises.
    pub ref_rpm: u32,
    /// Its loudness, over 0 and at most 1.
    pub volume: f32,
    /// Those of [`SHIFTS`] the pack has.
    pub shifts: Vec<Clip>,
    /// Those of [`EFFECTS`] the pack has.
    pub effects: Vec<Clip>,
}

/// One sound file of a pack: which it is, and where its bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub clip: HazeyClip,
    pub asset: Asset,
}
