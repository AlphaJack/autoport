//! Puts the copies in the game: their patches and edits applied to the game's stock tables, and every
//! file named for vise-vfs.

use std::collections::BTreeMap;
use std::fmt;

use vicerpf_cars::modpack::{cut, resource_file, virt_of};
use vicerpf_cars::write::read_loose;
use vicerpf_cars::{newcar, patch};
use vicerpf_core::rpf::Entry;

use super::{Error, Game, Install, Merged, PatchText, R, Stock, TABLE_TYPE, labels};
use crate::error;
use crate::files::Files;
use crate::ir::{Asset, Car, Named, Patch, TableRows};
use crate::names;
use crate::span::Span;
use crate::text::short_list;
use crate::vise::changeset::{CarFile, rename_paths};

/// A stock entry to change by other means than a vicerpf patch: s21 cars' shared tables
/// (`s21cars.rs`).
pub struct Edit {
    pub at: Target,
    /// The virtual block's size after the change.
    pub virt: Virt,
    /// The new decoded bytes from the old.
    pub apply: Apply,
}

/// How an [`Edit`] makes the new decoded bytes from the old.
pub type Apply = Box<dyn FnOnce(&[u8]) -> Result<Vec<u8>, crate::write::s21build::Error>>;

impl fmt::Debug for Edit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Edit")
            .field("at", &self.at)
            .field("virt", &self.virt)
            .finish_non_exhaustive()
    }
}

/// The entry an [`Edit`] changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Game file, nested archive's key (0: the file's own entries), entry key; of several entries
    /// by that key, the table (type 11) is taken.
    pub file: String,
    pub archive: u64,
    pub key: u64,
    /// Its path as a vicerpf mod names it (`data.rpf/data/vehiclehandling.zmt`), when its name is
    /// known; else `0x<key>` names it. `stream/<name>` names the table by its file name alone, in
    /// whichever archive of the game holds it (a class sheet): `file` and `archive` are not read.
    pub path: Option<String>,
}

/// An [`Edit`]'s virtual block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Virt {
    Same,
    /// The whole entry (s21build's resources with `virt` = their length).
    All,
    Given(u64),
}

/// Puts `cars` in the game with their decoded `rows`, each car's own.
///
/// Each car is a [`copy`](super::copy), or a vicerpf mod's own files in the same layout. Their
/// `rows` are applied to the game's tables, in order, then `edits`, and every file is named for
/// vise-vfs.
///
/// # Errors
/// A table is missing, or a patch or an edit does not apply.
pub fn install(
    game: &mut Game,
    cars: &[&BTreeMap<String, Vec<u8>>],
    rows: &[Vec<TableRows>],
    edits: Vec<Edit>,
) -> R<Install> {
    let mut merged = Merged {
        edits,
        ..Merged::default()
    };
    for r in rows {
        merged.add(r);
    }
    installed(game, cars, Tables::Changed, merged)
}

/// As [`install`], for `cars` with their rows merged already (`shared::merge`).
///
/// Their assets, as
/// a vicerpf mod's files by their path in it, give the rest (new cars' data files, streamed
/// files, stock or new by the game's names).
///
/// # Errors
/// As [`install`], or an asset does not read.
pub fn install_merged(game: &mut Game, cars: &[Car], merged: Merged) -> R<Install> {
    let files = cars
        .iter()
        .map(|c| read_assets(game.files(), &c.assets))
        .collect::<R<Vec<_>>>()?;
    installed(
        game,
        &files.iter().collect::<Vec<_>>(),
        Tables::Changed,
        merged,
    )
}

/// The bytes of `assets` that are files (`ir::Asset::File`), by name; the rest are no vicerpf
/// mod's files.
///
/// # Errors
/// A file does not read.
pub fn read_assets(fs: &dyn Files, assets: &[Named]) -> R<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for n in assets {
        if let Asset::File { path, offset, len } = &n.asset {
            let b = read_part(
                fs,
                path,
                Span {
                    at: *offset,
                    len: *len,
                },
            )
            .map_err(|e| Error::Dir(error::at(path)(e)))?;
            out.insert(n.name.clone(), b);
        }
    }
    Ok(out)
}

