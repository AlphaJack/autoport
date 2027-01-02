//! The game entries an s21 car's own sound in the game's audio was made over, checked.
//!
//! Hazey Car Loader 2.1's `native_sound` ([`autoport_ir::ir::hzsound`]) is checked as hazey's
//! builder checks it: by length and FNV-1a, so a car made for another game version is refused.
//! FORMATS.md -> "Own sound in the game's audio (hazey's `.hzsound`)".

use autoport_ir::audio::{ARCHIVE, ENTRY};
use autoport_ir::game::{self, Archives};
use autoport_ir::hash::name_hash;
use autoport_ir::ir::hzsound::{RECORDS, Reference, Sound, Stock};
use autoport_ir::names::S21Key;
use autoport_ir::text::hex64;

/// Why a sound is not for the game.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `native_sound`'s `archive` or `bank` is not a hex key.
    #[error("native_sound's {key} {value:?} is not a hex key")]
    Key { key: S21Key, value: String },
    /// A game entry the sound is made over does not read.
    #[error("{entry}: {source}")]
    Game { entry: String, source: game::Error },
    /// A game entry is not the one the sound was made over.
    #[error(
        "made for another game version: the game's {entry} is {} bytes, FNV-1a {:016x}; the sound was made over {} bytes, {:016x}",
        .game.len, .game.fnv, .made.len, .made.fnv
    )]
    Version {
        entry: String,
        game: Stock,
        made: Stock,
    },
}

/// Where a game entry is in `audio.rpf`: by its key, in the file or any archive in it; or in the
/// nested archive `archive`.
#[derive(Debug, Clone, Copy)]
enum Where {
    Anywhere(u64),
    In { archive: u64, key: u64 },
}

/// A game entry a sound is made over: its name, where it is, and what it must be.
struct Made {
    entry: String,
    at: Where,
    want: Stock,
}

/// Checks that the game's entries in `t` are those sound `s` (named by `r`) was made over: its
/// objects', its records' and its bank's. The bank's name, `audio.rpf/<archive>/<bank>`.
///
/// # Errors
/// A key of `r` is not hex, an entry does not read, or one is not the one the sound was made
/// over ([`Error`]).
pub fn check(t: &mut Archives, r: &Reference, s: &Sound) -> Result<String, Error> {
    let archive = key(S21Key::Archive, &r.archive)?;
    let bank = key(S21Key::Bank, &r.bank)?;
    let shown = format!("{ARCHIVE}/{archive:016x}/{bank:016x}");
    let made = [
        Made {
            entry: format!("{ARCHIVE}/{ENTRY}"),
            at: Where::Anywhere(name_hash(ENTRY)),
            want: s.objects.stock,
        },
        Made {
            entry: format!("{ARCHIVE}/{RECORDS}"),
            at: Where::Anywhere(name_hash(RECORDS)),
            want: s.records.stock,
        },
        Made {
            entry: shown.clone(),
            at: Where::In { archive, key: bank },
            want: s.bank.stock,
        },
    ];
    for m in made {
        let got = stock(t, m.at).map_err(|source| Error::Game {
            entry: m.entry.clone(),
            source,
        })?;
        if got != m.want {
            return Err(Error::Version {
                entry: m.entry,
                game: got,
                made: m.want,
            });
        }
    }
    Ok(shown)
}

/// `native_sound`'s `value` of `key`, as a key.
fn key(key: S21Key, value: &str) -> Result<u64, Error> {
    hex64(value).ok_or_else(|| Error::Key {
        key,
        value: value.to_owned(),
    })
}

/// The length and FNV-1a of the game's entry `at`.
fn stock(t: &mut Archives, at: Where) -> Result<Stock, game::Error> {
    let (a, e) = match at {
        Where::Anywhere(key) => t.find(ARCHIVE, key)?,
        Where::In { archive, key } => {
            let nested = format!("/{archive:016x}");
            let all = t.entries(ARCHIVE)?;
            let mut hits: Vec<_> = (all.into_iter())
                .filter(|(a, e)| e.name == key && t.label(*a).ends_with(&nested))
                .collect();
            if hits.len() != 1 {
                return Err(game::Error::Entries {
                    file: format!("{ARCHIVE}{nested}"),
                    count: hits.len(),
                    key,
                });
            }
            hits.remove(0)
        }
    };
    let bytes = t.read_entry(a, &e)?;
    Ok(Stock::of(&bytes))
}
