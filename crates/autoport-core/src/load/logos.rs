//! Real Car Logos' `logos.pak` (`ir::logos`) built at start from the player's game.
//!
//! As its installer builds its patches (`write/logos.rs`), into `cache/rebuilt/<key>/`:
//! - its changed entries: files staged as the component's own (`built`), which vise-vfs streams in
//!   place of the game's
//! - its changed shared tables and labels: a vicerpf mod of the tables and of the `global` text
//!   tables (`.tables/`), a component of its own, put in the game's tables with the car copies'
//!   (`copies.rs`)
//! - its pictures: byte ranges of the texture pools (`.pictures`), a component of its own, made into
//!   `.dgtex` files as other ranges of the pools are (`rebuild_ranges`)
//!
//! The streamed entries are made once for the same pak and game (their stamp); the tables and
//! pictures at each start. `FORMATS.md`, "LOGOPAK1".

use std::path::{Path, PathBuf};

use autoport_ir::cache::from_game::STAMP;
use autoport_ir::cache::{Cache, Kept};
use autoport_ir::error::FileError;
use autoport_ir::files::{self, Host, Op};
use autoport_ir::ir::Format;
use autoport_ir::ir::logos::LogoPak;
use autoport_read::model::{Component, Pack, Support};
use autoport_read::read::copies::inputs;
use autoport_read::read::from_game::fresh;
use autoport_write::write::carcopy::{self, Game};
use autoport_write::write::logos::{self as write, Made};

/// Where the tables and the pictures' bytes go in the component's folder: hidden, so not staged
/// as its own files.
const TABLES: &str = ".tables";
const PICTURES: &str = ".pictures";
/// The most lines said of entries left out; the rest are counted.
const MAX_SAID: usize = 20;
/// Why the tables' component waits: the copies put them in the game's tables.
const TABLED: &str = "the tables and names it changes, put in the game's with the new cars'";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Game(#[from] carcopy::Error),
    #[error("{0}")]
    File(#[from] FileError),
    /// The game was not opened.
    #[error("the game is not open")]
    NoGame,
}

/// Builds each waiting `logos.pak` of `packs` from the game in `game_dir`: it becomes ready with
/// its files, or refused with the reason, and its labels and pictures components of their own.
/// Lines for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut log = Vec::new();
    let mut game: Option<Game> = None;
    for pack in packs.iter_mut() {
        let mut added = Vec::new();
        for c in &mut pack.components {
            let Some(pak) = c.logos.clone() else { continue };
            if !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let out = cache.keyed(Kept::Rebuilt, &c.path.to_string_lossy());
            let what = format!("{} / {}", pack.id, c.label);
            match made(host, (c, &pak), (game_dir, &out), &mut game) {
                Ok(m) => {
                    log.push(format!("{what}: {}", m.said));
                    log.extend(m.left.into_iter().map(|l| format!("{what}: {l}")));
                    c.support = Support::Ready;
                    c.built = Some(out);
                    added.extend(m.components);
                }
                Err(e) => {
                    log.push(format!("{what}: not built: {e}"));
                    c.support = Support::Refused(e.into());
                }
            }
        }
        pack.components.extend(added);
    }
    log
}

/// What one `logos.pak` built: a line for the log, its lines of what is left out, and its labels'
/// and pictures' components.
#[derive(Debug, Default)]
struct Built {
    said: String,
    left: Vec<String>,
    components: Vec<Component>,
}

/// The game, opened once for all paks.
fn opened<'g>(
    host: &dyn Host,
    game_dir: &Path,
    game: &'g mut Option<Game>,
) -> Result<&'g mut Game, Error> {
    if game.is_none() {
        *game = Some(Game::open(host, game_dir)?);
    }
    game.as_mut().ok_or(Error::NoGame)
}