/// `len` bytes of the file at `path` from `offset`.
fn read_part(fs: &dyn Files, path: &std::path::Path, span: Span<u64>) -> std::io::Result<Vec<u8>> {
    let Span { at: offset, len } = span;
    let len = usize::try_from(len)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    fs.read_at(path, offset, len).map(Vec::from)
}

/// The add-on files of one car, as [`install`] gives them, without changing the game's tables
/// (their patches are the slow part, and the add-ons don't depend on them).
///
/// # Errors
/// As [`install`], but a patch is not checked.
pub fn addons(game: &mut Game, files: &BTreeMap<String, Vec<u8>>) -> R<BTreeMap<String, Vec<u8>>> {
    let mut i = installed(game, &[files], Tables::Untouched, Merged::default())?;
    Ok(i.addons.pop().unwrap_or_default())
}

/// Whether [`installed`] changes the game's tables.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tables {
    Changed,
    Untouched,
}

/// Where a streamed file `name` goes: a stock asset by name (models, `veh_core.zpt`) is replaced,
/// others, and those of the cars the mod adds (`added`), are new.
fn place_of(game: &mut Game, name: &str, added: &[String]) -> Place {
    let stem = name.split('.').next().unwrap_or(name);
    let car = stem
        .strip_suffix("_hi")
        .or_else(|| stem.strip_suffix("_mid"))
        .unwrap_or(stem);
    let new = added.iter().any(|c| c == car);
    let found = if new || stock_model(name) {
        None
    } else {
        game.streamed(name).ok()
    };
    match found {
        Some(s) if s.rsc.is_some() => Place::StockResource,
        Some(_) => Place::Stock,
        None if stock_model(name) => Place::Stock,
        None => Place::AddOn,
    }
}

fn installed(
    game: &mut Game,
    cars: &[&BTreeMap<String, Vec<u8>>],
    tables: Tables,
    merged: Merged,
) -> R<Install> {
    let mut out = Install::default();
    // stock entries changed, by their path in the mod
    let mut stock: BTreeMap<String, Stock> = BTreeMap::new();
    let meta = format!("{}/", newcar::METADATA);
    for files in cars {
        let mut addons = BTreeMap::new();
        let added = files
            .get(&newcar::content_file())
            .map_or_else(Vec::new, |b| newcar::cars_added(b));
        for (path, bytes) in *files {
            if path.strip_ext(patch::SUFFIX).is_some() {
                // read into the cars' rows: `merged.patches`
            } else if path.starts_with(names::LANG) {
                // read into the cars' rows: `merged.labels`
                if names::text_table(path).is_none() {
                    out.left_out
                        .push(format!("{path}: {}", labels::ONLY_GLOBAL));
                }
            } else if let Some(rest) = path.strip_prefix(&meta)
                && let Some((car, file)) = rest.split_once('/')
            {
                // `.like` says which stock entry it is like; vise-vfs gets the type from the name
                if let Some(stem) = file.strip_ext(".zmt") {
                    let mut b = bytes.clone();
                    rename_paths(&mut b, car);
                    addons.insert(
                        format!("{}.zmt", CarFile { car, file: stem }.loose_name()),
                        b,
                    );
                }
            } else if let Some(name) = path.strip_prefix(names::STREAM) {
                let name = name.rsplit('/').next().unwrap_or(name).to_owned();
                let place = place_of(game, &name, &added);
                if let Some(why) = refused(&name, bytes, place) {
                    out.left_out.push(format!("{path}: {why}"));
                    continue;
                }
                if place == Place::AddOn {
                    addons.insert(name, bytes.clone());
                } else {
                    out.tables.insert(name, bytes.clone());
                }
            } else if let Some(new) = path.strip_suffix(names::LIKE)
                && let Some((name, b)) = like_entry(game, new, files, bytes, &mut out.left_out)
            {
                addons.insert(name, b);
            }
            // any other file: read into the cars' rows, `merged.whole`
        }
        out.addons.push(addons);
    }
    if tables == Tables::Changed {
        for (path, bytes, virt) in merged.whole {
            replace_whole(game, &mut stock, &path, &bytes, virt, &mut out.left_out);
        }
        let mut labels = labels::Labels::default();
        for (car, given) in merged.labels.into_iter().enumerate() {
            for (language, table, l) in given {
                labels.add(
                    car,
                    labels::Text {
                        language: &language,
                        table: &table,
                    },
                    l,
                    &mut out.left_out,
                );
            }
        }
        labels.apply(game, &mut stock, &mut out)?;
        for e in merged.edits {
            game.edit(&mut stock, e)?;
        }
        // after the edits, whose merges expect the stock layout
        game.patch(&mut stock, merged.patches)?;
        finish(&stock, &mut out)?;
    }
    Ok(out)
}

