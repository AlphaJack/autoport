//! One `game_common.dat581.rel` for the package (served whole as `overrides/<FILE>`): the game's,
//! with every pack's own sound objects ([`autoport_ir::ir::audio::Sounds`]) and each add-on's engine
//! sound.
//!
//! The game picks a vehicle's engine and exhaust sound by its model's 64-bit name hash among the
//! objects of type [`ENGINE`], through each loaded file's sorted index; a new model finds none and
//! gets a spare. So each add-on gets a copy of its donor's object under its own model's names,
//! in every key list the donor is in, as the V Cars packs add their cars' own. Byte ranges cannot
//! say this (an insertion moves what follows), so the file is rebuilt and served whole: the game's
//! data first, unchanged but for the packs' changes in place; then the objects appended, the key
//! lists they join copied past them with their records added in order, both indexes pointing at
//! the copies and sorted again. Where two packs disagree, the one first in load order is kept and
//! a line says so. FORMATS.md -> "Engine sound of new cars".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use vicerpf_core::hash::joaat;

use crate::write::package::OVERRIDES;
use autoport_ir::audio::{
    self, ENGINE, FILE, Index, KEY_LIST, Key, KeyList, Keys, Name, PLACE, Settings, ix,
};
use autoport_ir::files;
use autoport_ir::files::Host;
use autoport_ir::hash::name_hash;
use autoport_ir::ir::audio::{Edit, NameUse, Object, Sounds};

/// The file's name in the log.
const SHOWN: &str = "game_common.dat581.rel";
const WORD: usize = size_of::<u32>();

/// One pack's changes, and its name in the log.
#[derive(Debug, Clone, Copy)]
pub struct Source<'a> {
    pub label: &'a str,
    pub sounds: &'a Sounds,
}

/// An add-on model that takes a stock car's engine sound.
#[derive(Debug, Clone, Copy)]
pub struct Donor<'a> {
    pub model: &'a str,
    pub donor: &'a str,
}

/// The merged file, and lines for the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merged {
    pub settings: Settings,
    pub log: Vec<String>,
    /// How many add-ons got their donor's engine sound.
    pub copies: usize,
    /// The add-ons (lowercase) whose engine sound is in the file: their donor's copy, or an
    /// object of their own name.
    pub covered: Vec<String>,
}

