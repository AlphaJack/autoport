//! The cars the writers take ([`cars`]): each kept component's cars of the plan, with the files of
//! the component the package stages as their assets.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::plan::Plan;
use autoport_ir::files::{Files, files_under};
use autoport_ir::ir::script::PackScript;
use autoport_ir::ir::{Aspect, Asset, Car, Format, Named};
use autoport_ir::vise::changeset::{ARCHETYPES, prop_kind};
use autoport_ir::vise::{OVERRIDES, PATCHES, model_len, short_folder};
use autoport_read::model::{Component, Pack, Skipped, StagedCopy, Support};
use autoport_read::read::scan::{self, scripts, staged};

/// The kept components' cars ([`Plan::cars`]), in priority order.
///
/// Each has the files of its component the package stages (`assets`; none when it [`stages`]
/// nothing); the first of a pack has its pack's scripts ([`PackScript`]).
#[must_use]
pub fn cars(fs: &dyn Files, packs: &[Pack], plan: &Plan) -> Vec<Car> {
    let mut out = Vec::new();
    let mut scripted = BTreeSet::new();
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
        // the models of its cars another pack changes first ([`Plan::dropped`])
        let dropped: Vec<&str> = plan
            .dropped
            .iter()
            .filter(|d| d.at == at && d.aspects.is_none_or(|a| a.has(Aspect::Models)))
            .map(|d| d.stock.as_str())
            .collect();
        if !dropped.is_empty() {
            files.retain(|f| {
                let name = f.name.rsplit('/').next().unwrap_or(&f.name);
                model_len(name)
                    .is_none_or(|n| !dropped.iter().any(|m| m.eq_ignore_ascii_case(&name[..n])))
            });
        }
        let mut cars: Vec<Car> = (plan.cars(at).iter().cloned())
            .map(|mut car| {
                car.assets.clone_from(&files);
                car
            })
            .collect();
        if let Some(first) = cars.first_mut()
            && scripted.insert(at.pack)
        {
            first.script = script(fs, pack);
        }
        out.extend(cars);
    }
    out
}

/// The names of `rel`'s components.
fn parts(rel: &Path) -> Vec<String> {
    rel.components().map(scan::part_name).collect()
}

/// A file of `fs` at `path`, whole, by `name`.
fn whole(fs: &dyn Files, name: String, path: PathBuf) -> Named {
    let len = fs.meta(&path).map_or(0, |m| m.len);
    Named {
        name,
        asset: Asset::File {
            path,
            offset: 0,
            len,
        },
    }
}

/// `pack`'s scripts of VISE's flat layout ([`Skipped::PackScript`]), the files below their folder
/// that they load ([`scripts::is_loaded`], by that path, but its `lib/`), and the props beside its
/// loose add-on sets ([`props`]); `None` when it has no such script.
fn script(fs: &dyn Files, pack: &Pack) -> Option<PackScript> {
    let found: Vec<&Path> = (pack.skipped.iter())
        .filter(|s| s.why == Skipped::PackScript)
        .map(|s| s.path.as_path())
        .collect();
    let dirs: BTreeSet<&Path> = found.iter().filter_map(|f| f.parent()).collect();
    let mut assets = Vec::new();
    for dir in dirs {
        for f in files_under(fs, dir) {
            let Ok(rel) = f.strip_prefix(dir) else {
                continue;
            };
            let below = parts(rel);
            let in_lib = below.len() > 1 && below[0].eq_ignore_ascii_case(scripts::LIB);
            if !in_lib && scripts::is_loaded(&f) {
                assets.push(whole(fs, below.join("/"), f));
            }
        }
    }
    let own: Vec<Named> = (found.iter())
        .map(|f| whole(fs, scripts::name_of(f), f.to_path_buf()))
        .collect();
    (!own.is_empty()).then(|| PackScript {
        folder: short_folder(&pack.id),
        scripts: own,
        assets,
        props: props(fs, pack),
    })
}

