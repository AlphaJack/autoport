//! What a pack only describes, read with the player's own game files.
//!
//! A car recipe's (`installer/car.json`) tables and stream parts, built from the game's bytes as
//! its installer builds them; a Valoria `VRV1` recipe's chunks; the data of `OpenSix` Lite packs and
//! of the packs their car fixes are built over; Czft's `.ctex` textures and the game's texture
//! pools; and what a build of them left in the cache. `write/from_game.rs` writes them to the
//! cache; `load/from_game.rs` runs both.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::error::FileError;
use crate::files::{Files, Host, file_stamps};
use crate::game::{find_game_file, stock};
use crate::ir::ctex;
use crate::ir::{Format, Range};
use crate::model::{Component, Pack, Support};
use crate::read::formats::car_json::{self, Pair, PatchBytes, Piece};
use crate::read::formats::{ctex as read_ctex, dfx2, opensix, patches_txt, vrv1};
use crate::read::scan::{self, Below as _};
use crate::span::Span;
use crate::write::from_game::{self as write, LEFT_OUT, NAMES, STAMP};
use crate::write::rebuild::{FileEdits, RebuildError};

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
    /// A `.ctex` does not decode.
    Ctex {
        name: String,
        error: ctex::Error,
    },
    /// A texture of a `.ctex` does not convert.
    Dgtex(write::Error),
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
            Self::Dgtex(e) => write!(f, "{e}"),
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

impl From<write::Error> for Error {
    fn from(e: write::Error) -> Self {
        Self::Dgtex(e)
    }
}

type R<T> = Result<T, Error>;

/// Where Czft's carrier textures are (`ttdb_vehicles_loose_{0,1}_1.ttpf`).
const POOLS: &str = "data/ttdb/vehicles";
/// The folder of a car recipe's output where its stream parts go.
pub const PARTS_OUT: &str = "parts";

/// Sizes and times of `paths`: the same means the same output.
pub(crate) fn stamp(fs: &dyn Files, paths: &[PathBuf]) -> String {
    file_stamps(fs, paths)
}

/// Whether the output in `out` was built from `inputs` (its stamp).
pub(crate) fn fresh(fs: &dyn Files, out: &Path, inputs: &str) -> bool {
    fs.read_string(&out.join(STAMP)).is_ok_and(|s| s == inputs)
}

/// The game folder a recipe reads its archives from.
#[derive(Clone, Copy)]
pub(crate) struct Archives<'a> {
    pub(crate) fs: &'a dyn Files,
    pub(crate) game_dir: &'a Path,
}

impl Archives<'_> {
    /// The game file `name`.
    ///
    /// # Errors
    /// It is not in the game folder.
    pub(crate) fn find(&self, name: &str) -> R<PathBuf> {
        find_game_file(self.fs, self.game_dir, name).ok_or_else(|| Error::NotFound(name.to_owned()))
    }
}

