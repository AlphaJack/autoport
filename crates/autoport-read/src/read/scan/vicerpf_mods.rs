//! vicerpf's mods: a `vicerpf-mod.json` folder, an installer's `modifs.zip` made from vicerpf's
//! `car copy`, and the Multivia's `MVP1` build recipe over it.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::names::{ext, folder_label, model_stem, stock_or_part};
use super::walk::ancestor_named;
use super::{COPY, ReadError};
use crate::model::{CarCopy, Component, CopySource, Pack, PackError, Refusal, Support};
use crate::read::formats::{mvp1, vicerpf};
use autoport_ir::files::{Files, Located as _, files_under};
use autoport_ir::ir::Format;
use autoport_ir::ir::installer::Make;
use autoport_ir::ir::recipe::Build;

/// Largest file read whole to sniff a build recipe.
const MAX_BUILD_RECIPE: u64 = 64 << 20;

/// The Multivia's `MVP1`: an add-on built over vicerpf's `car copy` output of stock bikes.
pub(super) fn read_build_recipe(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    if fs.meta(f).map_or(true, |m| m.len > MAX_BUILD_RECIPE) {
        return pack.errors.push(PackError::TooBig(f.to_path_buf()));
    }
    let read = fs.read(f).map_err(ReadError::Io).and_then(|b| {
        let listed = vicerpf::build_recipe(&b).map_err(ReadError::Vicerpf)?;
        Ok((listed, mvp1::decode(&b)))
    });
    let (r, recipe) = match read {
        Ok(read) => read,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let mut c = Component::new(Format::BuildRecipe, f.to_path_buf(), folder_label(pack, f));
    c.adds.extend(r.car());
    c.notes.push(format!(
        "{} files of a vicerpf mod, built from vicerpf's `car copy` of {} and the recipe",
        r.files,
        r.donors.join(" and ")
    ));
    let shown = f.parent().and_then(|d| installer_shown(fs, d));
    c.support = match (r.car(), r.donors.first(), recipe) {
        (Some(car), Some(donor), Ok(recipe)) => {
            c.copy = Some(CarCopy {
                shown: shown.unwrap_or_else(|| car.clone()),
                name: car,
                donor: Some(donor.clone()),
                source: CopySource::Recipe(Arc::new(Build {
                    donors: r.donors.clone(),
                    stock: r.stock.clone(),
                    recipe,
                })),
            });
            Support::Planned(COPY)
        }
        // its body lists its files but does not read whole
        (Some(_), Some(_), Err(e)) => Support::Refused(e.into()),
        _ => Support::Refused(Refusal::NoRecipeCar),
    };
    pack.components.push(c);
}

/// What an installer script in `dir` passes to `car copy` as `--shown` (the Multivia's
/// `install.ps1`: `'--shown', 'Principe Multivia 1200'`): the copies' shown name, which the recipe's
/// checksums include.
fn installer_shown(fs: &dyn Files, dir: &Path) -> Option<String> {
    const FLAG: &str = "--shown";
    fs.list(dir)
        .ok()?
        .into_iter()
        .filter(|p| ext(p) == "ps1")
        .flat_map(|p| fs.read_string(&p))
        .find_map(|t| {
            let rest = &t[t.find(FLAG)? + FLAG.len()..];
            let rest = rest.trim_start_matches(['\'', '"', ',', ' ']);
            let end = rest.find(['\'', '"'])?;
            Some(rest[..end].to_owned()).filter(|s| !s.is_empty())
        })
}

/// Largest manifest or list read from a vicerpf mod.
const MAX_LIST: u64 = 1 << 20;
/// Bytes read of an installer's zip entry at most.
const MAX_ENTRY: u64 = 256 << 20;

/// A manifest's text, read within [`MAX_LIST`].
pub(super) fn manifest_text(fs: &dyn Files, f: &Path) -> Result<String, ReadError> {
    match fs.meta(f) {
        Ok(m) if m.len <= MAX_LIST => fs.read_string(f).map_err(ReadError::Io),
        Ok(_) => Err(ReadError::TooBig),
        Err(e) => Err(ReadError::Io(e)),
    }
}

/// A vicerpf mod's `vicerpf-mod.json`, read within [`MAX_LIST`].
fn vicerpf_manifest(fs: &dyn Files, f: &Path) -> Result<vicerpf::Manifest, ReadError> {
    manifest_text(fs, f).and_then(|t| vicerpf::manifest(&t).map_err(ReadError::Vicerpf))
}

/// A vicerpf mod folder (`vicerpf-mod.json`), read as [`read_mod`] reads it.
pub(super) fn read_vicerpf(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let Some(dir) = f.parent() else { return };
    match vicerpf_manifest(fs, f) {
        Ok(m) => pack.components.push(read_mod(fs, dir, &m)),
        Err(e) => pack.errors.push(PackError::unread(f, e)),
    }
}

/// The vicerpf mod folder `dir` of the manifest `m` (its `vicerpf-mod.json`, or one made from its
/// layout). Only `stream/` replacements by stock name are vise-vfs files as they are; a mod with new
/// cars or entries of the game's archives is put in the game's tables at start, as a car copy is
/// (`copies.rs`). Vice City Studio's own folders are no entries; a mod made for its own vicerpf is
/// refused.
pub(super) fn read_mod(fs: &dyn Files, dir: &Path, m: &vicerpf::Manifest) -> Component {
    let files = files_under(fs, dir);
    let stream =
        (files.iter()).find_map(|x| ancestor_named(x, "stream").filter(|s| s.directly_in(dir)));
    let (studio, entries): (Vec<String>, Vec<String>) = (files.iter())
        .filter(|x| stream.as_ref().is_none_or(|s| !x.starts_with(s)))
        .filter_map(|x| Some(rel_name(x.strip_prefix(dir).ok()?)))
        .filter(|rel| !rel.eq_ignore_ascii_case(vicerpf::MANIFEST))
        .partition(|rel| vicerpf::studio_own(rel));
    let mut replaces = BTreeSet::new();
    let mut adds: BTreeSet<String> = m.cars.iter().map(|c| c.name.clone()).collect();
    for x in stream
        .as_deref()
        .map_or_else(Vec::new, |s| files_under(fs, s))
    {
        if let Some(model) = model_stem(&x).filter(|_| ext(&x) == "zft") {
            if stock_or_part(&model) {
                replaces.insert(model);
            } else {
                adds.insert(model);
            }
        }
    }
    let label = vicerpf_label(m);
    let addition = addition(fs, dir, &files);
    // only stock models by name: vise-vfs takes them as they are
    if let (Some(s), true, true, None) = (&stream, adds.is_empty(), entries.is_empty(), &addition) {
        let mut c = Component::new(Format::ViseStream, s.clone(), label);
        c.replaces = replaces.into_iter().collect();
        c.changes = super::stream::changes_of(&files_under(fs, s));
        c.notes.push(format!(
            "vicerpf mod `{}`: its stream/ files handed to VISE by name (needs VISE)",
            m.name
        ));
        return c;
    }
    let mut c = Component::new(Format::Vicerpf, dir.to_path_buf(), label);
    c.replaces = replaces.into_iter().collect();
    c.adds = adds.into_iter().collect();
    c.tables = tables_of(&entries);
    c.notes.push(mod_note(m, entries.len(), stream.is_some()));
    if !studio.is_empty() {
        c.notes.push(format!(
            "{} file(s) of Vice City Studio's own folders (its scripts, buttons and sources) left out",
            studio.len()
        ));
    }
    c.support = if let Some(a) = addition {
        Support::Refused(Refusal::StudioAdditions(a))
    } else if let Some(car) = m.cars.first() {
        c.copy = Some(CarCopy {
            name: car.name.clone(),
            shown: car.shown.clone(),
            donor: None,
            source: CopySource::ModFolder,
        });
        Support::Planned(COPY)
    } else {
        Support::Planned(GAME_ENTRIES)
    };
    c
}

/// The extension of the studio's changes of a game file.
const ADDITION: &str = "vcsadd";
/// The tags the studio's vicerpf reads at the end of a file, each 8 bytes and a u64.
const TAGS: [&[u8]; 3] = [b"VCSVIRT\0", b"VCSLIKE\0", b"VCSDEP\0\0"];
/// A tag's length with its u64.
const TAG: usize = 16;

/// The first of `files` of the mod folder `dir` made for Vice City Studio's own vicerpf ([`super::vice_city`]), as a path in
/// the folder: a `.vcsadd`, or a file ending in one of its tags.
pub(super) fn addition(fs: &dyn Files, dir: &Path, files: &[PathBuf]) -> Option<String> {
    let tagged = |f: &Path| {
        let len = fs.meta(f).map_or(0, |m| m.len);
        let tag = u64::try_from(TAG).ok()?;
        let at = len.checked_sub(tag)?;
        let tail = fs.read_at(f, at, TAG).ok()?;
        Some(TAGS.iter().any(|t| tail.starts_with(t)))
    };
    files
        .iter()
        .find(|f| {
            f.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(ADDITION))
                || tagged(f.as_path()) == Some(true)
        })
        .map(|f| {
            f.strip_prefix(dir)
                .unwrap_or(f)
                .to_string_lossy()
                .replace('\\', "/")
        })
}

