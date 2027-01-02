use std::path::{Path, PathBuf};

use crate::plan::{At, Plan};
use autoport_ir::cache::{Cache, Kept};
use autoport_ir::files;
use autoport_ir::files::{Files, Host};
use autoport_ir::ir::{Format, Range};
use autoport_read::model::{Pack, PackError, Skipped, Support};
use autoport_read::read::formats::ctex::game_pools;
use autoport_read::read::from_game::stock_models_in;
use autoport_read::read::tables::Tables;
use autoport_read::{read::memo, read::scan, read::unpack};
use autoport_write::write;

pub mod copies;
pub mod forge_update;
pub mod from_game;
pub mod independent;
pub mod native_sound;
pub mod s21cars;

/// Every pack in `dir`: folders as they are, archives unpacked into `cache` first.
///
/// A folder or archive with no car files of its own but archives inside (a download folder, a zip
/// in a zip) gives one pack per inner archive, one level deep; one with car files gives one more
/// pack per mod in a file of its own it holds ([`Skipped::Wrapped`]).
#[must_use]
pub fn load_packs(host: &dyn Host, dir: &Path, cache: Cache<'_>) -> Vec<Pack> {
    let Ok(mut entries) = host.list(dir) else {
        return Vec::new();
    };
    entries.sort();
    let mut packs = Vec::new();
    let mut memo = memo::Verified::load(host, cache.join(memo::FILE));
    for path in entries {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Some(mut pack) = open(host, &name, &path, cache, &mut memo) else {
            continue;
        };
        // data a pack's files name may lie at its top or loose in the cars folder
        for c in &mut pack.components {
            c.outer = vec![pack.root.clone(), dir.to_path_buf()];
        }
        let root = pack.root.clone();
        let inner = if pack.components.is_empty() {
            inner_archives(host, &root)
        } else {
            wrapped(&pack)
        };
        if inner.is_empty() || !pack.components.is_empty() {
            packs.push(pack);
        }
        for a in inner {
            let rel = a.strip_prefix(&root).unwrap_or(&a);
            let id = format!("{name}/{}", rel.to_string_lossy().replace('\\', "/"));
            let Some(mut inner) = open(host, &id, &a, cache, &mut memo) else {
                continue;
            };
            for c in &mut inner.components {
                c.outer = vec![inner.root.clone(), root.clone(), dir.to_path_buf()];
            }
            packs.push(inner);
        }
    }
    // only a cache: when it can't be written, the next start hashes again
    host.apply(&memo.save()).ok();
    packs
}

/// One folder or archive as a pack; `None` for files that are neither.
fn open(
    host: &dyn Host,
    id: &str,
    path: &Path,
    cache: Cache<'_>,
    memo: &mut memo::Verified,
) -> Option<Pack> {
    if host.is_dir(path) {
        return Some(scan::scan_with(host, id, path, memo));
    }
    unpack::sniff(host, path)?;
    Some(match unpack::unpack(host, path, cache) {
        Ok(root) => scan::scan_with(host, id, &root, memo),
        Err(err) => Pack {
            id: id.to_owned(),
            root: path.to_path_buf(),
            components: Vec::new(),
            skipped: Vec::new(),
            errors: vec![PackError::Unpack(err.into())],
        },
    })
}

/// Archives an inner-archive note names at most.
const MAX_INNER: usize = 16;

/// The mods in a file of their own that `pack` holds beside its other files (at most [`MAX_INNER`]).
fn wrapped(pack: &Pack) -> Vec<PathBuf> {
    (pack.skipped.iter())
        .filter(|s| s.why == Skipped::Wrapped)
        .map(|s| s.path.clone())
        .take(MAX_INNER)
        .collect()
}

/// Archives inside a pack that has nothing else to load (at most [`MAX_INNER`]).
fn inner_archives(fs: &dyn Files, root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = files::files_under(fs, root)
        .into_iter()
        .filter(|f| unpack::sniff(fs, f).is_some())
        .collect();
    found.sort();
    found.truncate(MAX_INNER);
    found
}