/// The game's file `stock` with `packs`' changes (highest priority first) and an engine sound for
/// each of `donors` that has none of its own.
///
/// # Errors
/// The data grew past what an offset holds ([`audio::Error::Size`]).
pub fn merge(
    stock: &Settings,
    packs: &[Source<'_>],
    donors: &[Donor<'_>],
) -> Result<Merged, audio::Error> {
    let mut m = State::new(stock);
    m.edits(packs);
    m.objects(packs)?;
    for d in donors {
        m.copy(*d)?;
    }
    m.grow()?;
    m.s.short.sort_by_key(|k| audio::order(k.key));
    m.s.long.sort_by_key(|k| audio::order(k.key));
    Ok(Merged {
        settings: m.s,
        log: m.log,
        copies: m.copies,
        covered: m.covered,
    })
}

/// A record a key list gets: an object's names and offset.
#[derive(Debug, Clone, Copy)]
struct Added {
    short: u32,
    long: u64,
    at: u32,
}

/// An object's offset, and its copy's.
#[derive(Debug, Clone, Copy)]
struct Moved {
    from: u32,
    to: u32,
}

/// A pack's change in place, as it was kept.
#[derive(Debug)]
struct Claim<'a> {
    label: &'a str,
    edit: &'a Edit,
}

#[derive(Debug)]
struct State {
    s: Settings,
    /// Where each object ends, by its offset.
    ends: BTreeMap<u32, u32>,
    /// Each object's offset, by its 32-bit and its 64-bit name.
    short: BTreeMap<u32, u32>,
    long: BTreeMap<u64, u32>,
    /// The first index of each name of the name table.
    names: BTreeMap<Name, u32>,
    /// The key lists each object is in, by its offset.
    lists: BTreeMap<u32, Vec<u32>>,
    /// The records each key list gets, by its 32-bit name.
    pending: BTreeMap<u32, Vec<Added>>,
    log: Vec<String>,
    copies: usize,
    covered: Vec<String>,
}

impl State {
    fn new(stock: &Settings) -> Self {
        let s = stock.clone();
        let ends = s.extents();
        let mut names = BTreeMap::new();
        for (i, n) in s.names.iter().enumerate() {
            names
                .entry(*n)
                .or_insert_with(|| u32::try_from(i).unwrap_or(u32::MAX));
        }
        let lists = members(&s, &ends);
        Self {
            short: s.by_short(),
            long: s.by_long(),
            s,
            ends,
            names,
            lists,
            pending: BTreeMap::new(),
            log: Vec::new(),
            copies: 0,
            covered: Vec::new(),
        }
    }

    /// The packs' changes in place; of two that differ on a byte, the first's.
    fn edits(&mut self, packs: &[Source<'_>]) {
        let mut kept: BTreeMap<u32, Vec<Claim<'_>>> = BTreeMap::new();
        for p in packs {
            for e in &p.sounds.edits {
                let mine = kept.entry(e.object).or_default();
                if let Some(c) = mine.iter().find(|c| c.clashes(e)) {
                    let first = c.label;
                    self.log.push(format!(
                        "{SHOWN}: {first} and {} both change object {:08x} at +0x{:x}; {first}'s kept",
                        p.label, e.object, e.at
                    ));
                    continue;
                }
                if self.edit(e) {
                    mine.push(Claim {
                        label: p.label,
                        edit: e,
                    });
                } else {
                    self.log.push(format!(
                        "{}: its change of object {:08x} in {SHOWN} left out; the game's file has no such object or place",
                        p.label, e.object
                    ));
                }
            }
        }
    }

    /// Lays `e` over its object; false where the object is not there or `e` runs past its end.
    fn edit(&mut self, e: &Edit) -> bool {
        let Some((&start, &end)) = self
            .short
            .get(&e.object)
            .and_then(|a| self.ends.get_key_value(a))
        else {
            return false;
        };
        let from = ix(start).saturating_add(ix(e.at));
        let to = from.saturating_add(e.bytes.len());
        match self.s.data.get_mut(from..to) {
            Some(b) if to <= ix(end) => {
                b.copy_from_slice(&e.bytes);
                true
            }
            _ => false,
        }
    }

    /// The packs' own objects; one a pack adds again, the same, once.
    fn objects(&mut self, packs: &[Source<'_>]) -> Result<(), audio::Error> {
        let mut seen: BTreeMap<u32, (&str, &Object)> = BTreeMap::new();
        for p in packs {
            let mut again = 0usize;
            for o in &p.sounds.objects {
                match seen.get(&o.short) {
                    Some((_, had)) if *had == o => again += 1,
                    Some((first, _)) => self.log.push(format!(
                        "{SHOWN}: {first} and {} both add object {:08x}; {first}'s kept",
                        p.label, o.short
                    )),
                    None if self.short.contains_key(&o.short)
                        || self.long.contains_key(&o.long) =>
                    {
                        self.log.push(format!(
                            "{}: its object {:08x} left out of {SHOWN}; the game's has one of its name",
                            p.label, o.short
                        ));
                    }
                    None => {
                        seen.insert(o.short, (p.label, o));
                        self.append(o)?;
                    }
                }
            }
            if again > 0 {
                self.log.push(format!(
                    "{}: {again} of its objects in {SHOWN} added once, as another pack adds them too",
                    p.label
                ));
            }
        }
        Ok(())
    }

    /// A copy of `d.donor`'s engine object under `d.model`'s names, unless the model has one.
    fn copy(&mut self, d: Donor<'_>) -> Result<(), audio::Error> {
        let model = d.model.to_ascii_lowercase();
        let (short, long) = (joaat(&model), name_hash(&model));
        if self.short.contains_key(&short) || self.long.contains_key(&long) {
            self.log.push(format!(
                "{}: plays its own engine sound, from {SHOWN}",
                d.model
            ));
            self.covered.push(model);
            return Ok(());
        }
        let donor = joaat(&d.donor.to_ascii_lowercase());
        let found = self.short.get(&donor).copied();
        let Some(at) = found.filter(|&at| self.s.kind_at(at) == Some(ENGINE)) else {
            self.log.push(format!(
                "{}: no engine sound of {} added; {SHOWN} has no engine object of that name",
                d.model, d.donor
            ));
            return Ok(());
        };
        let range = at..self.ends.get(&at).copied().unwrap_or(at);
        let bytes = (self.s.data.get(ix(range.start)..ix(range.end)))
            .unwrap_or_default()
            .to_vec();
        let named = audio::within(&self.s.named, &range)
            .into_iter()
            .filter_map(|p| {
                let i = audio::word_at(&bytes, ix(p))?;
                let name = *self.s.names.get(ix(i))?;
                Some(NameUse { at: p, name })
            })
            .collect();
        let object = Object {
            short,
            long,
            places: self.s.places.each_ref().map(|p| audio::within(p, &range)),
            named,
            lists: self.lists.get(&at).cloned().unwrap_or_default(),
            bytes,
        };
        self.append(&object)?;
        self.copies += 1;
        self.covered.push(model);
        Ok(())
    }

    /// Appends `o` to the data with its places, names and index records; its key lists get it
    /// in [`State::grow`].
    fn append(&mut self, o: &Object) -> Result<u32, audio::Error> {
        let at = self.put(&o.bytes)?;
        let place = |p: &u32| at.saturating_add(PLACE).saturating_add(*p);
        for (list, own) in self.s.places.iter_mut().zip(&o.places) {
            list.extend(own.iter().map(place));
        }
        for u in &o.named {
            let index = self.name(u.name)?;
            let word = ix(at).saturating_add(ix(u.at));
            if let Some(w) = self.s.data.get_mut(word..word.saturating_add(WORD)) {
                w.copy_from_slice(&index.to_le_bytes());
            }
            self.s.named.push(place(&u.at));
        }
        self.s.short.push(Key { key: o.short, at });
        self.s.long.push(Key { key: o.long, at });
        self.short.insert(o.short, at);
        self.long.insert(o.long, at);
        for &list in &o.lists {
            let added = Added {
                short: o.short,
                long: o.long,
                at,
            };
            self.pending.entry(list).or_default().push(added);
        }
        self.lists.insert(at, o.lists.clone());
        Ok(at)
    }

    /// `bytes` at the data's end, a word aligned: their offset.
    fn put(&mut self, bytes: &[u8]) -> Result<u32, audio::Error> {
        while !self.s.data.len().is_multiple_of(WORD) {
            self.s.data.push(0);
        }
        let at =
            u32::try_from(self.s.data.len()).map_err(|_| audio::Error::Size(self.s.data.len()))?;
        self.s.data.extend_from_slice(bytes);
        let end =
            u32::try_from(self.s.data.len()).map_err(|_| audio::Error::Size(self.s.data.len()))?;
        self.ends.insert(at, end);
        Ok(at)
    }

    /// The index of `n` in the name table, which gets it when it is not there yet.
    fn name(&mut self, n: Name) -> Result<u32, audio::Error> {
        if let Some(&i) = self.names.get(&n) {
            return Ok(i);
        }
        let i = u32::try_from(self.s.names.len())
            .map_err(|_| audio::Error::Size(self.s.names.len()))?;
        self.s.names.push(n);
        self.names.insert(n, i);
        Ok(i)
    }

    /// Each key list that gets records, copied to the data's end with them, in order; both
    /// indexes then point at the copy.
    fn grow(&mut self) -> Result<(), audio::Error> {
        let pending = std::mem::take(&mut self.pending);
        let (short_at, long_at) = (self.s.short_at(), self.s.long_at());
        let index = Index {
            short: &short_at,
            long: &long_at,
        };
        for (list, added) in pending {
            let Some(&at) = self.short.get(&list) else {
                continue;
            };
            let end = self.ends.get(&at).copied().unwrap_or(at);
            let bytes = self.s.data.get(ix(at)..ix(end));
            let Some(old) = bytes.and_then(|b| KeyList::read(b, index)) else {
                self.log.push(format!(
                    "{SHOWN}: key list {list:08x} does not read; {} object(s) left out of it",
                    added.len()
                ));
                continue;
            };
            let bytes = grown(old, &added).write()?;
            let new = self.put(&bytes)?;
            self.repoint(Moved { from: at, to: new });
        }
        Ok(())
    }

    /// The index records of the object at `moved.from` point at `moved.to`.
    fn repoint(&mut self, moved: Moved) {
        let Moved { from, to } = moved;
        for k in self.s.short.iter_mut().filter(|k| k.at == from) {
            k.at = to;
            self.short.insert(k.key, to);
        }
        for k in self.s.long.iter_mut().filter(|k| k.at == from) {
            k.at = to;
            self.long.insert(k.key, to);
        }
    }
}

impl Claim<'_> {
    /// Whether `e` changes a byte this change keeps to another value.
    fn clashes(&self, e: &Edit) -> bool {
        let kept = self.edit;
        let theirs = ix(kept.at)..ix(kept.at).saturating_add(kept.bytes.len());
        e.bytes.iter().enumerate().any(|(i, b)| {
            let at = ix(e.at).saturating_add(i);
            theirs.contains(&at) && kept.bytes.get(at - theirs.start) != Some(b)
        })
    }
}

/// The key lists each object of `s` is in, by its offset.
fn members(s: &Settings, ends: &BTreeMap<u32, u32>) -> BTreeMap<u32, Vec<u32>> {
    let (short_at, long_at) = (s.short_at(), s.long_at());
    let index = Index {
        short: &short_at,
        long: &long_at,
    };
    let mut out: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for k in s.short.iter().filter(|k| s.kind_at(k.at) == Some(KEY_LIST)) {
        let end = ends.get(&k.at).copied().unwrap_or(k.at);
        let list = s
            .data
            .get(ix(k.at)..ix(end))
            .and_then(|b| KeyList::read(b, index));
        for at in list.iter().flat_map(KeyList::offsets) {
            out.entry(at).or_default().push(k.key);
        }
    }
    out
}

/// `list` with the records of `added` it lacks, sorted by key.
fn grown(mut list: KeyList, added: &[Added]) -> KeyList {
    match &mut list.keys {
        Keys::Short(keys) => join(
            keys,
            added.iter().map(|a| Key {
                key: a.short,
                at: a.at,
            }),
        ),
        Keys::Long(keys) => join(
            keys,
            added.iter().map(|a| Key {
                key: a.long,
                at: a.at,
            }),
        ),
    }
    list
}

fn join<K: Ord + Copy>(keys: &mut Vec<Key<K>>, more: impl Iterator<Item = Key<K>>) {
    let mut had = audio::key_set(keys);
    keys.extend(more.filter(|k| had.insert(k.key)));
    keys.sort_by_key(|k| k.key);
}

/// What [`write()`] merges: the game's file, the packs' changes and the add-ons' donors.
#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    pub stock: &'a Settings,
    pub packs: &'a [Source<'a>],
    pub donors: &'a [Donor<'a>],
}

