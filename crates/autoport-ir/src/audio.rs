//! Audio settings files (`.dat<n>.rel`, FORMATS.md -> "Sound banks"), such as the game's sound
//! objects `game_common.dat581.rel`: read, and written back byte for byte.
//!
//! After vicerpf's `src/audiosettings.rs` (`0x000NULL`, MIT): the file's type; the objects' data,
//! from the word [`ITEMS`] on; the groups; a part not read; an index of the objects by their
//! 32-bit name (`{u32 key, u32 offset}`) and one by their 64-bit name (`{u64 key, u32 offset}`),
//! both sorted by the key's low byte and then the key ([`order`]); then three lists of places
//! (offsets in the file, [`PLACE`] past the data's; the second's hold sound banks, the third's
//! groups), the names of
//! other files' objects (`{u32 name, u32 flags}`) and the places that hold an index among them.
//! Each count or size comes before its part. Objects lie one after another; each starts with
//! its type, a byte. One type, [`KEY_LIST`], is a sorted list of other objects by key
//! ([`KeyList`]).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The type of the game's sound objects (`game_common.dat581.rel`).
pub const GAME_OBJECTS: u32 = 581;
/// The game's sound objects, by the path the game opens them by (`overrides/<this>` in the
/// package).
pub const FILE: &str = "audio/config/game_common.dat581.rel";
/// Their archive in the game folder, and their entry's name in it.
pub const ARCHIVE: &str = "audio.rpf";
pub const ENTRY: &str = "config/game_common.dat581.rel";
/// The first word of every file's objects.
pub const ITEMS: u32 = 0x045A_88EA;
/// A place is an offset of the objects' data and this: the file's type and the data's size come
/// before the data.
pub const PLACE: u32 = 8;
/// The lists of places that do not go through the name table (the second's hold sound banks, the
/// third's groups).
pub const PLACE_LISTS: usize = 3;
/// The type of a vehicle model's engine and exhaust sound, looked up by the model's name.
pub const ENGINE: u8 = 9;
/// The type of a sorted list of other objects.
pub const KEY_LIST: u8 = 0xFF;
/// A key list's first word: its type, and the bits every list of the game has.
pub const LIST_HEAD: u32 = 0x7FFF_FFFF;
/// What some key lists have after their records: two words, `0` and `1`.
const LIST_TAIL: usize = 2 * WORD;
/// A key list's head: its first word and its count.
const LIST_COUNT: usize = 2 * WORD;
const WORD: usize = size_of::<u32>();
const LONG: usize = size_of::<u64>();
/// An index record of the 32-bit names, and a name of the name table.
const SHORT_KEY: usize = 2 * WORD;
const LONG_KEY: usize = LONG + WORD;
const NAME: usize = 2 * WORD;
/// The bits of a key both indexes are sorted by first.
const LOW_BYTE: u64 = 0xFF;

/// An object's key, in an index or a key list, and its offset in the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key<K> {
    pub key: K,
    pub at: u32,
}

/// A name of another file's object, as the name table holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Name {
    pub hash: u32,
    /// Which files' objects it can be.
    pub flags: u32,
}

/// An audio settings file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub kind: u32,
    /// The objects, from the word [`ITEMS`] on; an object's offset counts from its start.
    pub data: Vec<u8>,
    /// The groups, as they are: no object here gets a group of its own.
    pub groups: Vec<u8>,
    pub unread: Vec<u8>,
    /// The index by 32-bit name.
    pub short: Vec<Key<u32>>,
    /// The index by 64-bit name.
    pub long: Vec<Key<u64>>,
    /// The places of [`PLACE_LISTS`] lists, each sorted.
    pub places: [Vec<u32>; PLACE_LISTS],
    pub names: Vec<Name>,
    /// The places that hold an index in [`Settings::names`], sorted.
    pub named: Vec<u32>,
}

/// Why a file does not read, or does not write.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// It ends inside a part, which starts at this offset.
    #[error("the file is cut short in the part at 0x{0:x}")]
    Cut(usize),
    /// The objects start with this word, not [`ITEMS`].
    #[error("the objects start with {0:08x}, not as the game's do")]
    Items(u32),
    /// Its two indexes differ in size.
    #[error("one index has {short} objects, the other {long}")]
    Indexes { short: usize, long: usize },
    /// Bytes after the last list.
    #[error("{0} bytes after the last list")]
    After(usize),
    /// A part grew past what a size word holds.
    #[error("a part of {0} bytes is past what the file holds")]
    Size(usize),
}

/// The order of both indexes: by the key's low byte, then by the key.
#[must_use]
pub fn order<K: Into<u64>>(key: K) -> (u64, u64) {
    let key = key.into();
    (key & LOW_BYTE, key)
}