/// `rel`, a path in a mod folder, as vicerpf names its files: `/` between its parts.
fn rel_name(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

/// What a vicerpf mod holds, for its notes.
fn mod_note(m: &vicerpf::Manifest, entries: usize, stream: bool) -> String {
    format!(
        "vicerpf mod `{}` for {}: {entries} entries of the game's archives{}",
        m.name,
        if m.build.is_empty() {
            "an unnamed build"
        } else {
            &m.build
        },
        if stream { ", plus stream/ files" } else { "" }
    )
}

/// A vicerpf mod's label: its first car's shown name, else the mod's name.
fn vicerpf_label(m: &vicerpf::Manifest) -> String {
    m.cars.first().map_or_else(
        || m.name.clone(),
        |c| {
            if c.shown.is_empty() {
                &c.name
            } else {
                &c.shown
            }
            .clone()
        },
    )
}

/// Why a vicerpf mod with no new car but entries of the game's archives waits.
const GAME_ENTRIES: &str = "its entries put in the game's tables at start";

/// Shared tables a vicerpf mod changes, by the names of its `*.patch.json` and entry files.
fn tables_of(entries: &[String]) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for e in entries {
        let name = e.rsplit('/').next().unwrap_or(e);
        if let Some(t) = name.strip_suffix(".zmt.patch.json") {
            out.insert(t.to_owned());
        }
    }
    out.into_iter().collect()
}