/// The merged file, written: where (`None` when nothing was written), and lines for the log.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub path: Option<PathBuf>,
    pub log: Vec<String>,
    /// The add-ons whose engine sound the written file holds ([`Merged::covered`]).
    pub covered: Vec<String>,
}

/// Merges `inputs` and writes the file as `overrides/<FILE>` under `dir` (left as it is when
/// its bytes are the same), for the package to stage whole; nothing when it would be the
/// game's.
#[doc(hidden)]
pub fn write(host: &dyn Host, dir: &Path, inputs: Inputs<'_>) -> Written {
    let merged = match merge(inputs.stock, inputs.packs, inputs.donors) {
        Ok(m) => m,
        Err(e) => {
            return Written {
                path: None,
                log: vec![format!("{SHOWN}: not merged; {e}")],
                covered: Vec::new(),
            };
        }
    };
    let mut log = merged.log;
    if merged.settings == *inputs.stock {
        return Written {
            path: None,
            log,
            covered: Vec::new(),
        };
    }
    let path = dir.join(OVERRIDES).join(FILE);
    let written = merged
        .settings
        .write()
        .map_err(|e| e.to_string())
        .and_then(|bytes| {
            // the same bytes keep their file (and time): the package stays unchanged
            if host.read(&path).is_ok_and(|b| b == bytes) {
                return Ok(());
            }
            files::write(host, &path, bytes).map_err(|e| e.source.to_string())
        });
    if let Err(e) = written {
        log.push(format!("{SHOWN}: not written; {e}"));
        return Written {
            path: None,
            log,
            covered: Vec::new(),
        };
    }
    log.push(format!(
        "{SHOWN}: the game's with the sound objects of {} pack(s) and {} add-on engine sound(s), staged whole",
        inputs.packs.len(),
        merged.copies
    ));
    Written {
        path: Some(path),
        log,
        covered: merged.covered,
    }
}

#[cfg(test)]
mod tests;