/// The word at `at` of `b`.
#[must_use]
pub fn word_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..)?.first_chunk().copied().map(u32::from_le_bytes)
}

fn long_at(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..)?.first_chunk().copied().map(u64::from_le_bytes)
}

/// `n` as an offset of the data.
#[must_use]
pub fn ix(n: u32) -> usize {
    n.try_into().unwrap_or(usize::MAX)
}

fn short_key(r: &[u8]) -> Option<Key<u32>> {
    Some(Key {
        key: word_at(r, 0)?,
        at: word_at(r, WORD)?,
    })
}

fn long_key(r: &[u8]) -> Option<Key<u64>> {
    Some(Key {
        key: long_at(r, 0)?,
        at: word_at(r, LONG)?,
    })
}

fn name(r: &[u8]) -> Option<Name> {
    Some(Name {
        hash: word_at(r, 0)?,
        flags: word_at(r, WORD)?,
    })
}

fn words(b: &[u8]) -> Vec<u32> {
    b.as_chunks::<WORD>()
        .0
        .iter()
        .map(|w| u32::from_le_bytes(*w))
        .collect()
}

/// Index records by 32-bit name, as `b` holds them.
fn short_keys(b: &[u8]) -> Vec<Key<u32>> {
    (b.as_chunks::<SHORT_KEY>().0.iter())
        .filter_map(|r| short_key(r))
        .collect()
}

/// Index records by 64-bit name, as `b` holds them.
fn long_keys(b: &[u8]) -> Vec<Key<u64>> {
    (b.as_chunks::<LONG_KEY>().0.iter())
        .filter_map(|r| long_key(r))
        .collect()
}

/// The parts of a file, read in turn: words, parts and lists, each with its count or size
/// before it.
#[derive(Debug)]
pub struct Cursor<'a> {
    left: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    /// The parts of `b`, from its start.
    #[must_use]
    pub const fn new(b: &'a [u8]) -> Self {
        Self { left: b, at: 0 }
    }

    /// The next `n` bytes.
    ///
    /// # Errors
    /// Fewer are left ([`Error::Cut`]).
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (part, rest) = self.left.split_at_checked(n).ok_or(Error::Cut(self.at))?;
        self.left = rest;
        self.at += n;
        Ok(part)
    }

    /// The next word.
    ///
    /// # Errors
    /// It is cut short ([`Error::Cut`]).
    pub fn word(&mut self) -> Result<u32, Error> {
        let at = self.at;
        let b = self.take(WORD)?;
        word_at(b, 0).ok_or(Error::Cut(at))
    }

    /// The next `u64`.
    ///
    /// # Errors
    /// It is cut short ([`Error::Cut`]).
    pub fn long(&mut self) -> Result<u64, Error> {
        let at = self.at;
        let b = self.take(LONG)?;
        long_at(b, 0).ok_or(Error::Cut(at))
    }

    /// The next word, as a count.
    ///
    /// # Errors
    /// It is cut short ([`Error::Cut`]).
    pub fn count(&mut self) -> Result<usize, Error> {
        let at = self.at;
        let n = self.word()?;
        usize::try_from(n).map_err(|_| Error::Cut(at))
    }

    /// A part with its size in bytes before it.
    ///
    /// # Errors
    /// It is cut short ([`Error::Cut`]).
    pub fn part(&mut self) -> Result<Vec<u8>, Error> {
        let n = self.count()?;
        Ok(self.take(n)?.to_vec())
    }

    /// Records of `size` bytes with their count before them.
    fn records(&mut self, size: usize) -> Result<&'a [u8], Error> {
        let at = self.at;
        let n = self.count()?;
        let len = n.checked_mul(size).ok_or(Error::Cut(at))?;
        self.take(len)
    }

    /// Words with their count before them.
    ///
    /// # Errors
    /// They are cut short ([`Error::Cut`]).
    pub fn words(&mut self) -> Result<Vec<u32>, Error> {
        Ok(words(self.records(WORD)?))
    }

    /// Index records by 32-bit name (`{u32 key, u32 offset}`) with their count before them.
    ///
    /// # Errors
    /// They are cut short ([`Error::Cut`]).
    pub fn short_keys(&mut self) -> Result<Vec<Key<u32>>, Error> {
        Ok(short_keys(self.records(SHORT_KEY)?))
    }

    /// Index records by 64-bit name (`{u64 key, u32 offset}`) with their count before them.
    ///
    /// # Errors
    /// They are cut short ([`Error::Cut`]).
    pub fn long_keys(&mut self) -> Result<Vec<Key<u64>>, Error> {
        Ok(long_keys(self.records(LONG_KEY)?))
    }

    /// Names of other files' objects (`{u32 name, u32 flags}`) with their count before them.
    ///
    /// # Errors
    /// They are cut short ([`Error::Cut`]).
    pub fn names(&mut self) -> Result<Vec<Name>, Error> {
        let b = self.records(NAME)?;
        Ok(b.as_chunks::<NAME>()
            .0
            .iter()
            .filter_map(|r| name(r))
            .collect())
    }

    /// Checks that nothing is left.
    ///
    /// # Errors
    /// Bytes are left ([`Error::After`]).
    pub fn end(&self) -> Result<(), Error> {
        if self.left.is_empty() {
            Ok(())
        } else {
            Err(Error::After(self.left.len()))
        }
    }
}

