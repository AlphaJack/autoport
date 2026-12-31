//! A pack's whole `game_common.dat581.rel` read as what it changes in the game's ([`Sounds`]).
//!
//! The packs that ship one (the V Cars packs 1.3, the Lamborghini Revuelto add-on)
//! keep every byte of the game's data, append their objects, copy the game's key lists they add
//! them to past the data's end (the index then points at the copy) and change a few bytes of the
//! game's objects in place. FORMATS.md -> "Sound banks".

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::fmt;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::audio::{
    self, ARCHIVE, ENTRY, FILE, Index, KEY_LIST, Key, KeyList, Keys, PLACE, Settings, ix,
};
use crate::files::Files;
use crate::game::{self, Archives, OpenError};
use crate::hash::name_hash;
use crate::ir::audio::{Edit, NameUse, Object, Sounds};
use crate::ir::{Asset, Car};

pub(crate) mod fold;

/// The bytes of a place, as an offset.
const PLACE_LEN: u32 = 4;

/// The game's file and a pack's.
#[derive(Debug)]
pub struct Pair<'a, T: ?Sized> {
    pub stock: &'a T,
    pub pack: &'a T,
}

// by hand: a derive would ask `T` to be `Copy` too
impl<T: ?Sized> Clone for Pair<'_, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Pair<'_, T> {}

/// Why a pack's file is not read as changes to the game's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unread {
    Io(std::io::ErrorKind),
    Settings(audio::Error),
    /// Its type, not the game's.
    Kind(u32),
    /// It changes the game's groups, names or places.
    Shared,
    /// This object of the game's is not in it.
    Gone(u32),
    /// This object of the game's moved, and is no key list.
    Moved(u32),
    /// This key list moved and is not the game's with objects added.
    List(u32),
    /// This object of its own lies amid the game's.
    Within(u32),
    /// This object of its own has no 64-bit name.
    NoLong(u32),
    /// This object of its own names past the name table.
    NameIndex(u32),
    /// It changes this object of the game's where it names another, or a key list in place.
    Place(u32),
    /// It changes the data before the first object.
    Head,
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Settings(e) => write!(f, "{e}"),
            Self::Kind(k) => write!(f, "of type {k}, not the game's"),
            Self::Shared => f.write_str("it changes the game's groups, names or places"),
            Self::Gone(k) => write!(f, "the game's object {k:08x} is not in it"),
            Self::Moved(k) => write!(f, "the game's object {k:08x} moved and is no key list"),
            Self::List(k) => write!(
                f,
                "its key list {k:08x} is not the game's with objects added"
            ),
            Self::Within(k) => write!(f, "its object {k:08x} lies amid the game's"),
            Self::NoLong(k) => write!(f, "its object {k:08x} has no 64-bit name"),
            Self::NameIndex(k) => write!(f, "its object {k:08x} names past the name table"),
            Self::Place(k) => write!(
                f,
                "it changes the game's object {k:08x} where it names another"
            ),
            Self::Head => f.write_str("it changes the data before the first object"),
        }
    }
}

/// What `files.pack` changes in `files.stock`, the game's file.
///
/// # Errors
/// It is not the game's with objects appended, key lists grown and bytes changed in place
/// ([`Unread`]).
pub fn diff(files: Pair<'_, Settings>) -> Result<Sounds, Unread> {
    shared(files)?;
    let stock_at = files.stock.by_short();
    let theirs = audio::key_set(&files.pack.short);
    if let Some(gone) = stock_at.keys().find(|k| !theirs.contains(k)) {
        return Err(Unread::Gone(*gone));
    }
    let ends = files.pack.extents();
    let by_long = files.pack.long_at();
    let mut objects = Vec::new();
    let mut by_at = BTreeMap::new();
    // in the order they lie in its file
    let mut own: Vec<Key<u32>> = (files.pack.short.iter())
        .filter(|k| !stock_at.contains_key(&k.key))
        .copied()
        .collect();
    own.sort_by_key(|k| k.at);
    for k in &own {
        if k.at < files.stock.end() {
            return Err(Unread::Within(k.key));
        }
        let end = ends.get(&k.at).copied().unwrap_or(k.at);
        by_at.insert(k.at, objects.len());
        objects.push(object(files.pack, *k, &(k.at..end), &by_long)?);
    }
    lists(
        files,
        &stock_at,
        &mut Found {
            by_at: &by_at,
            objects: &mut objects,
        },
    )?;
    for o in &mut objects {
        o.lists.sort_unstable();
    }
    let edits = edits(files)?;
    Ok(Sounds { objects, edits })
}