/// The props beside `pack`'s loose add-on sets (car copies of a `stream` folder): in a set's
/// folder that holds an archetype file, its `.ztyp` and `.zdr` files, which no car streams (the
/// copy takes only the set's own, `read/scan/stream.rs`).
fn props(fs: &dyn Files, pack: &Pack) -> Vec<Named> {
    let mut out = Vec::new();
    let sets =
        (pack.components.iter()).filter(|c| c.copy.is_some() && c.format == Format::ViseStream);
    let dirs: BTreeSet<&Path> = sets.map(|c| c.path.as_path()).collect();
    for dir in dirs {
        let beside: Vec<PathBuf> = (files_under(fs, dir).into_iter())
            .filter(|f| f.parent() == Some(dir) && prop_kind(f).is_some())
            .collect();
        if beside.iter().any(|f| prop_kind(f) == Some(ARCHETYPES)) {
            out.extend(
                beside
                    .into_iter()
                    .map(|f| whole(fs, scripts::name_of(&f), f)),
            );
        }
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
        // Czft's loader serves its folder's models and other game files by name, but `new/`
        Format::CzftReplace => scan::carloader_serves(rel) && !scan::names_part(rel, "new"),
        // OASIS's independent cars: their own files; the tables beside them go in as their rows
        // (`read/independent.rs`)
        Format::OasisIndependent => rel
            .parent()
            .is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(scan::independent::ADDON)),
        // One folder each (a sub-folder is a component of its own).
        Format::LooseModels => rel.parent() == Some(Path::new("")) && scan::is_resource(fs, f),
        // A VISE package's patches (its `stream/` and `textures/` are components of their own).
        Format::VisePackage => is_top(rel, PATCHES),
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
        let rel = parts(rel);
        let name = if c.built.is_some() && rel.first().is_some_and(|t| t == OVERRIDES) {
            rel.join("/")
        } else if c.format == Format::VisePackage {
            // in a folder of their own below the package's, as vise-vfs reads them to a depth
            format!("{PATCHES}/{folder}/{}", rel[1..].join("/"))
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
        out.push(whole(fs, name, f));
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
        out.push(whole(fs, name, f));
    }
    out
}

/// The whole game files of component `c` ([`Component::loose`]), by their path under `overrides/`
/// (vise-vfs's loose mount, as the pack's installer would place them in `mods/`, or ViceHook's in
/// vicerpf's loader's `loose/<id>/`).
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

/// Whether the first folder of `rel` is `top`, in any case.
fn is_top(rel: &Path, top: &str) -> bool {
    rel.components()
        .next()
        .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(top))
}

/// Whether `rel`, a path below the `mods/` mount, is the handling table ([`staged::HANDLING`]).
fn is_handling(rel: &[String]) -> bool {
    rel.len() == staged::HANDLING.len()
        && rel
            .iter()
            .zip(staged::HANDLING)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Whether the component's files go in the package (a ready vise-vfs or carloader folder, the
/// files of an OASIS independent car, or resources rebuilt for it).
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
                    | Format::MountedFiles
                    | Format::LoaderExt
                    | Format::VisePackage
                    | Format::OasisIndependent
            ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::files::Memory;

    /// A loose add-on set with its pack's script (the Mustang GT3's layout): the script, the
    /// files below its folder it loads (not its `lib/`, not a picture) and the props beside the
    /// set, by their names.
    #[test]
    fn a_pack_s_script_with_its_sounds_and_props() {
        let host = Memory::new();
        let root = Path::new("p");
        let addon = root.join("mods").join("stream").join("addon");
        for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
            host.put(&addon.join(format!("kiki_a{s}")), b"RSC8....".as_slice());
        }
        host.put(&addon.join("mtdb.ztyp"), b"RSC8....".as_slice());
        host.put(&addon.join("mtdb_needle.zdr"), b"RSC8....".as_slice());
        let scripts = root.join("scripts");
        host.put(&scripts.join("kiki_a.luau"), "--!nocheck\n");
        let sounds = scripts.join("sounds");
        host.put(&sounds.join("a").join("idle.wav"), b"RIFF".as_slice());
        host.put(&sounds.join("kiki").join("a.png"), b"PNG".as_slice());
        host.put(&scripts.join("lib").join("x.wav"), b"RIFF".as_slice());
        host.put(&root.join("plugins").join("kiki_a.asi"), b"MZ".as_slice());
        let pack = scan::scan(&host, "kiki", root);
        let node = script(&host, &pack).unwrap();
        let names = |n: &[Named]| n.iter().map(|n| n.name.clone()).collect::<Vec<_>>();
        assert_eq!(node.folder, short_folder("kiki"));
        assert_eq!(names(&node.scripts), ["kiki_a.luau"]);
        assert_eq!(names(&node.assets), ["sounds/a/idle.wav"]);
        assert_eq!(names(&node.props), ["mtdb.ztyp", "mtdb_needle.zdr"]);

        let bare = Memory::new();
        bare.put(&addon.join("kiki_a.zft"), b"RSC8....".as_slice());
        assert_eq!(script(&bare, &scan::scan(&bare, "kiki", root)), None);
    }
}