/// A stock entry replaced whole by a mod's file `path` (`bytes` decoded, `virt` its virtual size
/// or 0 for the stock's): the higher priority mod's (the first) is kept; a path the game doesn't
/// have is logged.
fn replace_whole(
    game: &mut Game,
    stock: &mut BTreeMap<String, Stock>,
    path: &str,
    bytes: &[u8],
    virt: u64,
    left_out: &mut Vec<String>,
) {
    if stock.contains_key(path) {
        left_out.push(format!(
            "{path}: replaced whole by a higher priority mod too, whose entry is kept"
        ));
        return;
    }
    // an entry the game doesn't have by that path is left out, not the other mods' entries
    let mut s = match game.stock(path) {
        Ok(s) => s,
        Err(e) => {
            left_out.push(format!("{path}: no entry of the game by that path: {e}"));
            return;
        }
    };
    s.bytes = bytes.to_vec();
    if virt > 0 {
        s.virt = virt;
    }
    stock.insert(path.to_owned(), s);
}

/// A vicerpf mod's new entry `new` among `files`, made like the stock entry its `<new>.like`
/// (`like`) names: an add-on file by its name. vise-vfs reads a resource's sizes from its `RSC8`
/// head; a resource without one gets the stock entry's ([`headless`]). Left out: a raw one whose
/// split fails its checks, one the game has no `like` entry for, and one of another type.
fn like_entry(
    game: &mut Game,
    new: &str,
    files: &BTreeMap<String, Vec<u8>>,
    like: &[u8],
    left_out: &mut Vec<String>,
) -> Option<(String, Vec<u8>)> {
    let Some(bytes) = files.get(new) else {
        left_out.push(format!(
            "{new}{}: left out; no {new} beside it",
            names::LIKE
        ));
        return None;
    };
    let like = String::from_utf8_lossy(like);
    let like = like.trim();
    let at = if like.contains('/') {
        like.to_owned()
    } else {
        let dir = new.rsplit_once('/').map_or("", |(d, _)| d);
        format!("{dir}/{like}")
    };
    let stock = match game.stock(&at) {
        Ok(s) => s,
        Err(e) => {
            left_out.push(format!("{new}: left out; made like {at}: {e}"));
            return None;
        }
    };
    let ext = |p: &str| p.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    if ext(new) != ext(&at) {
        left_out.push(format!(
            "{new}: left out; not of the type of {at}, which it is made like"
        ));
        return None;
    }
    let name = new.rsplit('/').next().unwrap_or(new).to_owned();
    if stock.rsc.is_none() || read_loose(bytes).is_ok() {
        return Some((name, bytes.clone()));
    }
    match headless(stock, bytes, new) {
        Ok(b) => Some((name, b)),
        Err(e) => {
            left_out.push(format!(
                "{new}: left out; a resource with no RSC8 head, whose blocks it can't part as {at}'s: {e}"
            ));
            None
        }
    }
}

/// A new resource `bytes` with no `RSC8` head as a loose file, under the head of the stock entry it
/// is made like (`stock`): a sized file (`VRES`) gives its own sizes; a raw one keeps the stock
/// entry's physical length, the rest being its virtual block ([`raw_virt`]). `name` is its path.
pub(super) fn headless(mut stock: Stock, bytes: &[u8], name: &str) -> R<Vec<u8>> {
    let (virt, body) = resource_file(bytes.to_vec());
    stock.virt = virt.map_or_else(|| raw_virt(&stock.entry, &body, name), Ok)?;
    stock.bytes = body;
    stock.loose()
}