/// Checks that the pack keeps the game's parts that no object owns.
fn shared(files: Pair<'_, Settings>) -> Result<(), Unread> {
    let (s, p) = (files.stock, files.pack);
    if p.kind != s.kind {
        return Err(Unread::Kind(p.kind));
    }
    let kept = p.groups == s.groups
        && p.unread == s.unread
        && p.names.starts_with(&s.names)
        && p.named.starts_with(&s.named)
        && p.places
            .iter()
            .zip(&s.places)
            .all(|(a, b)| a.starts_with(b))
        && p.data.len() >= s.data.len();
    if kept { Ok(()) } else { Err(Unread::Shared) }
}

/// The pack's own object `key`, lying at `range` of its data.
fn object(
    pack: &Settings,
    key: Key<u32>,
    range: &Range<u32>,
    by_long: &BTreeMap<u32, u64>,
) -> Result<Object, Unread> {
    let bytes = pack
        .data
        .get(ix(range.start)..ix(range.end))
        .unwrap_or_default()
        .to_vec();
    let places = pack.places.each_ref().map(|p| audio::within(p, range));
    let mut named = Vec::new();
    for at in audio::within(&pack.named, range) {
        let index = audio::word_at(&bytes, ix(at)).and_then(|i| pack.names.get(ix(i)));
        let name = *index.ok_or(Unread::NameIndex(key.key))?;
        named.push(NameUse { at, name });
    }
    let long = *by_long.get(&key.at).ok_or(Unread::NoLong(key.key))?;
    Ok(Object {
        short: key.key,
        long,
        bytes,
        places,
        named,
        lists: Vec::new(),
    })
}

/// The pack's own objects, and which of them lies at each offset.
struct Found<'a> {
    by_at: &'a BTreeMap<u32, usize>,
    objects: &'a mut [Object],
}

/// The key lists the pack moved with its objects added: each added object gets the list.
fn lists(
    files: Pair<'_, Settings>,
    stock_at: &BTreeMap<u32, u32>,
    found: &mut Found<'_>,
) -> Result<(), Unread> {
    let (stock_ends, pack_ends) = (files.stock.extents(), files.pack.extents());
    let (stock_short, stock_long) = (files.stock.short_at(), files.stock.long_at());
    let (pack_short, pack_long) = (files.pack.short_at(), files.pack.long_at());
    for k in &files.pack.short {
        let Some(&was) = stock_at.get(&k.key) else {
            continue;
        };
        if was == k.at {
            continue;
        }
        if files.stock.kind_at(was) != Some(KEY_LIST) {
            return Err(Unread::Moved(k.key));
        }
        let index = Index {
            short: &stock_short,
            long: &stock_long,
        };
        let old = list_at(files.stock, was, &stock_ends, index);
        let index = Index {
            short: &pack_short,
            long: &pack_long,
        };
        let new = list_at(files.pack, k.at, &pack_ends, index);
        let (Some(old), Some(new)) = (old, new) else {
            return Err(Unread::List(k.key));
        };
        let added = grown(Pair {
            stock: &old,
            pack: &new,
        })
        .ok_or(Unread::List(k.key))?;
        for at in added {
            let object = found.by_at.get(&at).and_then(|&i| found.objects.get_mut(i));
            object.ok_or(Unread::List(k.key))?.lists.push(k.key);
        }
    }
    Ok(())
}

/// The key list at `at` of `s`.
fn list_at(s: &Settings, at: u32, ends: &BTreeMap<u32, u32>, index: Index<'_>) -> Option<KeyList> {
    let end = *ends.get(&at)?;
    KeyList::read(s.data.get(ix(at)..ix(end))?, index)
}

/// The offsets of the records the pack's list has that the game's has not; `None` when it
/// misses one of the game's, or holds keys of the other width.
fn grown(lists: Pair<'_, KeyList>) -> Option<Vec<u32>> {
    match (&lists.stock.keys, &lists.pack.keys) {
        (Keys::Short(old), Keys::Short(new)) => added(Pair {
            stock: old.as_slice(),
            pack: new.as_slice(),
        }),
        (Keys::Long(old), Keys::Long(new)) => added(Pair {
            stock: old.as_slice(),
            pack: new.as_slice(),
        }),
        _ => None,
    }
}

fn added<K: Ord + Copy>(keys: Pair<'_, [Key<K>]>) -> Option<Vec<u32>> {
    let had = audio::key_set(keys.stock);
    let has = audio::key_set(keys.pack);
    had.is_subset(&has).then(|| {
        (keys.pack.iter())
            .filter(|k| !had.contains(&k.key))
            .map(|k| k.at)
            .collect()
    })
}