/// Reads the audio settings file `b`.
///
/// # Errors
/// It is not laid out as one ([`Error`]).
pub fn read(b: &[u8]) -> Result<Settings, Error> {
    let mut c = Cursor::new(b);
    let kind = c.word()?;
    let data = c.part()?;
    let first = word_at(&data, 0).unwrap_or_default();
    if first != ITEMS {
        return Err(Error::Items(first));
    }
    let groups = c.part()?;
    let unread = c.part()?;
    let short = c.short_keys()?;
    let long = c.long_keys()?;
    if short.len() != long.len() {
        return Err(Error::Indexes {
            short: short.len(),
            long: long.len(),
        });
    }
    let first = c.words()?;
    let banks = c.words()?;
    let grouped = c.words()?;
    let names = c.names()?;
    let indexed = c.words()?;
    c.end()?;
    Ok(Settings {
        kind,
        data,
        groups,
        unread,
        short,
        long,
        places: [first, banks, grouped],
        names,
        named: indexed,
    })
}

/// Writes words and sizes.
struct Out(Vec<u8>);

impl Out {
    fn word(&mut self, w: u32) {
        self.0.extend(w.to_le_bytes());
    }

    fn count(&mut self, n: usize) -> Result<(), Error> {
        let w = u32::try_from(n).map_err(|_| Error::Size(n))?;
        self.word(w);
        Ok(())
    }

    fn part(&mut self, b: &[u8]) -> Result<(), Error> {
        self.count(b.len())?;
        self.0.extend_from_slice(b);
        Ok(())
    }

    fn words(&mut self, w: &[u32]) -> Result<(), Error> {
        self.count(w.len())?;
        for &x in w {
            self.word(x);
        }
        Ok(())
    }
}

impl Settings {
    /// The file's bytes.
    ///
    /// # Errors
    /// A part is too large for its size word ([`Error::Size`]).
    pub fn write(&self) -> Result<Vec<u8>, Error> {
        let mut out = Out(Vec::with_capacity(self.data.len() + self.groups.len()));
        out.word(self.kind);
        out.part(&self.data)?;
        out.part(&self.groups)?;
        out.part(&self.unread)?;
        out.count(self.short.len())?;
        for k in &self.short {
            out.word(k.key);
            out.word(k.at);
        }
        out.count(self.long.len())?;
        for k in &self.long {
            out.0.extend(k.key.to_le_bytes());
            out.word(k.at);
        }
        for p in &self.places {
            out.words(p)?;
        }
        out.count(self.names.len())?;
        for n in &self.names {
            out.word(n.hash);
            out.word(n.flags);
        }
        out.words(&self.named)?;
        Ok(out.0)
    }

    /// The size of the objects' data, as an offset.
    #[must_use]
    pub fn end(&self) -> u32 {
        u32::try_from(self.data.len()).unwrap_or(u32::MAX)
    }

    /// Where each object of the index ends: where the next one starts, or the data's end.
    #[must_use]
    pub fn extents(&self) -> BTreeMap<u32, u32> {
        let mut starts = offsets(&self.short);
        starts.sort_unstable();
        starts.dedup();
        let ends = starts.iter().skip(1).copied().chain([self.end()]);
        starts.iter().copied().zip(ends).collect()
    }

    /// Each object's offset, by its 32-bit name.
    #[must_use]
    pub fn by_short(&self) -> BTreeMap<u32, u32> {
        self.short.iter().map(|k| (k.key, k.at)).collect()
    }

    /// Each object's offset, by its 64-bit name.
    #[must_use]
    pub fn by_long(&self) -> BTreeMap<u64, u32> {
        self.long.iter().map(|k| (k.key, k.at)).collect()
    }

    /// The index's key of each offset.
    #[must_use]
    pub fn short_at(&self) -> BTreeMap<u32, u32> {
        self.short.iter().map(|k| (k.at, k.key)).collect()
    }

