//! Builds what a pack only describes, from the player's own game files.
//!
//! A car recipe's tables and stream parts (`installer/car.json`), Valoria's `VRV1` recipes (rebuilt into decoded chunks, then into loose resources as `patches.txt` is) and Czft's `.ctex`
//! textures (converted to vise-textures' `.dgtex` with the game's texture pools): read by
//! `read/from_game.rs`, written by `write/from_game.rs`. Output is cached until the pack's or the
//! game's files change.

use std::collections::BTreeSet;
use std::io;
use std::path::Path;

use autoport_ir::cache::{Cache, Kept};
use autoport_ir::error::FileError;
use autoport_ir::files;
use autoport_ir::files::{Files, Host, Op};
use autoport_ir::ir::Format;
use autoport_ir::ir::ctex;
use autoport_read::model::{Component, Pack, Support};
use autoport_read::read::formats::car_json::{self, Pair};
use autoport_read::read::formats::{opensix, patches_txt};
use autoport_read::read::from_game::{self as read, Archives, Bases, Built, PARTS_OUT};
use autoport_read::read::scan;
use autoport_write::write::apply::Serve;
use autoport_write::write::from_game as write;
use autoport_write::write::rebuild::{self, RebuildError, Rebuilt};

/// Why what a pack only describes is not built: it does not read, or does not build.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Read(#[from] read::Error),
    #[error("{0}")]
    CarRecipe(#[from] write::RecipeError),
    #[error("{0}")]
    Chunks(#[from] write::ChunkError),
    #[error("{0}")]
    Rebuild(#[from] RebuildError),
    /// A texture of a `.ctex` does not convert.
    #[error("{0}")]
    Dgtex(#[from] write::Error),
}

impl From<FileError> for Error {
    fn from(e: FileError) -> Self {
        Self::Read(e.into())
    }
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Read(e.into())
    }
}

mod fixes;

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
    let recipes = read::recipe_ids(host, packs);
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
                        && !read::ctex_files(host, &c.path).is_empty() =>
                {
                    let pools = pools.get_or_insert_with(|| read::read_pools(host, game_dir));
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

/// The game, opened at most once for the rebuilds of a start.
type Game = rebuild::OpenGame;

/// The stock models whose resources the rebuild in `dir` made, into `c`'s.
fn replaces_in(fs: &dyn Files, c: &mut Component, dir: &Path) {
    for m in read::stock_models_in(fs, dir) {
        if !c.replaces.contains(&m) {
            c.replaces.push(m);
        }
    }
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
    let r = scan::car_recipe(host, &c.path).map_err(read::Error::CarRecipeFile)?;
    let pair = match &r.other {
        Some(o) if recipes.contains(o) => Pair::WithOther,
        _ => Pair::Alone,
    };
    let archives = Archives { fs: host, game_dir };
    let inputs = read::recipe_inputs(archives, (&*c, &r), pair)?;
    let out = cache.keyed(Kept::CarRecipes, &c.path.to_string_lossy());
    let files_out = out.join(car_json::FILES);
    let lists: Vec<&String> = (r.files.iter())
        .filter(|f| read::last_part(f) == patches_txt::LIST)
        .collect();
    if !read::fresh(host, &out, &inputs) {
        let built = Built {
            recipe: &r,
            path: &c.path,
            out: &out,
        };
        let sources = read::recipe_sources(archives, &built, &lists)?;
        let made = write::recipe_files(&r, pair, sources)?;
        host.apply(&write::recipe(&out, made, inputs))?;
    }
    c.notes.extend(read::left_out(host, &out)?);
    c.ranges = read::recipe_ranges(host, &files_out, &lists)?;
    let rebuilt = cache.keyed(Kept::Rebuilt, &c.path.to_string_lossy());
    let rb = rebuild::rebuild_patches(host, (&c.path, &c.ranges), game_dir, game, &rebuilt)?;
    c.notes.extend(rb.skipped);
    replaces_in(host, c, &rebuilt);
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

/// Rebuilds a recipe's chunks, then its resources; the number of resources.
fn recipe(
    host: &dyn Host,
    c: &mut Component,
    game_dir: &Path,
    cache: Cache<'_>,
    game: &mut Game,
) -> Result<usize, Error> {
    let archive = read::recipe_archive(host, c)?;
    let stock = Archives { fs: host, game_dir }.find(&archive)?;
    let chunks = cache.keyed(Kept::Recipes, &c.path.to_string_lossy());
    let inputs = read::stamp(host, &[c.path.clone(), stock.clone()]);
    if !read::fresh(host, &chunks, &inputs) {
        host.apply(&files::Changes {
            ops: vec![Op::Remove(chunks.clone())],
            undo: Vec::new(),
        })?;
        let (table, mut body) = read::recipe_body(host, c)?;
        let src = read::recipe_stock(host, (archive.as_str(), stock.as_path()), &table)?;
        write::chunks(&mut *host.sink(&chunks), (&table, &src), |b| {
            read::recipe_ops(&mut body, b).map_err(Error::from)
        })?;
        host.apply(&files::Changes {
            ops: vec![write::stamp(&chunks, inputs)],
            undo: Vec::new(),
        })?;
    }
    c.ranges = read::chunk_ranges(host, &chunks)?;
    let out = cache.keyed(Kept::Rebuilt, &c.path.to_string_lossy());
    let r = rebuild::rebuild_patches(host, (&c.path, &c.ranges), game_dir, game, &out)?;
    c.notes.extend(r.skipped);
    replaces_in(host, c, &out);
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
    let (lite, files, edits) = read::inputs(host, c, bases)?;
    let section =
        (lite.section(&c.label)).ok_or(read::Error::OpenSix(opensix::Error::NoRedirects))?;
    let out = cache.keyed(
        Kept::Rebuilt,
        &format!("{}#{}", c.path.to_string_lossy(), c.label),
    );
    let r = rebuild::rebuild_redirects(
        host,
        &c.path,
        (&section.redirects, &section.adds, &files, &edits),
        game_dir,
        game,
        &out,
    )?;
    replaces_in(host, c, &out);
    c.notes.extend(r.notes.iter().cloned());
    c.built = Some(out);
    Ok(r)
}

/// The byte ranges of the redirected tables of every `kept` `OpenSix` Lite component (each with
/// its pack's name)
/// ([`autoport_write::write::rebuild::SERVE`]), but those over a range of `taken` (the shared tables'),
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
        let (kept, lost): (Vec<Serve>, Vec<Serve>) = rebuild::served(fs, built)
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

/// Converts a Czft folder's `.ctex` files into `.dgtex` files in the cache, and gives the
/// vise-textures component serving them, with the number of textures converted.
fn textures(
    host: &dyn Host,
    c: &mut Component,
    pools: &[(String, ctex::Pool)],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Result<(Component, usize), Error> {
    let files = read::ctex_files(host, &c.path);
    let inputs = read::texture_inputs(host, &files, pools, game_dir)?;
    let out = cache.keyed(Kept::Textures, &c.path.to_string_lossy());
    let (converted, names) = if read::fresh(host, &out, &inputs) {
        read::converted(host, &out)
    } else {
        let decoded = read::ctex_decoded(host, &files)?;
        let (changes, converted, names) = write::convert(&decoded, pools, &out, &inputs)?;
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

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use autoport_testkit::textures::{ctex, pool};
    use autoport_testkit::vrv1::sample as vrv1_sample;

    use super::*;
    use autoport_ir::files;
    use autoport_ir::files::{Changes, Memory};
    use autoport_read::model;
    use autoport_write::write;

    /// A pack with a recipe and a Czft folder with a `.ctex`, and a game with their stock blocks
    /// in `levels.rpf` and the texture pool. The `.ctex` texture's bytes.
    fn setup(host: &Memory, packs_dir: &Path, game_dir: &Path) -> Vec<u8> {
        let (recipe, stored, _) = vrv1_sample().unwrap();
        let car = packs_dir.join("pack").join("cars").join("Valoria-X");
        host.put(&car.join("recipe.bin"), recipe);
        let carloader = packs_dir.join("pack").join("mods").join("carloader");
        host.put(&carloader.join("buffalo6_hi.zft"), b"RSC8".as_slice());
        let data: Vec<u8> = (0..3 * 4096u32)
            .map(|i| u8::try_from(i % 7).unwrap())
            .collect();
        host.put(
            &carloader.join("buffalo6.ctex"),
            ctex(0x20, &[(0x1000, 4096, 0), (0x1800, 8192, 4096)], &data),
        );
        let pools = game_dir.join("data").join("ttdb").join("vehicles");
        host.put(&pools.join("ttdb_vehicles_loose_0_1.ttpf"), pool());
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
        let staged: Vec<PathBuf> = files::files_under(&host, &t.path)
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
        let files = write::package::stage(&crate::plan::assets::cars(&host, &again, &plan));
        assert!(files.iter().any(|s| s.rel.starts_with("textures/")
            && Path::new(&s.rel).extension().is_some_and(|e| e == "dgtex")));
        assert!(files.iter().any(|s| s.rel.ends_with("buffalo6_hi.zft")));
        // another game's pool: refused, with the reason
        let mut other = pool();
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
                car.support = Support::Refused(model::Refusal::SwitchedOff);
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
