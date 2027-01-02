//! A sound pack's byte ranges of `audio.rpf` that fall in the game's [`ENTRY`], read as changes in
//! place to it ([`Sounds`]), so the merged file served whole ([`autoport_write::write::audio`]) keeps them.
//!
//! vise-vfs serves ranges of the archive, but the game opens the file by its path, which the
//! merged file takes over: ranges in the entry's stored bytes would no longer be read. So each
//! car's ranges there are laid over the archive's stored bytes and the entry is read as the game
//! reads it (decompressed and decrypted, [`Archives::read_patched`]); what that changes in the
//! game's file goes on the car ([`Car::audio`]), merged in load order with the other packs'
//! changes. Its ranges elsewhere in `audio.rpf` are served as they are. FORMATS.md -> "Sound
//! banks".

use std::fmt;
use std::path::Path;

use vicerpf_core::rpf::Entry;

use autoport_ir::audio::{self, ARCHIVE, ENTRY, FILE, Settings};
use autoport_ir::cache::Cache;
use autoport_ir::files::Host;
use autoport_ir::game::{self, Archives, Hit, OpenError, Patches};
use autoport_ir::hash::name_hash;
use autoport_ir::ir::audio::Sounds;
use autoport_ir::ir::{Car, Range};
use autoport_read::read::audio::{Pair, Unread, diff};
use autoport_write::write::apply;

/// The game folder and the cache, for the ranges' checks against the game's bytes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Game<'a> {
    pub(super) dir: &'a Path,
    pub(super) cache: Cache<'a>,
}

/// Lines for the log of what [`fold`] did, to say when the merged file is served.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Folded {
    /// The cars whose ranges went into the file, and what they change.
    pub(super) laid: Vec<String>,
    /// The cars whose ranges of `audio.rpf` the whole file may hide, and why.
    pub(super) hidden: Vec<String>,
}

/// Why a car's ranges in the file are not read as changes to it.
#[derive(Debug)]
enum Unfolded {
    Open(OpenError),
    /// The ranges do not check against the game's bytes.
    Ranges(apply::Error),
    Game(game::Error),
    /// The range at this offset of `audio.rpf` runs over the file's start or end.
    Across(u64),
    /// A range that serves a decoded resource, not stored bytes.
    Decoded(u64),
    Settings(audio::Error),
    Unread(Unread),
}

impl fmt::Display for Unfolded {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e) => write!(f, "{e}"),
            Self::Ranges(e) => write!(f, "{e}"),
            Self::Game(e) => write!(f, "{e}"),
            Self::Across(at) => write!(f, "its range at 0x{at:x} runs over the file's bounds"),
            Self::Decoded(at) => write!(f, "its range at 0x{at:x} is a decoded resource"),
            Self::Settings(e) => write!(f, "the file with its ranges does not read: {e}"),
            Self::Unread(e) => write!(f, "{e}"),
        }
    }
}

/// The file's name in the log.
const SHOWN: &str = "game_common.dat581.rel";

/// Reads each of `cars`' ranges of `audio.rpf` that fall in the game's [`ENTRY`] (`stock`, read
/// from `game`) as changes in place, and adds them to the car's [`Car::audio`]. Lines for the log.
pub(super) fn fold(host: &dyn Host, cars: &mut [Car], stock: &Settings, game: Game<'_>) -> Folded {
    let mut out = Folded::default();
    let mut archives: Option<Result<Archives, OpenError>> = None;
    for car in cars.iter_mut() {
        let raw: Vec<&Range> = (car.raw.iter())
            .filter(|r| r.file.eq_ignore_ascii_case(ARCHIVE))
            .collect();
        if raw.is_empty() {
            continue;
        }
        let label = car.from.name();
        let read = match archives.get_or_insert_with(|| Archives::open(host, game.dir)) {
            Ok(t) => changes(host, t, &raw, stock, game),
            Err(e) => Err(Unfolded::Open(e.clone())),
        };
        match read {
            Ok(None) => {}
            Ok(Some(f)) => {
                out.laid.push(f.line(&label));
                let sounds = car.audio.get_or_insert_with(Sounds::default);
                sounds.edits.extend(f.sounds.edits);
            }
            Err(e) => out.hidden.push(format!(
                "{label}: its byte ranges of {ARCHIVE} in {FILE} not laid into the merged one, which hides them; {e}"
            )),
        }
    }
    out
}

/// One car's ranges in the file, as changes.
#[derive(Debug)]
struct Found {
    ranges: usize,
    sounds: Sounds,
}

impl Found {
    fn line(&self, label: &str) -> String {
        let changes: Vec<String> = (self.sounds.edits.iter())
            .map(|e| format!("{:08x} +0x{:x} ({} byte(s))", e.object, e.at, e.bytes.len()))
            .collect();
        format!(
            "{label}: {} byte range(s) of {ARCHIVE} laid into {SHOWN}; changes object(s) {}",
            self.ranges,
            changes.join(", ")
        )
    }
}

/// What `raw` (one car's ranges of `audio.rpf`) changes in the game's file `stock`; `None` when
/// no range falls in it.
fn changes(
    host: &dyn Host,
    t: &mut Archives,
    raw: &[&Range],
    stock: &Settings,
    game: Game<'_>,
) -> Result<Option<Found>, Unfolded> {
    if let Some(r) = (raw.iter()).find(|r| !r.raw && hit_in(t, r.offset).is_some()) {
        return Err(Unfolded::Decoded(r.offset));
    }
    let stored = raw.iter().copied().filter(|r| r.raw);
    let prepared = apply::prepare(host, stored, game.dir, game.cache).map_err(Unfolded::Ranges)?;
    let mut found = None;
    let mut patches: Patches = Vec::new();
    for s in prepared.serve {
        let len = u64::try_from(s.bytes.len()).unwrap_or(u64::MAX);
        let last = s.offset.saturating_add(len).saturating_sub(1);
        match (hit_in(t, s.offset), hit_in(t, last)) {
            (None, None) => continue,
            (Some(at), Some(_)) => found = Some(at),
            _ => return Err(Unfolded::Across(s.offset)),
        }
        patches.push((s.offset, s.bytes.to_vec()));
    }
    let Some((archive, entry)) = found else {
        return Ok(None);
    };
    let ranges = patches.len();
    let bytes = (t.read_patched(archive, &entry, patches)).map_err(Unfolded::Game)?;
    let pack = audio::read(&bytes).map_err(Unfolded::Settings)?;
    let sounds = diff(Pair { stock, pack: &pack }).map_err(Unfolded::Unread)?;
    Ok((!sounds.is_empty()).then_some(Found { ranges, sounds }))
}

/// The archive and entry of `audio.rpf`'s byte `at`, when that entry is the game's [`ENTRY`].
fn hit_in(t: &mut Archives, at: u64) -> Option<(usize, Entry)> {
    match t.hit(ARCHIVE, at) {
        Ok(Hit::Entry { archive, entry, .. }) if entry.name == name_hash(ENTRY) => {
            Some((archive, entry))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
