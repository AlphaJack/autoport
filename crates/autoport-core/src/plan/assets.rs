//! The cars the writers take ([`cars`]): each kept component's cars of the plan, with the files of
//! the component the package stages as their assets.

use std::path::Path;

use crate::files::{Files, files_under};
use crate::ir::{Asset, Car, Format, Named};
use crate::model::{Component, Pack, StagedCopy, Support};
use crate::plan::Plan;
use crate::read::scan::{self, staged};
use crate::vise::{OVERRIDES, model_len, short_folder};

/// The kept components' cars ([`Plan::cars`]), in priority order, each with the files of its
/// component the package stages (`assets`; none when it [`stages`] nothing).
#[must_use]
pub fn cars(fs: &dyn Files, packs: &[Pack], plan: &Plan) -> Vec<Car> {
    let mut out = Vec::new();
    let kept = (plan.kept.iter()).filter_map(|at| packs.get(at.pack)?.components.get(at.component));
    let chosen = StagedCopy::chosen(kept.filter(|c| stages(c)));
    for &at in &plan.kept {
        let pack = &packs[at.pack];
        let c = &pack.components[at.component];
        let mut files = if stages(c) {
            let folder = short_folder(&pack.id);
            let mut files = assets(fs, c, &folder);
            if let (Some(own), Some(chosen)) = (&c.staged, chosen) {
                files.extend(staged_assets(fs, chosen, &own.at, &folder));
            }
            files.extend(loose_assets(c));
            files
        } else {
            Vec::new()
        };
        // the models of its cars another pack replaces first ([`Plan::dropped`])
        let dropped: Vec<&str> = plan
            .dropped
            .iter()
            .filter(|d| d.at == at)
            .map(|d| d.stock.as_str())
            .collect();
        if !dropped.is_empty() {
            files.retain(|f| {
                let name = f.name.rsplit('/').next().unwrap_or(&f.name);
                model_len(name)
                    .is_none_or(|n| !dropped.iter().any(|m| m.eq_ignore_ascii_case(&name[..n])))
            });
        }
        out.extend(plan.cars(at).iter().cloned().map(|mut car| {
            car.assets.clone_from(&files);
            car
        }));
    }
    out
}

/// The files of component `c` the package stages, named by their place in it: `stream/<folder>/`
/// and `textures/<folder>/` for the pack's own (`folder`: the pack's), `overrides/` for files
/// rebuilt for vise-vfs's loose mount (a path as the game opens it, the same for every pack).
fn assets(fs: &dyn Files, c: &Component, folder: &str) -> Vec<Named> {
    // vise-vfs streams every file of a `stream` folder; of others, only the models.
    // files Autoport built for it: all of them (but its own bookkeeping, `.inputs` ...)
    let built = |rel: &Path| !rel.to_string_lossy().starts_with('.');
    let wanted = |f: &Path, rel: &Path| match c.format {
        _ if c.built.is_some() => built(rel),
        // V resources beside the game's ones (RSC7) are no use to vise-vfs.
        Format::ViseStream => !scan::is_v_resource(fs, f),
        Format::CzftReplace => {
            rel.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zft"))
                && !scan::names_part(rel, "new")
        }
        // One folder each (a sub-folder is a component of its own).
        Format::LooseModels => rel.parent() == Some(Path::new("")) && scan::is_resource(fs, f),
        Format::ViseTextures => {
            rel.parent() == Some(Path::new(""))
                && rel
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("dgtex"))
        }
        _ => false,
    };
    let root = c.built.as_ref().unwrap_or(&c.path);
    let mut out = Vec::new();
    for f in files_under(fs, root) {
        let Ok(rel) = f.strip_prefix(root) else {
            continue;
        };
        if !wanted(&f, rel) {
            continue;
        }
        let rel: Vec<String> = rel.components().map(scan::part_name).collect();
        let name = if c.built.is_some() && rel.first().is_some_and(|t| t == OVERRIDES) {
            rel.join("/")
        } else {
            // vise-textures reads `textures/`, vise-vfs `stream/`
            let top = if c.format == Format::ViseTextures
                || f.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("dgtex"))
            {
                "textures"
            } else {
                "stream"
            };
            format!("{top}/{folder}/{}", rel.join("/"))
        };
        let len = fs.meta(&f).map_or(0, |m| m.len);
        out.push(Named {
            name,
            asset: Asset::File {
                path: f,
                offset: 0,
                len,
            },
        });
    }
    out
}

/// The files of the copy `chosen` (of all kept packs' copies, [`StagedCopy::chosen`]) that a
/// component with a copy of its own stages, its folder `at` below the pack's root, as its pack's plugin would put them in place:
/// those of the component's folder in `stream/<folder>/`, the rest of the `mods/` mount vise-vfs
/// serves in `overrides/`, but the handling table, whose rows go in the shared tables
/// (`copies.rs`). Each pack's component stages the same files, so the packs' copies of the
/// catalogue give the same rows once (`package.rs`, `own_rows`).
fn staged_assets(fs: &dyn Files, chosen: &StagedCopy, at: &Path, folder: &str) -> Vec<Named> {
    let copy = StagedCopy {
        at: at.to_path_buf(),
        ..chosen.clone()
    };
    let (dir, mount) = (copy.dir(), copy.mount());
    let mut out = Vec::new();
    for f in files_under(fs, &mount) {
        let placed = |from: &Path| f.strip_prefix(from).ok().and_then(staged::placed);
        let Some(rel) = placed(&mount) else {
            continue;
        };
        let name = match placed(&dir) {
            Some(in_stream) => format!("stream/{folder}/{}", in_stream.join("/")),
            None if is_handling(&rel) => continue,
            None => format!("{OVERRIDES}/{}", rel.join("/")),
        };
        let len = fs.meta(&f).map_or(0, |m| m.len);
        out.push(Named {
            name,
            asset: Asset::File {
                path: f,
                offset: 0,
                len,
            },
        });
    }
    out
}

/// The whole game files of component `c` ([`Component::loose`]), by their path under `overrides/`
/// (vise-vfs's loose mount, as the pack's installer would place them in `mods/`).
fn loose_assets(c: &Component) -> impl Iterator<Item = Named> + '_ {
    c.loose.iter().map(|l| Named {
        name: format!("{OVERRIDES}/{}", l.at.join("/")),
        asset: Asset::File {
            path: l.path.clone(),
            offset: 0,
            len: l.len,
        },
    })
}

/// Whether `rel`, a path below the `mods/` mount, is the handling table ([`staged::HANDLING`]).
fn is_handling(rel: &[String]) -> bool {
    rel.len() == staged::HANDLING.len()
        && rel
            .iter()
            .zip(staged::HANDLING)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Whether the component's files go in the package (a ready vise-vfs or carloader folder, or
/// resources rebuilt for it).
#[must_use]
pub fn stages(c: &Component) -> bool {
    c.support == Support::Ready
        && (c.built.is_some()
            || matches!(
                c.format,
                Format::ViseStream
                    | Format::CzftReplace
                    | Format::LooseModels
                    | Format::ViseTextures
            ))
}