    /// The 64-bit index's key of each offset.
    #[must_use]
    pub fn long_at(&self) -> BTreeMap<u32, u64> {
        self.long.iter().map(|k| (k.at, k.key)).collect()
    }

    /// The type of the object at `at`.
    #[must_use]
    pub fn kind_at(&self, at: u32) -> Option<u8> {
        self.data.get(ix(at)).copied()
    }
}

/// The places of `places` (sorted) in the object at `object` (offsets of the data), as offsets
/// in it: a place is the object's offset and [`PLACE`].
#[must_use]
pub fn within(places: &[u32], object: &Range<u32>) -> Vec<u32> {
    let from = object.start.saturating_add(PLACE);
    let to = object.end.saturating_add(PLACE);
    let first = places.partition_point(|&p| p < from);
    let last = places.partition_point(|&p| p < to);
    places
        .get(first..last)
        .unwrap_or_default()
        .iter()
        .map(|p| p - from)
        .collect()
}

/// The records of a key list: by 32-bit key in 8 bytes each, or by 64-bit key in 12.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Keys {
    Short(Vec<Key<u32>>),
    Long(Vec<Key<u64>>),
}

/// A sorted list of other objects (type [`KEY_LIST`]): records of each object's key and offset,
/// sorted by key, and what follows them in the object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyList {
    pub keys: Keys,
    pub tail: Vec<u8>,
}

/// Reads a key list's records of one width.
type Records<'a> = &'a dyn Fn(&[u8]) -> Option<Keys>;

/// Which object each offset is, by both keys, to check a key list's records against.
#[derive(Debug, Clone, Copy)]
pub struct Index<'a> {
    pub short: &'a BTreeMap<u32, u32>,
    pub long: &'a BTreeMap<u32, u64>,
}

impl KeyList {
    /// The key list `object` (its bytes): `None` when it is not one, or a record is not the key
    /// of the object at its offset in `index`.
    #[must_use]
    pub fn read(object: &[u8], index: Index<'_>) -> Option<Self> {
        if word_at(object, 0)? != LIST_HEAD {
            return None;
        }
        let n = ix(word_at(object, WORD)?);
        let body = object.get(LIST_COUNT..)?;
        let shorts = |b: &[u8]| -> Option<Keys> {
            let keys = short_keys(b);
            let ok = keys.iter().all(|k| index.short.get(&k.at) == Some(&k.key));
            ok.then_some(Keys::Short(keys))
        };
        let longs = |b: &[u8]| -> Option<Keys> {
            let keys = long_keys(b);
            let ok = keys.iter().all(|k| index.long.get(&k.at) == Some(&k.key));
            ok.then_some(Keys::Long(keys))
        };
        let widths: [(usize, Records<'_>); 2] = [(SHORT_KEY, &shorts), (LONG_KEY, &longs)];
        widths.into_iter().find_map(|(width, keys)| {
            let len = n.checked_mul(width)?;
            let tail = body.get(len..)?;
            if !tail.is_empty() && tail.len() != LIST_TAIL {
                return None;
            }
            let records = body.get(..len)?;
            Some(Self {
                keys: keys(records)?,
                tail: tail.to_vec(),
            })
        })
    }

    /// The object's bytes.
    ///
    /// # Errors
    /// Too many records for the count's word ([`Error::Size`]).
    pub fn write(&self) -> Result<Vec<u8>, Error> {
        let mut out = Out(Vec::new());
        out.word(LIST_HEAD);
        match &self.keys {
            Keys::Short(keys) => {
                out.count(keys.len())?;
                for k in keys {
                    out.word(k.key);
                    out.word(k.at);
                }
            }
            Keys::Long(keys) => {
                out.count(keys.len())?;
                for k in keys {
                    out.0.extend(k.key.to_le_bytes());
                    out.word(k.at);
                }
            }
        }
        out.0.extend_from_slice(&self.tail);
        Ok(out.0)
    }

    /// The offsets of the objects it lists.
    #[must_use]
    pub fn offsets(&self) -> Vec<u32> {
        match &self.keys {
            Keys::Short(keys) => offsets(keys),
            Keys::Long(keys) => offsets(keys),
        }
    }
}

/// The offsets of `keys`.
#[must_use]
pub fn offsets<K>(keys: &[Key<K>]) -> Vec<u32> {
    keys.iter().map(|k| k.at).collect()
}

/// The keys of `keys`.
#[must_use]
pub fn key_set<K: Ord + Copy>(keys: &[Key<K>]) -> BTreeSet<K> {
    keys.iter().map(|k| k.key).collect()
}
