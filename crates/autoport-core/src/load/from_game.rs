//! Builds what a pack only describes, from the player's own game files.
//!
//! A car recipe's tables and stream parts (`installer/car.json`), Valoria's `VRV1` recipes (rebuilt into decoded chunks, then into loose resources as `patches.txt` is) and Czft's `.ctex`
//! textures (converted to vise-textures' `.dgtex` with the game's texture pools). Output is cached
//! until the pack's or the game's files change.

use std::collections::BTreeSet;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::cache::Cache;
use crate::error::FileError;
use crate::files::{Changes, Files, Host, Op};
use crate::game::OpenError;
use crate::game::find_game_file;
use crate::ir::Format;
use crate::ir::ctex;
use crate::model::{Component, Pack, Support};
use crate::read::formats::car_json::{self, Pair, PatchBytes, Piece};
use crate::read::formats::{ctex as read_ctex, dfx2, opensix, patches_txt, vrv1};
use crate::read::scan::Below as _;
use crate::span::Span;
use crate::write::apply::Serve;
use crate::write::rebuild::{RebuildError, Rebuilt};
use crate::{game, game::stock, hash, read::scan, text};
use fixes::Bases;

mod fixes;

#[derive(Debug)]
pub enum Error {
    Recipe(vrv1::Error),
    CarRecipe(car_json::Error),
    /// The car recipe does not read.
    CarRecipeFile(scan::ReadError),
    OpenSix(opensix::Error),
    Dfx2(dfx2::Error),
    /// A car fix with no pack it fixes: the data its edits change (`levels`, ...).
    NotFixed(Vec<String>),
    /// The archive the recipe rebuilds is not in the game folder.
    NotFound(String),
    Archive {
        archive: String,
        source: io::Error,
    },
    Read(io::Error),
    /// The archive ends before a block.
    ArchiveEnd(u64),
    /// A file of the cache can't be read or written.
    Io(io::Error),
    Patches(patches_txt::Error),
    Rebuild(RebuildError),
    NoPools,
    /// A folder or file of the output can't be made.
    File(FileError),
    /// A `.ctex` is larger than any real one.
    TooBig(String),
    /// A `.ctex` can't be read.
    ReadCtex {
        name: String,
        source: io::Error,
    },
    /// A `.ctex` or its conversion fails.
    Ctex {
        name: String,
        error: ctex::Error,
    },
    /// A texture is in none of the game's vehicle pools.
    NotInPools {
        name: String,
        key: u64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Recipe(e) => write!(f, "{e}"),
            Self::CarRecipe(e) => write!(f, "{e}"),
            Self::CarRecipeFile(e) => write!(f, "{e}"),
            Self::OpenSix(e) => write!(f, "{e}"),
            Self::Dfx2(e) => write!(f, "{e}"),
            Self::NotFixed(stems) => {
                let tails: Vec<String> = stems.iter().map(|s| format!("{s}.o6tail")).collect();
                write!(
                    f,
                    "no OpenSix Lite pack with the same entries has the data its edits change ({}); add the pack it fixes",
                    tails.join(", ")
                )
            }
            Self::NotFound(archive) => write!(f, "{archive} not found in the game folder"),
            Self::Archive { archive, source } => write!(f, "{archive}: {source}"),
            Self::Read(e) | Self::Io(e) => write!(f, "{e}"),
            Self::ArchiveEnd(end) => write!(f, "the archive ends before 0x{end:x}"),
            Self::Patches(e) => write!(f, "{e}"),
            Self::Rebuild(e) => write!(f, "{e}"),
            Self::NoPools => write!(f, "no texture pools in the game's {POOLS}"),
            Self::File(e) => write!(f, "{e}"),
            Self::TooBig(name) => write!(f, "{name}: too big"),
            Self::ReadCtex { name, source } => write!(f, "{name}: {source}"),
            Self::Ctex { name, error } => write!(f, "{name}: {error}"),
            Self::NotInPools { name, key } => write!(
                f,
                "{name}: texture {key:016x} is in none of the game's vehicle pools"
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<RebuildError> for Error {
    fn from(e: RebuildError) -> Self {
        Self::Rebuild(e)
    }
}

impl From<FileError> for Error {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

const STAMP: &str = ".inputs";
/// Where Czft's carrier textures are (`ttdb_vehicles_loose_{0,1}_1.ttpf`).
const POOLS: &str = "data/ttdb/vehicles";

/// Sizes and times of `paths`: the same means the same output.
fn stamp(fs: &dyn Files, paths: &[PathBuf]) -> String {
    crate::files::file_stamps(fs, paths)
}

fn fresh(fs: &dyn Files, out: &Path, inputs: &str) -> bool {
    fs.read_string(&out.join(STAMP)).is_ok_and(|s| s == inputs)
}

fn out_dir(cache: Cache<'_>, kind: &str, c: &Component) -> PathBuf {
    let key = hash::name_hash(&c.path.to_string_lossy());
    cache.join(kind).join(format!("{key:016x}"))
}

/// Builds every `VRV1` recipe and converts the `.ctex` of every Czft replacement waiting for them;
/// each becomes ready, or refused with the reason. Lines for the log.
pub fn build(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let (bases, mut log) = fixes::pair(host, packs);
    log.extend(run(
        host,
        packs,
        game_dir,
        cache,
        (Stage::BeforeCars, &bases),
    ));
    log
}

/// Converts the `.ctex` of every Czft folder with no model of its own whose pack has a new car ready.
///
/// The Bugatti's s21 car draws with `carloader/vitello.ctex`. Called once the new cars are built.
/// Lines for the log.
pub fn build_car_textures(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    run(
        host,
        packs,
        game_dir,
        cache,
        (Stage::AfterCars, &Bases::new()),
    )
}

/// When a pass of [`run`] goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// [`build`]: before the new cars are built.
    BeforeCars,
    /// [`build_car_textures`]: once they are.
    AfterCars,
}

/// [`build`] or [`build_car_textures`], by `stage`.
fn run(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
    (stage, bases): (Stage, &Bases),
) -> Vec<String> {
    let cars_built = stage == Stage::AfterCars;
    let recipes = recipe_ids(host, packs);
    let mut log = Vec::new();
    let mut game = None;
    let mut pools: Option<Vec<(String, ctex::Pool)>> = None;
    for pack in packs.iter_mut() {
        let mut added = Vec::new();
        let car_ready =
            (pack.components.iter()).any(|c| !c.adds.is_empty() && c.support == Support::Ready);
        for c in &mut pack.components {
            if !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let waits_for_car = c.replaces.is_empty();
            let done = match c.format {
                Format::Recipe if !cars_built => recipe(host, c, game_dir, cache, &mut game)
                    .map(|n| format!("{n} resources rebuilt from the recipe")),
                Format::CarRecipe if !cars_built => {
                    car_recipe(host, c, game_dir, cache, &mut game, &recipes).map(|(n, parts)| {
                        added.extend(parts);
                        format!("{n} file(s) built from the game's files")
                    })
                }
                Format::OpenSixLite | Format::OpenSixFix if !cars_built => {
                    { redirects(host, c, game_dir, cache, (&mut game, bases)) }.map(|r| {
                        let ranges = match r.ranges {
                            0 => String::new(),
                            n => format!(", {n} byte ranges of tables named by key"),
                        };
                        format!("{} redirected entries rebuilt as files{ranges}", r.files)
                    })
                }
                Format::CzftReplace
                    if waits_for_car == cars_built
                        && (car_ready || !cars_built)
                        && !ctex_files(host, &c.path).is_empty() =>
                {
                    let pools = pools.get_or_insert_with(|| read_pools(host, game_dir));
                    textures(host, c, pools, game_dir, cache).map(|(t, n)| {
                        added.push(t);
                        format!("{n} .ctex texture(s) converted to .dgtex")
                    })
                }
                _ => continue,
            };
            match done {
                Ok(line) => {
                    log.push(format!("{} / {}: {line}", pack.id, c.label));
                    c.support = Support::Ready;
                }
                Err(e) => {
                    log.push(format!("{} / {}: not built: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                }
            }
        }
        pack.components.extend(added);
    }
    log
}

/// The ids of the car recipes of `packs`: a recipe whose other car is among them builds the tables they share.
fn recipe_ids(fs: &dyn Files, packs: &[Pack]) -> BTreeSet<String> {
    (packs.iter())
        .flat_map(|p| &p.components)
        .filter(|c| c.format == Format::CarRecipe)
        .filter_map(|c| scan::car_recipe(fs, &c.path).ok())
        .map(|r| r.id)
        .collect()
}

/// The game, opened at most once for the rebuilds of a start.
type Game = Option<Result<game::Archives, OpenError>>;

/// The folder of a car recipe's output where its stream parts go.
const PARTS_OUT: &str = "parts";

/// The bytes of `pieces` of the game archive `file`, joined as the car recipe's installer joins them.
fn pieces_of(fs: &dyn Files, file: &Path, pieces: &[Piece]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    for p in pieces {
        let bytes = read_at(
            fs,
            file,
            Span {
                at: p.at,
                len: p.len,
            },
        )?;
        car_json::join(*p, &bytes, &mut out).map_err(Error::CarRecipe)?;
    }
    Ok(out)
}

/// Builds a car recipe's tables and stream parts from the game into the cache, then rebuilds the
/// resources its `patches.txt` lists name, as for `patches.txt`; the parts become a ready
/// vise-vfs component. The number of files, and that component.
fn car_recipe(
    host: &dyn Host,
    c: &mut Component,
    game_dir: &Path,
    cache: Cache<'_>,
    game: &mut Game,
    recipes: &BTreeSet<String>,
) -> Result<(usize, Option<Component>), Error> {
    let r = scan::car_recipe(host, &c.path).map_err(Error::CarRecipeFile)?;
    let pair = match &r.other {
        Some(o) if recipes.contains(o) => Pair::WithOther,
        _ => Pair::Alone,
    };
    let archives = Archives { host, game_dir };
    let mut stamped = vec![c.path.clone()];
    for a in (r.tables.iter().map(|t| &t.archive)).chain(r.parts.iter().map(|p| &p.archive)) {
        let file = archives.find(a)?;
        if !stamped.contains(&file) {
            stamped.push(file);
        }
    }
    let out = out_dir(cache, "car-recipes", c);
    let files_out = out.join(car_json::FILES);
    let lists: Vec<&String> = (r.files.iter())
        .filter(|f| last_part(f) == patches_txt::LIST)
        .collect();
    let inputs = format!("{}\n{pair:?}", stamp(host, &stamped));
    if !fresh(host, &out, &inputs) {
        let built = Built {
            recipe: &r,
            path: &c.path,
            out: &out,
            pair,
        };
        build_recipe_files(&archives, &built, &lists, inputs)?;
    }
    c.notes.extend(
        host.read_string(&out.join(LEFT_OUT))?
            .lines()
            .map(str::to_owned),
    );
    let mut ranges = Vec::new();
    for rel in &lists {
        let list = scan::rel_path(&files_out, rel);
        let text = host.read_string(&list)?;
        let dir = list.parent().unwrap_or(&files_out);
        ranges.extend(patches_txt::read(host, dir, &text).map_err(Error::Patches)?);
    }
    c.ranges = ranges;
    let rebuilt = out_dir(cache, "rebuilt", c);
    let rb = crate::write::rebuild::rebuild_patches(
        host,
        (&c.path, &c.ranges),
        game_dir,
        game,
        &rebuilt,
    )?;
    c.notes.extend(rb.skipped);
    for m in stock_models_in(host, &rebuilt) {
        if !c.replaces.contains(&m) {
            c.replaces.push(m);
        }
    }
    c.built = Some(rebuilt);
    let parts_out = out.join(PARTS_OUT);
    let part = (!r.parts.is_empty()).then(|| {
        let mut s = Component::new(Format::ViseStream, parts_out, format!("{} parts", c.label));
        s.replaces = (r.parts.iter())
            .filter_map(|p| Path::new(&p.file).file_stem()?.to_str().map(str::to_owned))
            .collect();
        s.notes
            .push("stream parts built from the game's own and the pack's patches".into());
        s.support = Support::Ready;
        s
    });
    Ok((rb.files + r.parts.len(), part))
}

/// The game folder a car recipe reads its archives from.
struct Archives<'a> {
    host: &'a dyn Host,
    game_dir: &'a Path,
}

impl Archives<'_> {
    fn find(&self, name: &str) -> Result<PathBuf, Error> {
        find_game_file(self.host, self.game_dir, name)
            .ok_or_else(|| Error::NotFound(name.to_owned()))
    }
}

/// A car recipe being built: the recipe, its file, the output folder and whether its other car is loaded.
struct Built<'a> {
    recipe: &'a car_json::Recipe,
    path: &'a Path,
    out: &'a Path,
    pair: Pair,
}

/// Builds a car recipe's tables and parts into `b.out`, with its `patches.txt` lists, what it left
/// out and the stamp of its inputs.
fn build_recipe_files(
    archives: &Archives<'_>,
    b: &Built<'_>,
    lists: &[&String],
    inputs: String,
) -> Result<(), Error> {
    let host = archives.host;
    let files_out = b.out.join(car_json::FILES);
    host.apply(&Changes {
        ops: vec![Op::Remove(b.out.to_path_buf())],
        undo: Vec::new(),
    })?;
    let mut ops = Vec::new();
    let mut left_out = Vec::new();
    let mut gone: Vec<&str> = Vec::new();
    for t in &b.recipe.tables {
        let file = archives.find(&t.archive)?;
        let joined = pieces_of(host, &file, &t.pieces)?;
        match car_json::build_table(t, joined, b.pair) {
            Ok(bytes) => ops.push(Op::Write {
                at: scan::rel_path(&files_out, &t.file),
                bytes: bytes.into(),
            }),
            Err(_) if !t.needed => {
                left_out.push(format!("{}: left out: {}", t.file, t.without));
                gone.push(last_part(&t.file));
            }
            Err(e) => return Err(Error::CarRecipe(e)),
        }
    }
    let patches = b.path.parent().unwrap_or(b.path).join(car_json::PATCHES);
    for p in &b.recipe.parts {
        let file = archives.find(&p.archive)?;
        let stock = pieces_of(host, &file, &p.pieces)?;
        let patch = read_capped(host, &scan::rel_path(&patches, &p.patch))?;
        let built =
            car_json::build_part(p, &stock, PatchBytes(&patch)).map_err(Error::CarRecipe)?;
        ops.push(Op::Write {
            at: b.out.join(PARTS_OUT).join(last_part(&p.file)),
            bytes: built.into(),
        });
    }
    // the lines of a table left out go too, as the installer's loader finds no file for them
    let root = scan::recipe_root(b.path);
    for rel in lists {
        let list = read_capped(host, &scan::rel_path(&root, rel))?;
        let text = String::from_utf8_lossy(&list);
        let kept: Vec<&str> = (text.lines())
            .filter(|l| !gone.iter().any(|g| l.contains(g)))
            .collect();
        ops.push(lines_write(scan::rel_path(&files_out, rel), &kept));
    }
    ops.push(lines_write(b.out.join(LEFT_OUT), &left_out));
    ops.push(Op::Write {
        at: b.out.join(STAMP),
        bytes: inputs.into_bytes().into(),
    });
    host.apply(&Changes {
        ops,
        undo: Vec::new(),
    })?;
    Ok(())
}

/// The last part of `rel`, a path with `/` or `\\` between its parts.
fn last_part(rel: &str) -> &str {
    rel.rsplit(['/', '\\']).next().unwrap_or(rel)
}

/// What a car recipe left out, one line each, in its output.
const LEFT_OUT: &str = ".left-out";

/// A file of a pack read whole, up to [`car_json::MAX_FILE`].
/// Writes `lines` to `at`, one per line.
fn lines_write<S: std::borrow::Borrow<str>>(at: PathBuf, lines: &[S]) -> Op {
    Op::Write {
        at,
        bytes: lines.join("\n").into_bytes().into(),
    }
}

fn read_capped(fs: &dyn Files, f: &Path) -> Result<Vec<u8>, Error> {
    let name = f.to_string_lossy().into_owned();
    if fs.meta(f).map_err(Error::Read)?.len > car_json::MAX_FILE {
        return Err(Error::TooBig(name));
    }
    fs.read(f).map(Vec::from).map_err(Error::Read)
}

fn read_at(fs: &dyn Files, file: &Path, span: Span<u64>) -> Result<Vec<u8>, Error> {
    let Span { at: offset, len } = span;
    let size = fs.meta(file).map_err(Error::Read)?.len;
    if offset.saturating_add(len) > size {
        return Err(Error::ArchiveEnd(offset + len));
    }
    let len = usize::try_from(len).map_err(|_| Error::ArchiveEnd(offset + len))?;
    fs.read_at(file, offset, len)
        .map(Vec::from)
        .map_err(Error::Read)
}

/// Rebuilds a recipe's chunks, then its resources; the number of resources.
fn recipe(
    host: &dyn Host,
    c: &mut Component,
    game_dir: &Path,
    cache: Cache<'_>,
    game: &mut Option<Result<game::Archives, OpenError>>,
) -> Result<usize, Error> {
    let archive = vrv1::read(host, &c.path).map_err(Error::Recipe)?.archive;
    let stock =
        find_game_file(host, game_dir, &archive).ok_or_else(|| Error::NotFound(archive.clone()))?;
    let chunks = out_dir(cache, "recipes", c);
    let inputs = stamp(host, &[c.path.clone(), stock.clone()]);
    if !fresh(host, &chunks, &inputs) {
        host.apply(&Changes {
            ops: vec![Op::Remove(chunks.clone())],
            undo: Vec::new(),
        })?;
        if let Err(source) = host.meta(&stock) {
            return Err(Error::Archive { archive, source });
        }
        vrv1::build(host, &c.path, &mut *host.sink(&chunks), |b| {
            read_at(
                host,
                &stock,
                Span {
                    at: b.at,
                    len: b.stored,
                },
            )
            .map_err(Box::from)
        })
        .map_err(Error::Recipe)?;
        host.apply(&Changes {
            ops: vec![Op::Write {
                at: chunks.join(STAMP),
                bytes: inputs.into_bytes().into(),
            }],
            undo: Vec::new(),
        })?;
    }
    let list = host.read_string(&chunks.join(vrv1::LIST))?;
    c.ranges = patches_txt::read(host, &chunks, &list).map_err(Error::Patches)?;
    let out = out_dir(cache, "rebuilt", c);
    let r =
        crate::write::rebuild::rebuild_patches(host, (&c.path, &c.ranges), game_dir, game, &out)?;
    c.notes.extend(r.skipped);
    for m in stock_models_in(host, &out) {
        if !c.replaces.contains(&m) {
            c.replaces.push(m);
        }
    }
    c.built = Some(out);
    Ok(r.files)
}

/// Rebuilds the entries an `OpenSix` Lite component (one section of the list) redirects, a car
/// fix's over the data of the pack it fixes (`bases`).
fn redirects(
    host: &dyn Host,
    c: &mut Component,
    game_dir: &Path,
    cache: Cache<'_>,
    (game, bases): (&mut Game, &Bases),
) -> Result<Rebuilt, Error> {
    let (lite, files, edits) = fixes::inputs(host, c, bases)?;
    let section = (lite.section(&c.label)).ok_or(Error::OpenSix(opensix::Error::NoRedirects))?;
    let key = hash::name_hash(&format!("{}#{}", c.path.to_string_lossy(), c.label));
    let out = cache.join("rebuilt").join(format!("{key:016x}"));
    let r = crate::write::rebuild::rebuild_redirects(
        host,
        &c.path,
        (&section.redirects, &section.adds, &files, &edits),
        game_dir,
        game,
        &out,
    )?;
    for m in stock_models_in(host, &out) {
        if !c.replaces.contains(&m) {
            c.replaces.push(m);
        }
    }
    c.notes.extend(r.notes.iter().cloned());
    c.built = Some(out);
    Ok(r)
}

/// The byte ranges of the redirected tables of every `kept` `OpenSix` Lite component (each with
/// its pack's name)
/// ([`crate::write::rebuild::SERVE`]), but those over a range of `taken` (the shared tables'),
/// with a line for the log for each component that loses some.
pub(crate) fn redirect_ranges(
    fs: &dyn Files,
    kept: &[(&str, &Component)],
    taken: &[Serve],
) -> (Vec<Serve>, Vec<String>) {
    let over = |s: &Serve| {
        let end = s.offset + s.bytes.len() as u64;
        (taken.iter()).any(|t| {
            t.file.eq_ignore_ascii_case(&s.file)
                && t.offset < end
                && s.offset < t.offset + t.bytes.len() as u64
        })
    };
    let (mut out, mut log) = (Vec::new(), Vec::new());
    for &(pack, c) in kept {
        let redirects = matches!(c.format, Format::OpenSixLite | Format::OpenSixFix);
        let (true, Support::Ready, Some(built)) = (redirects, &c.support, &c.built) else {
            continue;
        };
        let (kept, lost): (Vec<Serve>, Vec<Serve>) = crate::write::rebuild::served(fs, built)
            .into_iter()
            .partition(|s| !over(s));
        if !lost.is_empty() {
            log.push(format!(
                "{} / {}: {} byte ranges of its tables left out; the new cars' shared tables change the same bytes",
                pack,
                c.label,
                lost.len()
            ));
        }
        out.extend(kept);
    }
    (out, log)
}

/// Stock models whose resources (`<model>.zft`, `_hi`, `_mid`, `_lo`) are in `dir`.
pub(crate) fn stock_models_in(fs: &dyn Files, dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = crate::files::files_under(fs, dir)
        .iter()
        .filter_map(|f| f.file_stem()?.to_str().map(str::to_owned))
        .filter_map(|stem| {
            ["_hi", "_mid", "_lo", ""]
                .iter()
                .find_map(|s| stem.strip_suffix(s).filter(|m| stock::is_stock(m)))
                .map(str::to_owned)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The `.ctex` files of a Czft folder (not its add-ons in `new/`).
fn ctex_files(fs: &dyn Files, dir: &Path) -> Vec<PathBuf> {
    crate::files::files_under(fs, dir)
        .into_iter()
        .filter(|f| {
            f.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("ctex"))
                && !f.has_part(dir, "new")
        })
        .collect()
}

/// The game's vehicle texture pools that read, by game-relative path (`\`-separated, as
/// `.dgtex` stores it).
fn read_pools(fs: &dyn Files, game_dir: &Path) -> Vec<(String, ctex::Pool)> {
    let Some(dir) = find_game_file(fs, game_dir, POOLS) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for f in crate::files::files_under(fs, &dir) {
        let is_pool = f
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("ttpf"));
        let (true, Ok(rel)) = (is_pool, f.strip_prefix(game_dir)) else {
            continue;
        };
        let rel: Vec<String> = rel.components().map(scan::part_name).collect();
        if let Ok(p) = read_ctex::read_pool_file(fs, &f) {
            out.push((rel.join("\\"), p));
        }
    }
    out
}

/// Converts a Czft folder's `.ctex` files into `.dgtex` files in the cache, and gives the
/// vise-textures component serving them, with the number of textures converted.
fn textures(
    host: &dyn Host,
    c: &mut Component,
    pools: &[(String, ctex::Pool)],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Result<(Component, usize), Error> {
    if pools.is_empty() {
        return Err(Error::NoPools);
    }
    let files = ctex_files(host, &c.path);
    let out = out_dir(cache, "textures", c);
    let mut inputs = files.clone();
    if let Some(d) = find_game_file(host, game_dir, POOLS) {
        inputs.extend(crate::files::files_under(host, &d));
    }
    let inputs = stamp(host, &inputs);
    let (converted, names) = if fresh(host, &out, &inputs) {
        let converted = crate::files::files_under(host, &out)
            .iter()
            .filter(|f| f.extension().is_some_and(|e| e == "dgtex"))
            .count();
        let names = host.read_string(&out.join(".names")).map_or_else(
            |_| Vec::new(),
            |s| {
                s.lines()
                    .filter_map(|l| u64::from_str_radix(l.trim(), text::HEX).ok())
                    .collect()
            },
        );
        (converted, names)
    } else {
        let (changes, converted, names) = convert(host, &files, pools, &out, &inputs)?;
        host.apply(&changes)?;
        (converted, names)
    };
    c.notes
        .push("handed to VISE as files by name (needs VISE)".into());
    if c.replaces.is_empty() {
        c.notes.push(
            "for the pack's new car, which draws with them: the stock car whose textures they \
             take over shows them too, as with Czft"
                .into(),
        );
    }
    if !names.is_empty() {
        c.notes.push(format!(
            "{} texture name(s) Czft only asks the game to load: listed in the package's .needs \
             sidecars for vise-vfs to hold",
            names.len()
        ));
    }
    let mut t = Component::new(Format::ViseTextures, out, format!("{} textures", c.label));
    t.notes.push(format!(
        "{converted} stock texture(s) replaced from Czft .ctex, handed to vise-textures (needs VISE); \
         Czft's own loader also asks the game to load them, which VISE does not"
    ));
    t.requests = names;
    Ok((t, converted))
}

/// The `.dgtex` of every texture with pieces in `files`, written into `out`; the number written and
/// the names of the name-only textures.
fn convert(
    fs: &dyn Files,
    files: &[PathBuf],
    pools: &[(String, ctex::Pool)],
    out: &Path,
    inputs: &str,
) -> Result<(Changes, usize, Vec<u64>), Error> {
    let (mut converted, mut names) = (0usize, Vec::new());
    let mut ops = vec![Op::Remove(out.to_path_buf()), Op::Dir(out.to_path_buf())];
    for f in files {
        let name = f
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        if fs.meta(f).map_or(true, |m| m.len > read_ctex::MAX_CTEX) {
            return Err(Error::TooBig(name));
        }
        let bytes = match fs.read(f) {
            Ok(b) => b,
            Err(source) => return Err(Error::ReadCtex { name, source }),
        };
        let stem = f
            .file_stem()
            .map_or_default(|s| s.to_string_lossy().into_owned());
        let in_ctex = |error| Error::Ctex {
            name: name.clone(),
            error,
        };
        for t in read_ctex::read(&bytes).map_err(in_ctex)? {
            if t.pieces.is_empty() {
                if !names.contains(&t.key) {
                    names.push(t.key);
                }
                continue;
            }
            let dgtex = pools
                .iter()
                .find_map(|(rel, p)| crate::write::dgtex::to_dgtex(&t, p, rel))
                .ok_or_else(|| Error::NotInPools {
                    name: name.clone(),
                    key: t.key,
                })?
                .map_err(in_ctex)?;
            ops.push(Op::Write {
                at: out.join(format!("{stem}_{:016x}.dgtex", t.key)),
                bytes: dgtex.into(),
            });
            converted += 1;
        }
    }
    let list: Vec<String> = names.iter().map(|n| format!("{n:016x}\n")).collect();
    let list = list.concat();
    ops.push(Op::Write {
        at: out.join(".names"),
        bytes: list.into_bytes().into(),
    });
    ops.push(Op::Write {
        at: out.join(STAMP),
        bytes: bytes::Bytes::copy_from_slice(inputs.as_bytes()),
    });
    let changes = Changes {
        ops,
        undo: vec![Op::Remove(out.to_path_buf())],
    };
    Ok((changes, converted, names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Memory;

    /// A pack with a recipe and a Czft folder with a `.ctex`, and a game with their stock blocks
    /// in `levels.rpf` and the texture pool. The `.ctex` texture's bytes.
    fn setup(host: &Memory, packs_dir: &Path, game_dir: &Path) -> Vec<u8> {
        let (recipe, stored, _) = vrv1::tests::sample();
        let car = packs_dir.join("pack").join("cars").join("Valoria-X");
        host.put(&car.join("recipe.bin"), recipe);
        let carloader = packs_dir.join("pack").join("mods").join("carloader");
        host.put(&carloader.join("buffalo6_hi.zft"), b"RSC8".as_slice());
        let data: Vec<u8> = (0..3 * 4096u32)
            .map(|i| u8::try_from(i % 7).unwrap())
            .collect();
        host.put(
            &carloader.join("buffalo6.ctex"),
            read_ctex::tests::ctex(0x20, &[(0x1000, 4096, 0), (0x1800, 8192, 4096)], &data),
        );
        let pools = game_dir.join("data").join("ttdb").join("vehicles");
        host.put(
            &pools.join("ttdb_vehicles_loose_0_1.ttpf"),
            read_ctex::tests::pool(),
        );
        let mut levels = vec![0u8; 0x3000];
        for (at, z) in &stored {
            let at = usize::try_from(*at).unwrap();
            levels[at..at + z.len()].copy_from_slice(z);
        }
        host.put(&game_dir.join("levels.rpf"), levels);
        data
    }

    #[test]
    fn recipe_and_textures_from_a_game() {
        let host = Memory::new();
        let (packs_dir, game_dir, cache) = (
            Path::new("packs"),
            Path::new("title"),
            Cache(Path::new("cache")),
        );
        let data = setup(&host, packs_dir, game_dir);
        let pools = game_dir.join("data").join("ttdb").join("vehicles");

        let mut packs = vec![scan::scan(&host, "pack", &packs_dir.join("pack"))];
        let of = |packs: &[Pack], f| {
            packs[0]
                .components
                .iter()
                .find(|c| c.format == f)
                .cloned()
                .unwrap()
        };
        assert!(matches!(
            of(&packs, Format::Recipe).support,
            Support::Planned(_)
        ));
        assert!(matches!(
            of(&packs, Format::CzftReplace).support,
            Support::Planned(_)
        ));
        let log = build(&host, &mut packs, game_dir, cache);
        // the recipe's chunks are built; its resources need the executable's keys, absent here
        let r = of(&packs, Format::Recipe);
        assert_eq!(r.ranges.len(), 2, "{log:?}");
        assert!(
            matches!(&r.support, Support::Refused(e) if e.to_string().contains("game_scarlett_master")),
            "{log:?}"
        );
        let c = of(&packs, Format::CzftReplace);
        assert_eq!(c.support, Support::Ready, "{log:?}");
        let t = of(&packs, Format::ViseTextures);
        let staged: Vec<PathBuf> = crate::files::files_under(&host, &t.path)
            .into_iter()
            .filter(|f| f.extension().is_some_and(|e| e == "dgtex"))
            .collect();
        assert_eq!(staged.len(), 1);
        assert_eq!(&host.get(&staged[0]).unwrap()[512..], &data[..]);
        // a second start takes the cached output
        let mut again = vec![scan::scan(&host, "pack", &packs_dir.join("pack"))];
        build(&host, &mut again, game_dir, cache);
        assert_eq!(of(&again, Format::CzftReplace).support, Support::Ready);
        let plan = crate::plan::plan(&again);
        let files = crate::write::package::stage(&crate::plan::assets::cars(&host, &again, &plan));
        assert!(files.iter().any(|s| s.rel.starts_with("textures/")
            && Path::new(&s.rel).extension().is_some_and(|e| e == "dgtex")));
        assert!(files.iter().any(|s| s.rel.ends_with("buffalo6_hi.zft")));
        // another game's pool: refused, with the reason
        let mut other = read_ctex::tests::pool();
        other[16..24].copy_from_slice(&0u64.to_le_bytes());
        other.push(0);
        host.put(&pools.join("ttdb_vehicles_loose_0_1.ttpf"), other);
        let mut third = vec![scan::scan(&host, "pack", &packs_dir.join("pack"))];
        build(&host, &mut third, game_dir, cache);
        assert!(matches!(
            of(&third, Format::CzftReplace).support,
            Support::Refused(_)
        ));
    }

    /// A `.ctex` with no model of its own waits for its pack's new car, then is converted.
    #[test]
    fn car_textures_wait_for_the_new_car() {
        let host = Memory::new();
        let (packs_dir, game_dir, cache) = (
            Path::new("packs"),
            Path::new("title"),
            Cache(Path::new("cache")),
        );
        let carloader = packs_dir.join("pack").join("mods").join("carloader");
        setup(&host, packs_dir, game_dir);
        host.apply(&Changes {
            ops: vec![Op::Remove(carloader.join("buffalo6_hi.zft"))],
            undo: Vec::new(),
        })
        .unwrap();
        let tex = |packs: &[Pack]| {
            (packs[0].components.iter())
                .find(|c| c.format == Format::CzftReplace)
                .cloned()
                .unwrap()
        };
        let with_car = |ready: bool| {
            let mut p = scan::scan(&host, "pack", &packs_dir.join("pack"));
            let mut car = Component::new(Format::S21, packs_dir.join("pack"), "car");
            car.adds.push("car".into());
            if !ready {
                car.support = Support::Refused(crate::model::Refusal::SwitchedOff);
            }
            p.components.push(car);
            vec![p]
        };

        let mut packs = with_car(true);
        build(&host, &mut packs, game_dir, cache);
        assert!(matches!(tex(&packs).support, Support::Planned(_)));
        let log = build_car_textures(&host, &mut packs, game_dir, cache);
        assert_eq!(tex(&packs).support, Support::Ready, "{log:?}");
        assert!(
            packs[0]
                .components
                .iter()
                .any(|c| c.format == Format::ViseTextures)
        );

        let mut packs = with_car(false);
        build_car_textures(&host, &mut packs, game_dir, cache);
        assert!(matches!(tex(&packs).support, Support::Planned(_)));
        assert!(
            !packs[0]
                .components
                .iter()
                .any(|c| c.format == Format::ViseTextures)
        );
    }
}
