//! Hazey Car Loader 2.1's own car sound in the game's audio: checked, and left out.
//!
//! `s21car.json`'s `native_sound`, a `.hzsound` file, is checked against the game it was made for
//! (`read/native_sound.rs`). FORMATS.md -> "Own sound in the game's audio (hazey's `.hzsound`)".
//!
//! Its three changes go together: the sound objects and records play recordings that only its
//! change of a sound bank adds. vise-vfs serves the objects and the records (the whole files, by
//! the paths the game opens them by), but not the bank: the bank grows, so byte ranges cannot hold
//! it, and `audio.rpf`'s entries have no type for a loose file to replace them by. Without the bank
//! the car would sound of recordings the game does not have, so none of it is served and the car
//! keeps its donor's engine sound, as hazey's builder does when the sound does not fit.

use autoport_ir::ir::hzsound::{OFF, Reference};
use autoport_read::read::native_sound::check;
use autoport_read::read::s21cars::Native;
use autoport_write::write::carcopy::Game;

/// The line for the log on car `car`'s own sound in the game's audio (`native`).
#[must_use]
pub fn line(game: &mut Game, car: &str, native: &(Reference, Native)) -> String {
    let (r, n) = native;
    let what = format!("{car}: own sound in the game's audio ({})", r.path);
    match n {
        Native::Off => format!("{what}: switched off ({OFF}); its donor's engine sound plays"),
        Native::Unread(e) => format!("{what}: left out; {e}"),
        Native::Read(s) => match check(game.archives_mut(), r, s) {
            Err(e) => format!("{what}: refused; {e}"),
            Ok(bank) => format!(
                "{what}: left out; vise-vfs cannot serve its change of the sound bank {bank} \
                 ({} -> {} bytes), and without it its {} sound object(s) and {} sound record(s) \
                 would play recordings the game does not have; its donor's engine sound plays",
                s.bank.stock.len,
                s.bank.size,
                s.objects.short.len(),
                s.records.short.len(),
            ),
        },
    }
}

#[cfg(test)]
mod tests;