/// Where a resource's virtual block is mapped: a pointer into it is this plus an offset.
const VIRTUAL_BASE: u64 = 0x5000_0000;
/// Where its physical block is mapped.
const PHYSICAL_BASE: u64 = 0x6000_0000;
/// The addresses each block's base starts.
const BLOCK_SPAN: u64 = 0x1000_0000;
/// The bytes of a pointer.
const POINTER: usize = 8;

/// The virtual block of a raw resource `body` over the stock entry `stock` (0: the stock entry's
/// sizes), by vicerpf's rule (`modpack::virt_of`): the physical block keeps its length and the rest
/// is virtual. Nothing in a raw file says where its blocks part, so when its length is not the stock
/// entry's and there is a physical block the split is checked: every pointer in the virtual block
/// points inside its block, and no part lies across two memory blocks (vicerpf's `cut`).
fn raw_virt(stock: &Entry, body: &[u8], name: &str) -> R<u64> {
    let virt = virt_of(stock, body.len()).map_err(Error::Vicerpf)?;
    let same = usize::try_from(stock.size).is_ok_and(|size| size == body.len());
    if stock.virt == 0 || stock.size == stock.virt || same {
        return Ok(virt);
    }
    if let Some((at, target)) = stray_pointer(body, virt) {
        return Err(Error::StrayPointer { at, target });
    }
    let kind = name
        .rsplit_once('.')
        .and_then(|(_, ext)| ext.get(1..))
        .unwrap_or_default()
        .to_ascii_lowercase();
    cut(body, &kind, virt).map_or(Ok(virt), |why| Err(Error::Cut(why)))
}

/// The first pointer in the virtual block of `body` (its first `virt` bytes) past the end of the
/// block it points into: (offset, pointer).
fn stray_pointer(body: &[u8], virt: u64) -> Option<(usize, u64)> {
    let phys = u64::try_from(body.len()).ok()?.checked_sub(virt)?;
    let end = usize::try_from(virt).ok()?.min(body.len());
    body[..end]
        .as_chunks::<POINTER>()
        .0
        .iter()
        .enumerate()
        .find_map(|(i, word)| {
            let target = u64::from_le_bytes(*word);
            let inside = |(base, size): (u64, u64)| {
                target
                    .checked_sub(base)
                    .filter(|offset| *offset < BLOCK_SPAN)
                    .map(|offset| offset < size)
            };
            let outside = inside((VIRTUAL_BASE, virt)).or_else(|| inside((PHYSICAL_BASE, phys)));
            (outside == Some(false)).then_some((i * POINTER, target))
        })
}

/// What a mod's `stream/` file is in place of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// A stock file that is a resource.
    StockResource,
    /// Another stock file.
    Stock,
    /// No stock file: it is new.
    AddOn,
}

/// Why vise-vfs refuses the mod's `stream/` file `name`, if it does: a raw `.zmt` (no RSC8
/// head) in place of a stock resource (VISE 53b3ba98), or a raw add-on `.ztyp` or `.zcd`, whose
/// resource header it reads (e8d2627b).
pub(super) fn refused(name: &str, bytes: &[u8], place: Place) -> Option<&'static str> {
    let (_, ext) = name.rsplit_once('.')?;
    let raw = || read_loose(bytes).is_err();
    let ext = ext.to_ascii_lowercase();
    match ext.as_str() {
        "zmt" if place == Place::StockResource && raw() => {
            Some("raw (no RSC8 head) in place of a stock resource, which vise-vfs refuses")
        }
        "ztyp" | "zcd" if place == Place::AddOn && raw() => {
            Some("raw add-on (no RSC8 head), which vise-vfs can't read")
        }
        _ => None,
    }
}

/// An entry of the game by its key: `key` of `file`'s nested archive `archive` (0: the file's own
/// entries).
#[derive(Debug, Clone, Copy)]
pub struct Keyed<'a> {
    pub file: &'a str,
    pub archive: u64,
    pub key: u64,
}