/// The bytes the pack changes in the game's objects, each run within one object, away from its
/// places and outside key lists.
fn edits(files: Pair<'_, Settings>) -> Result<Vec<Edit>, Unread> {
    let ends = files.stock.extents();
    let key_at = files.stock.short_at();
    let theirs = files
        .pack
        .data
        .get(..files.stock.data.len())
        .unwrap_or_default();
    let mut out = Vec::new();
    for run in runs(Pair {
        stock: files.stock.data.as_slice(),
        pack: theirs,
    }) {
        let mut from = run.start;
        while from < run.end {
            let at = u32::try_from(from).unwrap_or(u32::MAX);
            let Some((&start, &end)) = ends.range(..=at).next_back() else {
                return Err(Unread::Head);
            };
            let to = run.end.min(ix(end));
            let key = key_at.get(&start).copied().unwrap_or_default();
            let span = at..u32::try_from(to).unwrap_or(u32::MAX);
            if files.stock.kind_at(start) == Some(KEY_LIST) || touches(files.stock, &span) {
                return Err(Unread::Place(key));
            }
            out.push(Edit {
                object: key,
                at: at - start,
                bytes: theirs.get(from..to).unwrap_or_default().to_vec(),
            });
            from = to;
        }
    }
    Ok(out)
}

/// Whether a place of `s` (a word) overlaps `span` of the data.
fn touches(s: &Settings, span: &Range<u32>) -> bool {
    let from = (span.start.saturating_add(PLACE)).saturating_sub(PLACE_LEN - 1);
    let to = span.end.saturating_add(PLACE);
    s.places.iter().chain([&s.named]).any(|list| {
        let first = list.partition_point(|&p| p < from);
        list.get(first).is_some_and(|&p| p < to)
    })
}

/// The runs of bytes where the pack's differ from the game's, up to the shorter's end.
fn runs(bytes: Pair<'_, [u8]>) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    let differ = bytes
        .stock
        .iter()
        .zip(bytes.pack)
        .enumerate()
        .filter(|(_, (a, b))| a != b);
    for (i, _) in differ {
        match out.last_mut() {
            Some(r) if r.end == i => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    out
}

/// Reads each car's whole [`FILE`] (its asset `name`, `overrides/<FILE>`) against the game's, `stock`:
/// what it changes goes on the car ([`Car::audio`]) and the file is no longer staged. A file that
/// does not read stays whole, and a line says why. Of a file that adds objects, the changes in
/// place are left out: they are the game's it was made over. A file several components stage (the V Cars
/// packs' chosen copy) is read once.
pub(crate) fn fill(fs: &dyn Files, cars: &mut [Car], stock: &Settings, name: &str) -> Vec<String> {
    let mut read: BTreeMap<PathBuf, Result<Sounds, Unread>> = BTreeMap::new();
    let mut log = Vec::new();
    for car in cars.iter_mut() {
        let Some(i) = car.assets.iter().position(|n| n.name == name) else {
            continue;
        };
        let Some(Asset::File {
            path, offset: 0, ..
        }) = car.assets.get(i).map(|n| &n.asset)
        else {
            continue;
        };
        let got = match read.entry(path.clone()) {
            Entry::Occupied(o) => o.into_mut(),
            Entry::Vacant(v) => {
                let mut got = sounds(fs, path, stock);
                match &mut got {
                    Err(e) => log.push(format!("{}: its {FILE} stays whole; {e}", car.from.name())),
                    // made over a game another pack had changed (the Revuelto's over the Ducati
                    // sound pack's): those are the other pack's to make
                    Ok(s) if !s.objects.is_empty() && !s.edits.is_empty() => {
                        log.push(format!(
                            "{}: {} change(s) in place in its {FILE} left out, as the game's it was made over",
                            car.from.name(),
                            s.edits.len()
                        ));
                        s.edits.clear();
                    }
                    Ok(_) => {}
                }
                v.insert(got)
            }
        };
        if let Ok(s) = got {
            car.audio = Some(s.clone());
            car.assets.remove(i);
        }
    }
    log
}

fn sounds(fs: &dyn Files, path: &Path, stock: &Settings) -> Result<Sounds, Unread> {
    let bytes = fs.read(path).map_err(|e| Unread::Io(e.kind()))?;
    let pack = audio::read(&bytes).map_err(Unread::Settings)?;
    diff(Pair { stock, pack: &pack })
}

/// Why the game's file is not read.
#[derive(Debug)]
pub enum Stock {
    Open(OpenError),
    Game(game::Error),
    Settings(audio::Error),
}

impl fmt::Display for Stock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e) => write!(f, "{e}"),
            Self::Game(e) => write!(f, "{e}"),
            Self::Settings(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Stock {}

/// The game's [`FILE`], from its archive in the game folder `dir`.
///
/// # Errors
/// The game or its archive does not open, or the file does not read ([`Stock`]).
pub(crate) fn stock(fs: &dyn Files, dir: &Path) -> Result<Settings, Stock> {
    let mut t = Archives::open(fs, dir).map_err(Stock::Open)?;
    let (archive, entry) = t.find(ARCHIVE, name_hash(ENTRY)).map_err(Stock::Game)?;
    let bytes = t.read_entry(archive, &entry).map_err(Stock::Game)?;
    audio::read(&bytes).map_err(Stock::Settings)
}