/// The pak `pak` of component `c` built into `out`.
fn made(
    host: &dyn Host,
    (c, pak): (&Component, &LogoPak),
    (game_dir, out): (&Path, &Path),
    game: &mut Option<Game>,
) -> Result<Built, Error> {
    let stamp = inputs(host, c, game_dir);
    let mut b = Built::default();
    let mut labels = Vec::new();
    if fresh(host, out, &stamp) {
        b.said = "its changed entries made earlier".to_owned();
        // the tables again: they go in the game's tables, not in its files
        let tables = pak.entries.iter().filter(|e| write::in_tables(&e.path));
        for e in tables {
            let g = opened(host, game_dir, game)?;
            if let Ok(Made::Table { path, bytes }) = write::entry(host, g, e) {
                labels.push((path, bytes));
            }
        }
    } else {
        let dir = out.to_path_buf();
        files::apply(host, out, vec![Op::Remove(dir.clone()), Op::Dir(dir)])?;
        let g = opened(host, game_dir, game)?;
        let (n, left) = entries(host, g, pak, out, &mut labels)?;
        b.said = format!(
            "{n} of {} changed entries made from the game",
            pak.entries.len()
        );
        b.left = left;
        files::write(host, &out.join(STAMP), stamp)?;
    }
    b.components.extend(tabled(host, c, out, &labels)?);
    b.components
        .extend(pictures(host, c, pak, (game_dir, out), &mut b.left)?);
    Ok(b)
}

/// Each changed entry of `pak` made into `out` (the tables and labels into `labels`, by their path
/// in a vicerpf mod): how many, and lines of those left out.
fn entries(
    host: &dyn Host,
    game: &mut Game,
    pak: &LogoPak,
    out: &Path,
    labels: &mut Vec<(String, Vec<u8>)>,
) -> Result<(usize, Vec<String>), Error> {
    let (mut n, mut left, mut more) = (0, Vec::new(), 0);
    for e in &pak.entries {
        match write::entry(host, game, e) {
            Ok(Made::Stream { name, bytes }) => {
                files::write(host, &out.join(name), bytes)?;
                n += 1;
            }
            Ok(Made::Table { path, bytes }) => {
                labels.push((path, bytes));
                n += 1;
            }
            Err(why) if left.len() < MAX_SAID => {
                left.push(format!("{}: {}: left out; {why}", e.patch, e.path));
            }
            Err(_) => more += 1,
        }
    }
    if more > 0 {
        left.push(format!("{more} more changed entries left out"));
    }
    Ok((n, left))
}

/// The tables' component: a vicerpf mod of the tables and text tables in `out`'s [`TABLES`], when
/// the pak changes any.
fn tabled(
    host: &dyn Host,
    c: &Component,
    out: &Path,
    labels: &[(String, Vec<u8>)],
) -> Result<Option<Component>, Error> {
    let dir = out.join(TABLES);
    files::apply(host, &dir, vec![Op::Remove(dir.clone())])?;
    if labels.is_empty() {
        return Ok(None);
    }
    for (path, bytes) in labels {
        files::write(host, &dir.join(path), bytes.clone())?;
    }
    let mut l = Component::new(Format::Vicerpf, dir, format!("{} tables", c.label));
    let paths: Vec<&str> = labels.iter().map(|(p, _)| p.as_str()).collect();
    l.notes
        .push(format!("tables and names it changes: {}", paths.join(", ")));
    l.support = Support::Planned(TABLED);
    Ok(Some(l))
}

/// The pictures' component: byte ranges of the pools, their bytes in `out`'s [`PICTURES`].
fn pictures(
    host: &dyn Host,
    c: &Component,
    pak: &LogoPak,
    (game_dir, out): (&Path, &Path),
    left: &mut Vec<String>,
) -> Result<Option<Component>, Error> {
    if pak.pictures.is_empty() {
        return Ok(None);
    }
    let dir = out.join(PICTURES);
    let (mut ranges, mut said) = (Vec::new(), Vec::new());
    for (i, p) in pak.pictures.iter().enumerate() {
        let data: PathBuf = dir.join(i.to_string());
        match write::pictures(host, &game_dir.join(&p.file), p, &data) {
            Ok((bytes, r, skipped)) => {
                files::write(host, &data, bytes)?;
                if skipped > 0 {
                    left.push(format!(
                        "{}: {skipped} of {} pictures left out; the game's bytes there are not those it was made for",
                        p.patch,
                        p.places.len()
                    ));
                }
                said.push(format!("{} of {}", r.len(), p.file));
                ranges.extend(r);
            }
            Err(why) => left.push(format!("{}: left out; {why}", p.patch)),
        }
    }
    let mut t = Component::new(Format::LogoPak, dir, format!("{} pictures", c.label));
    t.notes.push(format!(
        "pictures replaced where they stand: {}",
        said.join(", ")
    ));
    t.ranges = ranges;
    Ok(Some(t))
}