/// Rebuilds the resources of every `patches.txt` component from the game in `game_dir`, into
/// `cache/rebuilt/`; each becomes ready to stage, or refused with the reason. Lines for the log.
pub fn rebuild_decoded(
    host: &dyn Host,
    packs: &mut [Pack],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut game = None;
    let mut log = from_game::build(host, packs, game_dir, cache);
    log.extend(copies::build(host, packs, game_dir, cache));
    log.extend(s21cars::build(host, packs, game_dir, cache));
    log.extend(s21cars::build_lncar_patches(host, packs, game_dir, cache));
    log.extend(from_game::build_car_textures(host, packs, game_dir, cache));
    for pack in packs.iter_mut() {
        for c in &mut pack.components {
            if c.format != Format::PatchesTxt || !matches!(c.support, Support::Planned(_)) {
                continue;
            }
            let out = cache.keyed(Kept::Rebuilt, &c.path.to_string_lossy());
            match write::rebuild::rebuild_patches(
                host,
                (&c.path, &c.ranges),
                game_dir,
                &mut game,
                &out,
            ) {
                Ok(r) => {
                    log.push(format!(
                        "{} / {}: {} resources {}{}",
                        pack.id,
                        c.label,
                        r.files,
                        if r.cached {
                            "rebuilt earlier"
                        } else {
                            "rebuilt"
                        },
                        if r.skipped.is_empty() {
                            String::new()
                        } else {
                            format!("; left out: {}", r.skipped.join("; "))
                        }
                    ));
                    c.notes.extend(r.skipped);
                    for m in stock_models_in(host, &out) {
                        if !c.replaces.contains(&m) {
                            c.replaces.push(m);
                        }
                    }
                    c.support = Support::Ready;
                    c.built = Some(out);
                }
                Err(e) => {
                    log.push(format!("{} / {}: not rebuilt: {e}", pack.id, c.label));
                    c.support = Support::Refused(e.into());
                }
            }
        }
    }
    log
}

/// Rebuilds the archive entries every ready raw-range component changes (its cars' ranges in
/// `plan`) but those in `served`, for hosts that cannot serve byte ranges.
///
/// They are rebuilt from the game in `game_dir` into `cache/rebuilt/`, so they are staged as
/// files. A component that can't be rebuilt is refused, with the reason. Lines for the log.
pub fn rebuild_ranges(
    host: &dyn Host,
    packs: &mut [Pack],
    plan: &Plan,
    served: &[At],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Vec<String> {
    let mut game = None;
    let mut log = Vec::new();
    let mut failed = Vec::new();
    for (pi, pack) in packs.iter_mut().enumerate() {
        for (ci, c) in pack.components.iter_mut().enumerate() {
            let at = At {
                pack: pi,
                component: ci,
            };
            if served.contains(&at) {
                continue;
            }
            // its cars' ranges: those of tables merged for several cars are taken out
            let raw: Vec<&Range> = plan.raw(at).collect();
            if c.support != Support::Ready || c.built.is_some() || !raw.iter().any(|r| r.raw) {
                continue;
            }
            let out = cache.keyed(Kept::Rebuilt, &c.path.to_string_lossy());
            let pools = game_pools(host, game_dir, raw.iter().map(|r| r.file.as_str()));
            let rebuilt = write::rebuild::rebuild_ranges(
                host,
                &c.path,
                (&raw, pools),
                game_dir,
                &mut game,
                cache,
                &out,
            );
            match rebuilt {
                Ok(r) => {
                    log.push(format!(
                        "{} / {}: {} archive entries {} as files{}",
                        pack.id,
                        c.label,
                        r.files,
                        if r.cached {
                            "rebuilt earlier"
                        } else {
                            "rebuilt"
                        },
                        if r.skipped.is_empty() {
                            String::new()
                        } else {
                            format!("; left out: {}", r.skipped.join("; "))
                        }
                    ));
                    c.notes.extend(r.skipped);
                    c.built = Some(out);
                }
                Err(e) => failed.push((pi, ci, e)),
            }
        }
    }
    for (pi, ci, e) in failed {
        let e = crate::report::refusal(host, e, packs, pi, &packs[pi].components[ci]);
        let (id, c) = (&packs[pi].id, &packs[pi].components[ci]);
        log.push(format!("{id} / {}: not rebuilt as files: {e}", c.label));
        packs[pi].components[ci].support = Support::Refused(e);
    }
    log
}

/// Marks the ranges of ready components by the entry of the game each falls in. Lines for the log.
///
/// A raw range in a table ([`autoport_ir::ir::Range::table`]) lets two cars share it; what of a
/// car the entry holds ([`autoport_ir::ir::Range::aspects`]) lets the plan tell its parts apart.
pub fn mark_tables(fs: &dyn Files, packs: &mut [Pack], game_dir: &Path) -> Vec<String> {
    let mut tables = match Tables::open(fs, game_dir) {
        Ok(t) => t,
        Err(e) => return vec![format!("tables shared by cars not looked for: {e}")],
    };
    for c in packs.iter_mut().flat_map(|p| p.components.iter_mut()) {
        if c.support != Support::Ready {
            continue;
        }
        for r in &mut c.ranges {
            tables.mark(r);
        }
    }
    Vec::new()
}

#[cfg(test)]
mod tests;