impl Game {
    /// The entry `key` of `file`'s nested archive `archive` (0: the file's own entries), of type
    /// `ty`, or with no type given the table (type 11) before others: (archive, entry).
    ///
    /// # Errors
    /// The game has no such archive or entry.
    pub fn keyed(&mut self, at: Keyed<'_>, ty: Option<u8>) -> R<(usize, Entry)> {
        let Keyed { file, archive, key } = at;
        let all = self.index.of(&mut self.archives, file)?;
        let archives = &self.archives;
        let want = format!("/{archive:016x}");
        let a = all
            .iter()
            .map(|(a, _)| *a)
            .find(|a| {
                let label = archives.label(*a);
                if archive == 0 {
                    !label.contains('/')
                } else {
                    label.ends_with(&want)
                }
            })
            .ok_or_else(|| Error::NoNested(format!("{file}/{archive:016x}")))?;
        let mut found: Vec<&Entry> = all
            .iter()
            .filter(|(x, e)| *x == a && e.name == key && ty.is_none_or(|t| e.ty == Some(t)))
            .map(|(_, e)| e)
            .collect();
        found.sort_by_key(|e| e.ty != Some(TABLE_TYPE));
        let e = found
            .first()
            .ok_or_else(|| Error::NoEntry(format!("{file}/{key:016x}")))?;
        Ok((a, (*e).clone()))
    }

    /// Applies vicerpf patches `(table, text, patch path)` to their tables in `stock`: the entry an
    /// edit changed already, else the stock one.
    fn patch(&mut self, stock: &mut BTreeMap<String, Stock>, patches: Vec<Patch>) -> R<()> {
        for (target, text, path) in patches {
            let s = self.stock(&target)?;
            let at = stock
                .iter()
                .find(|(_, x)| {
                    x.archive == s.archive
                        && x.entry.name == s.entry.name
                        && x.entry.ty == s.entry.ty
                })
                .map_or_else(|| target.clone(), |(p, _)| p.clone());
            let name = target.rsplit('/').next().unwrap_or(&target);
            stock.entry(at).or_insert(s).patch(
                PatchText {
                    text: &text,
                    at: &path,
                },
                name,
            )?;
        }
        Ok(())
    }

    /// Applies `e` to its entry in `stock` (read from the game the first time).
    fn edit(&mut self, stock: &mut BTreeMap<String, Stock>, e: Edit) -> R<()> {
        let t = &e.at;
        let (archive, entry) = match t
            .path
            .as_deref()
            .and_then(|p| p.strip_prefix(names::STREAM))
        {
            Some(name) => {
                let s = self.streamed(name)?;
                (s.archive, s.entry)
            }
            None => self.keyed(
                Keyed {
                    file: &t.file,
                    archive: t.archive,
                    key: t.key,
                },
                None,
            )?,
        };
        let archives = &self.archives;
        let same = |s: &Stock| {
            s.archive == archive && s.entry.name == entry.name && s.entry.ty == entry.ty
        };
        let path = if let Some(p) = stock.iter().find(|(_, s)| same(s)).map(|(p, _)| p.clone()) {
            p
        } else {
            // an untyped entry of an archive without a type column has no extension
            let ext = entry
                .ty
                .and_then(|ty| archives.ext(ty))
                .map_or_else(String::new, |x| format!(".{x}"));
            let path = t
                .path
                .clone()
                .unwrap_or_else(|| format!("{}/{:016x}/0x{:016x}{ext}", t.file, t.archive, t.key));
            stock.insert(path.clone(), Stock::read(archives, archive, &entry)?);
            path
        };
        if let Some(s) = stock.get_mut(&path) {
            s.bytes = (e.apply)(&s.bytes).map_err(|error| Error::S21 {
                path: path.clone(),
                error,
            })?;
            // only a resource has a virtual block
            match e.virt {
                _ if s.rsc.is_none() => {}
                Virt::Same => {}
                Virt::All => s.virt = s.bytes.len() as u64,
                Virt::Given(v) => s.virt = v,
            }
        }
        Ok(())
    }
}