/// The bytes of `pieces` of the game archive `file`, joined as the car recipe's installer joins them.
fn pieces_of(fs: &dyn Files, file: &Path, pieces: &[Piece]) -> R<Vec<u8>> {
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

/// A file of a pack read whole, up to [`car_json::MAX_FILE`].
fn read_capped(fs: &dyn Files, f: &Path) -> R<Vec<u8>> {
    let name = f.to_string_lossy().into_owned();
    if fs.meta(f).map_err(Error::Read)?.len > car_json::MAX_FILE {
        return Err(Error::TooBig(name));
    }
    fs.read(f).map(Vec::from).map_err(Error::Read)
}

fn read_at(fs: &dyn Files, file: &Path, span: Span<u64>) -> R<Vec<u8>> {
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

/// The last part of `rel`, a path with `/` or `\\` between its parts.
pub(crate) fn last_part(rel: &str) -> &str {
    rel.rsplit(['/', '\\']).next().unwrap_or(rel)
}

/// The ids of the car recipes of `packs`: a recipe whose other car is among them builds the tables
/// they share.
pub(crate) fn recipe_ids(fs: &dyn Files, packs: &[Pack]) -> BTreeSet<String> {
    (packs.iter())
        .flat_map(|p| &p.components)
        .filter(|c| c.format == Format::CarRecipe)
        .filter_map(|c| scan::car_recipe(fs, &c.path).ok())
        .map(|r| r.id)
        .collect()
}

/// The stamp of what car recipe `r` of component `c` is built from, with the other car its tables
/// are built for (`pair`).
///
/// # Errors
/// An archive it reads is not in the game folder.
pub(crate) fn recipe_inputs(
    archives: Archives<'_>,
    (c, r): (&Component, &car_json::Recipe),
    pair: Pair,
) -> R<String> {
    let mut stamped = vec![c.path.clone()];
    for a in (r.tables.iter().map(|t| &t.archive)).chain(r.parts.iter().map(|p| &p.archive)) {
        let file = archives.find(a)?;
        if !stamped.contains(&file) {
            stamped.push(file);
        }
    }
    Ok(format!("{}\n{pair:?}", stamp(archives.fs, &stamped)))
}

/// A car recipe being built: the recipe, its file, the output folder and whether its other car is loaded.
pub(crate) struct Built<'a> {
    pub(crate) recipe: &'a car_json::Recipe,
    pub(crate) path: &'a Path,
    pub(crate) out: &'a Path,
    pub(crate) pair: Pair,
}

/// Builds the tables and parts of the car recipe `b` and its `patches.txt` lists (`lists`).
///
/// # Errors
/// The game's bytes or the pack's patches do not read or are not the recipe's.
pub(crate) fn recipe_files(
    archives: Archives<'_>,
    b: &Built<'_>,
    lists: &[&String],
) -> R<write::Recipe> {
    let fs = archives.fs;
    let files_out = b.out.join(car_json::FILES);
    let mut files = Vec::new();
    let mut left_out = Vec::new();
    let mut gone: Vec<&str> = Vec::new();
    for t in &b.recipe.tables {
        let file = archives.find(&t.archive)?;
        let joined = pieces_of(fs, &file, &t.pieces)?;
        match car_json::build_table(t, joined, b.pair) {
            Ok(bytes) => files.push((scan::rel_path(&files_out, &t.file), bytes)),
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
        let stock = pieces_of(fs, &file, &p.pieces)?;
        let patch = read_capped(fs, &scan::rel_path(&patches, &p.patch))?;
        let built =
            car_json::build_part(p, &stock, PatchBytes(&patch)).map_err(Error::CarRecipe)?;
        files.push((b.out.join(PARTS_OUT).join(last_part(&p.file)), built));
    }
    // the lines of a table left out go too, as the installer's loader finds no file for them
    let root = scan::recipe_root(b.path);
    let mut kept_lists = Vec::new();
    for rel in lists {
        let list = read_capped(fs, &scan::rel_path(&root, rel))?;
        let text = String::from_utf8_lossy(&list);
        let kept: Vec<String> = (text.lines())
            .filter(|l| !gone.iter().any(|g| l.contains(g)))
            .map(str::to_owned)
            .collect();
        kept_lists.push((scan::rel_path(&files_out, rel), kept));
    }
    Ok(write::Recipe {
        files,
        lists: kept_lists,
        left_out,
    })
}

/// What the build of a car recipe in `out` left out, one line each.
///
/// # Errors
/// The build's list does not read.
pub(crate) fn left_out(fs: &dyn Files, out: &Path) -> R<Vec<String>> {
    Ok(fs
        .read_string(&out.join(LEFT_OUT))?
        .lines()
        .map(str::to_owned)
        .collect())
}

/// The byte ranges that the built car recipe's `patches.txt` lists (`lists`, under `files_out`)
/// name.
///
/// # Errors
/// A list does not read.
pub(crate) fn recipe_ranges(fs: &dyn Files, files_out: &Path, lists: &[&String]) -> R<Vec<Range>> {
    let mut ranges = Vec::new();
    for rel in lists {
        let list = scan::rel_path(files_out, rel);
        let text = fs.read_string(&list)?;
        let dir = list.parent().unwrap_or(files_out);
        ranges.extend(patches_txt::read(fs, dir, &text).map_err(Error::Patches)?);
    }
    Ok(ranges)
}

/// The game archive a `VRV1` recipe (component `c`) rebuilds.
///
/// # Errors
/// The recipe does not read.
pub(crate) fn recipe_archive(fs: &dyn Files, c: &Component) -> R<String> {
    Ok(vrv1::read(fs, &c.path).map_err(Error::Recipe)?.archive)
}

/// Builds the chunks of the `VRV1` recipe of component `c` from the game's archive `stock` (its
/// name and file) into `chunks`.
///
/// # Errors
/// The archive or the recipe does not read.
pub(crate) fn recipe_chunks(
    host: &dyn Host,
    c: &Component,
    (archive, stock): (&str, &Path),
    chunks: &Path,
) -> R<()> {
    if let Err(source) = host.meta(stock) {
        return Err(Error::Archive {
            archive: archive.to_owned(),
            source,
        });
    }
    vrv1::build(host, &c.path, &mut *host.sink(chunks), |b| {
        read_at(
            host,
            stock,
            Span {
                at: b.at,
                len: b.stored,
            },
        )
        .map_err(Box::from)
    })
    .map_err(Error::Recipe)?;
    Ok(())
}

/// The byte ranges the chunks built of a `VRV1` recipe in `chunks` name.
///
/// # Errors
/// Their list does not read.
pub(crate) fn chunk_ranges(fs: &dyn Files, chunks: &Path) -> R<Vec<Range>> {
    let list = fs.read_string(&chunks.join(vrv1::LIST))?;
    patches_txt::read(fs, chunks, &list).map_err(Error::Patches)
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
pub(crate) fn ctex_files(fs: &dyn Files, dir: &Path) -> Vec<PathBuf> {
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
pub(crate) fn read_pools(fs: &dyn Files, game_dir: &Path) -> Vec<(String, ctex::Pool)> {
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

/// What the conversion of the `.ctex` of a Czft folder (`files`) from the pools of the game in
/// `game_dir` depends on: the stamp of those files.
///
/// # Errors
/// There are no pools.
pub(crate) fn texture_inputs(
    fs: &dyn Files,
    files: &[PathBuf],
    pools: &[(String, ctex::Pool)],
    game_dir: &Path,
) -> R<String> {
    if pools.is_empty() {
        return Err(Error::NoPools);
    }
    let mut inputs = files.to_vec();
    if let Some(d) = find_game_file(fs, game_dir, POOLS) {
        inputs.extend(crate::files::files_under(fs, &d));
    }
    Ok(stamp(fs, &inputs))
}

/// What a conversion left in `out`: the number of `.dgtex` files, and the names of the name-only
/// textures.
pub(crate) fn converted(fs: &dyn Files, out: &Path) -> (usize, Vec<u64>) {
    let converted = crate::files::files_under(fs, out)
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "dgtex"))
        .count();
    let names = fs.read_string(&out.join(NAMES)).map_or_else(
        |_| Vec::new(),
        |s| {
            s.lines()
                .filter_map(|l| u64::from_str_radix(l.trim(), crate::text::HEX).ok())
                .collect()
        },
    );
    (converted, names)
}

/// The `.ctex` `files`, decoded.
///
/// # Errors
/// A file is too big, does not read or does not decode.
pub(crate) fn ctex_decoded(fs: &dyn Files, files: &[PathBuf]) -> R<Vec<ctex::File>> {
    let mut out = Vec::new();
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
        let textures = match read_ctex::read(&bytes) {
            Ok(t) => t,
            Err(error) => return Err(Error::Ctex { name, error }),
        };
        out.push(ctex::File {
            name,
            stem,
            textures,
        });
    }
    Ok(out)
}

/// The pack a fix is built over: the folder of its list, and the folder holding the archive it
/// came from (where its data may be).
#[derive(Debug)]
pub struct Base {
    dir: PathBuf,
    outer: Vec<PathBuf>,
}

/// The pack each fix is built over, by the fix's folder and section.
pub type Bases = BTreeMap<(PathBuf, String), Base>;

/// What a section changes: its redirects' archives and records, and how many entries it adds. A
/// fix's section and the pack's it fixes change the same, at other places of the data.
fn changes(s: &opensix::Section) -> (BTreeSet<(u64, u32)>, usize) {
    let redirects = s
        .redirects
        .iter()
        .map(|r| (r.archive, r.record_at))
        .collect();
    (redirects, s.adds.len())
}

/// The waiting `OpenSix` Lite component of `packs` that fix `fix` (its folder and section) is for:
/// the same section's changes, with data for every game file it has edits of.
pub(crate) fn base_of(
    fs: &dyn Files,
    packs: &[Pack],
    fix: &Component,
) -> Option<((usize, usize), Base)> {
    let lite = opensix::read_list(fs, &fix.path).ok()?;
    let want = changes(lite.section(&fix.label)?);
    let stems = fixed_stems(fs, &fix.path);
    for (p, pack) in packs.iter().enumerate() {
        for (i, c) in pack.components.iter().enumerate() {
            let waits = matches!(c.support, Support::Planned(_));
            if c.format != Format::OpenSixLite || c.label != fix.label || !waits {
                continue;
            }
            let Ok(base) = opensix::read(fs, &c.path, &c.outer) else {
                continue;
            };
            let has = |stem: &String| {
                (base.files.iter()).any(|f| f.file.strip_suffix(".rpf") == Some(stem.as_str()))
            };
            let same = base.section(&c.label).is_some_and(|s| changes(s) == want);
            if stems.iter().all(has) && same {
                let at = Base {
                    dir: c.path.clone(),
                    outer: c.outer.clone(),
                };
                return Some(((p, i), at));
            }
        }
    }
    None
}

/// The game files whose appended data the edits of the fix in `dir` change, by their stem.
pub(crate) fn fixed_stems(fs: &dyn Files, dir: &Path) -> Vec<String> {
    dfx2::files(fs, dir).into_keys().collect()
}

/// What an `OpenSix` Lite component is rebuilt from: its list, the data appended to each game
/// file, and the edits of that data. A fix's data is the pack's it fixes (`bases`), with its edits.
///
/// # Errors
/// A list, data or edits do not read, or a fix has no pack it fixes.
pub(crate) fn inputs(
    fs: &dyn Files,
    c: &Component,
    bases: &Bases,
) -> R<(opensix::Lite, Vec<opensix::Appended>, Vec<FileEdits>)> {
    if c.format != Format::OpenSixFix {
        let mut lite = opensix::read(fs, &c.path, &c.outer).map_err(Error::OpenSix)?;
        let files = std::mem::take(&mut lite.files);
        return Ok((lite, files, Vec::new()));
    }
    let key = (c.path.clone(), c.label.clone());
    let base = bases.get(&key).ok_or_else(|| Error::NotFixed(Vec::new()))?;
    let lite = opensix::read_list(fs, &c.path).map_err(Error::OpenSix)?;
    let data = opensix::read(fs, &base.dir, &base.outer).map_err(Error::OpenSix)?;
    Ok((lite, data.files, edits(fs, &c.path)?))
}

/// The edits in `dir`, by the game file whose appended data they change.
fn edits(fs: &dyn Files, dir: &Path) -> R<Vec<FileEdits>> {
    let mut out = Vec::new();
    for (stem, parts) in dfx2::files(fs, dir) {
        let edits = dfx2::read(fs, &parts).map_err(Error::Dfx2)?;
        out.push(FileEdits {
            file: format!("{stem}.rpf"),
            parts,
            edits,
        });
    }
    Ok(out)
}