/// An installer's `modifs.zip` + `liste.txt` (Seat Leon): a vicerpf mod made at install time from
/// vicerpf's `car copy` of a stock car, the pack's diffs and stock entries of the game.
pub(super) fn read_vicerpf_installer(fs: &dyn Files, pack: &mut Pack, f: &Path, scripts: &str) {
    let mut entries: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let read = crate::read::unpack::zip_entries(fs, f, |name, is_dir, r| {
        if !is_dir {
            let mut b = Vec::new();
            io::Read::read_to_end(&mut io::Read::take(r, MAX_ENTRY), &mut b)
                .map_err(ReadError::Io)?;
            entries.insert(name.to_owned(), b);
        }
        Ok::<_, ReadError>(true)
    });
    let installer = read.and_then(|()| {
        let text = entries
            .get("liste.txt")
            .map(Vec::as_slice)
            .map(std::str::from_utf8)
            .and_then(Result::ok)
            .ok_or(ReadError::NoListe)?;
        vicerpf::installer(text, &entries).map_err(ReadError::Vicerpf)
    });
    let installer = match installer {
        Ok(i) => i,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    let manifest = installer
        .files
        .iter()
        .find_map(|l| match &l.make {
            Make::New(b) if l.path == "vicerpf-mod.json" => std::str::from_utf8(b).ok(),
            _ => None,
        })
        .and_then(|t| vicerpf::manifest(t).ok());
    let copy = vicerpf::car_copy(scripts);
    let mut c = Component::new(Format::Vicerpf, f.to_path_buf(), folder_label(pack, f));
    if let Some(m) = &manifest {
        c.adds.extend(m.cars.iter().map(|x| x.name.clone()));
        if let Some(x) = m.cars.first().filter(|x| !x.shown.is_empty()) {
            c.label.clone_from(&x.shown);
        }
    }
    if let Some((_, car)) = &copy
        && !c.adds.contains(car)
    {
        c.adds.push(car.clone());
    }
    let count = |k: fn(&Make) -> bool| installer.files.iter().filter(|l| k(&l.make)).count();
    let diffs = count(|m| matches!(m, Make::CopiedDiff(_)));
    let copied = count(|m| matches!(m, Make::Copied)) + diffs;
    c.notes.push(format!(
        "liste.txt: {} new files, {copied} from vicerpf's `car copy`{} ({diffs} with diffs), {} stock entries with diffs",
        count(|m| matches!(m, Make::New(_))),
        copy.as_ref().map_or_else(String::new, |(d, n)| format!(" {d} {n}")),
        count(|m| matches!(m, Make::StockDiff(_)))
    ));
    let entries: Vec<String> = installer.files.iter().map(|l| l.path.clone()).collect();
    c.tables = tables_of(&entries);
    // Built at start either way (`load/copies.rs`): over a car copy when its scripts make one,
    // else from the mod's own files.
    c.support = Support::Planned(COPY);
    if let Some((donor, car)) = copy {
        c.copy = Some(CarCopy {
            shown: manifest
                .as_ref()
                .and_then(|m| m.cars.iter().find(|x| x.name == car))
                .map_or_else(|| car.clone(), |x| x.shown.clone()),
            name: car,
            donor: Some(donor),
            source: CopySource::Liste(Arc::new(installer)),
        });
    }
    pack.components.push(c);
}