/// The changed stock tables of [`install`], named for the package and for byte ranges.
fn finish(stock: &BTreeMap<String, Stock>, out: &mut Install) -> R<()> {
    let mut resized = Vec::new();
    for (path, s) in stock {
        let name = path.rsplit('/').next().unwrap_or(path).to_owned();
        let bytes = s.loose()?;
        // every language's table has one name: each by its own path only
        if let Some(over) = labels::override_path(path) {
            out.overrides.insert(over, bytes);
        } else if name.contains('.') {
            tables(path, bytes, out);
        } else if let Some(rel) = &s.rel {
            out.overrides.insert(rel.clone(), bytes);
        } else {
            out.left_out.push(format!(
                "{path}: no name or type to stage it by: byte ranges, and its game file whole when small"
            ));
        }
        if s.virt == s.entry.virt {
            out.changed
                .push((s.archive, s.entry.clone(), s.bytes.clone()));
        } else {
            resized.push(path.as_str());
        }
    }
    out.left_out.extend(resized_lines(&resized));
    Ok(())
}

/// The lines for the tables at `paths` left out of byte ranges, one per file name: every
/// language's `global.zldbmt` is one line, with the archives it is in.
fn resized_lines(paths: &[&str]) -> Vec<String> {
    let mut by_name: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for path in paths {
        let (archive, name) = path.rsplit_once('/').unwrap_or(("", path));
        by_name.entry(name).or_default().push(archive.to_owned());
    }
    by_name
        .into_iter()
        .map(|(name, archives)| {
            let subject = match archives.as_slice() {
                [one] if one.is_empty() => name.to_owned(),
                [one] => format!("{one}/{name}"),
                many => format!("{name} in {} archives ({})", many.len(), short_list(many)),
            };
            format!("{subject}: not as byte ranges, its virtual block changes size")
        })
        .collect()
}

/// A changed stock table `path` under its file name, and under its path in `data.rpf`.
fn tables(path: &str, bytes: Vec<u8>, out: &mut Install) {
    let name = path.rsplit('/').next().unwrap_or(path);
    // a path by name only: vise-vfs's loose mount opens files by path
    if let Some(rest) = path.strip_prefix("data.rpf/")
        && !rest.contains(".rpf/")
        && !name.starts_with("0x")
    {
        out.overrides
            .insert(format!("platform/{rest}"), bytes.clone());
    }
    out.tables.insert(name.to_owned(), bytes);
}

/// A path whose extension may be taken off.
pub(super) trait StripExt {
    /// The path with its extension `ext` (any case) taken off.
    fn strip_ext(&self, ext: &str) -> Option<&str>;
}

impl StripExt for str {
    fn strip_ext(&self, ext: &str) -> Option<&str> {
        let path = self;
        let n = path.len().checked_sub(ext.len())?;
        path.get(n..)?.eq_ignore_ascii_case(ext).then(|| &path[..n])
    }
}

/// A model of the game: `<stock car>[_hi|_mid].<ext>`.
pub(super) fn stock_model(file: &str) -> bool {
    let stem = file.split('.').next().unwrap_or(file);
    let car = stem
        .strip_suffix("_hi")
        .or_else(|| stem.strip_suffix("_mid"))
        .unwrap_or(stem);
    crate::game::stock::is_stock(car)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_left_out_are_one_line_per_name() {
        let langs = [
            "american",
            "brazilian",
            "french",
            "german",
            "italian",
            "polish",
            "russian",
        ];
        let mut paths: Vec<String> = langs
            .iter()
            .map(|l| format!("data.rpf/data/lang/{l}_final.rpf/global.zldbmt"))
            .collect();
        paths.push("packs.rpf/v.rpf/lights_and_vehicleinfo.zmt".into());
        let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
        assert_eq!(
            resized_lines(&refs),
            [
                "global.zldbmt in 7 archives (data.rpf/data/lang/american_final.rpf, \
                 data.rpf/data/lang/brazilian_final.rpf, data.rpf/data/lang/french_final.rpf, \
                 data.rpf/data/lang/german_final.rpf, data.rpf/data/lang/italian_final.rpf, \
                 data.rpf/data/lang/polish_final.rpf and 1 more): not as byte ranges, its \
                 virtual block changes size",
                "packs.rpf/v.rpf/lights_and_vehicleinfo.zmt: not as byte ranges, its virtual \
                 block changes size",
            ]
        );
    }
}
