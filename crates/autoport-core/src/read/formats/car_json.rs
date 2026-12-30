//! A car's build recipe, `installer/car.json` (the BMW M2 and M5 since 1.3.0): files the pack's
//! installer builds from the player's own game, read as its `installer/install.ps1` builds them.
//!
//! Layout and checks: `FORMATS.md`, "Car recipe (`installer/car.json`)". Pure: the caller reads the
//! game's pieces and the pack's patches, and writes what is built.

use std::fmt;
use std::io::Read as _;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::names::CarJsonKey as Key;
use crate::read::formats::text::{SHA_LEN, hex_bytes, hex32};

/// A SHA-256.
pub type Sha = [u8; SHA_LEN];

/// The recipe's file name.
pub const FILE: &str = "car.json";
/// The folder the recipe is in.
pub const DIR: &str = "installer";
/// The folder beside [`DIR`] that the recipe's files are relative to.
pub const FILES: &str = "files";
/// The folder in [`DIR`] that holds the parts' patches.
pub const PATCHES: &str = "parts";
/// Largest file the recipe may build or read whole; the M2's largest table is 26 MB.
pub const MAX_FILE: u64 = 256 << 20;

/// A part's patch: this magic, a zlib header, then deflated words and bytes.
const PATCH_MAGIC: &[u8] = b"CPD1";
/// The zlib header the installer skips before it inflates a piece or a patch.
const ZLIB_HEADER: usize = 2;
/// A little-endian `i32` of a patch.
const WORD: usize = 4;
/// The words of one copy of a patch: where to, where from, how many bytes.
const COPY_WORDS: usize = 3;
/// The words before a patch's copies: the output's size and the number of copies.
const HEAD_WORDS: usize = 2;
/// The base64 alphabet of the changes' new bytes.
const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64_PAD: u8 = b'=';
const BASE64_BITS: u32 = 6;

#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    /// A key the recipe needs is missing or of another type (`tables[2].sha`).
    Key(String),
    /// A piece, a part or a table is larger than [`MAX_FILE`].
    TooBig(String),
    /// A deflated piece or a patch does not inflate.
    Inflate(String),
    /// The game's bytes are not the ones the recipe was made for (another game version).
    NotStock(String),
    /// A patch of `installer/parts` is damaged, or its result is not the part the recipe names.
    Patch(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{FILE}: {e}"),
            Self::Key(at) => write!(f, "{FILE}: {at} missing or not of its type"),
            Self::TooBig(what) => write!(f, "{what}: too big"),
            Self::Inflate(what) => write!(f, "{what}: does not inflate"),
            Self::NotStock(what) => write!(
                f,
                "{what}: the game's bytes are not the ones the recipe was made for; another game version"
            ),
            Self::Patch(what) => write!(f, "{what}: damaged patch; download the pack again"),
        }
    }
}

impl std::error::Error for Error {}

/// How a piece of a game archive is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// Its bytes as they are.
    Plain,
    /// A zlib stream: the installer skips its header and inflates the rest.
    Zlib,
}

/// Bytes of a game archive, at `at` in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub at: u64,
    pub len: u64,
    pub stored: Stored,
}

/// New bytes at `at` of a built table, checked against the game's old ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub at: usize,
    /// The first bytes of the SHA-256 of the old bytes.
    pub old: Vec<u8>,
    pub new: Vec<u8>,
}

/// A table built from the game: its pieces joined, then changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Where it goes, relative to [`FILES`] (`cars/M2-F87-Cypher/car/a934010.bin`).
    pub file: String,
    /// The game archive the pieces are in (`packs.rpf`).
    pub archive: String,
    pub size: u64,
    /// Whether the car needs it: one it does not need is left out when the game's bytes differ.
    pub needed: bool,
    /// What is missing without it, for the log.
    pub without: String,
    pub pieces: Vec<Piece>,
    pub changes: Vec<Change>,
    /// More changes when the other car of the recipe is loaded too.
    pub extra: Vec<Change>,
    pub sha: Sha,
    /// The result with [`Table::extra`].
    pub sha_both: Option<Sha>,
    /// Other results it may have: the same table in a game file another mod has changed.
    pub sha_also: Vec<Sha>,
}

/// A stream file built from a stock one of the game and a patch of the pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Where it goes, relative to [`FILES`] (`mods/stream/m2_cypher/<part>.zft`).
    pub file: String,
    pub archive: String,
    pub pieces: Vec<Piece>,
    /// The first bytes of the SHA-256 of the stock file.
    pub old: Vec<u8>,
    /// The patch's file name in `installer/parts`.
    pub patch: String,
    pub sha: Sha,
}

/// An `installer/car.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recipe {
    pub id: String,
    pub name: String,
    pub donor: String,
    /// The id of the other car the recipe knows (the M5 for the M2), whose tables it shares.
    pub other: Option<String>,
    pub tables: Vec<Table>,
    pub parts: Vec<Part>,
    /// The pack's own files the recipe lists, relative to [`FILES`].
    pub files: Vec<String>,
}

/// Whether the other car of a recipe is loaded too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    Alone,
    WithOther,
}

/// The patch bytes of a part, as read from `installer/parts`.
#[derive(Debug, Clone, Copy)]
pub struct PatchBytes<'a>(pub &'a [u8]);

fn missing(path: &str, key: Key) -> Error {
    Error::Key(format!("{path}.{key}"))
}

fn value<'a>(v: &'a Value, key: Key, path: &str) -> Result<&'a Value, Error> {
    v.get(key.as_str()).ok_or_else(|| missing(path, key))
}

fn text(v: &Value, key: Key, path: &str) -> Result<String, Error> {
    value(v, key, path)?
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| missing(path, key))
}

fn number(v: &Value, key: Key, path: &str) -> Result<u64, Error> {
    value(v, key, path)?
        .as_u64()
        .ok_or_else(|| missing(path, key))
}

/// The list at `key`; none is an empty list.
fn items<'a>(v: &'a Value, key: Key, path: &str) -> Result<&'a [Value], Error> {
    match v.get(key.as_str()) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(missing(path, key)),
    }
}

fn sha(v: &Value, key: Key, path: &str) -> Result<Sha, Error> {
    hex32(&text(v, key, path)?).ok_or_else(|| missing(path, key))
}

/// A hex prefix of a SHA-256.
fn prefix(s: &str) -> Option<Vec<u8>> {
    hex_bytes(s).filter(|b| !b.is_empty() && b.len() <= SHA_LEN)
}

fn pieces(v: &Value, key: Key, path: &str) -> Result<Vec<Piece>, Error> {
    let list = items(v, key, path)?;
    let mut out = Vec::with_capacity(list.len());
    for (i, p) in list.iter().enumerate() {
        let at = format!("{path}.{key}[{i}]");
        let num = |n: usize| p.get(n).and_then(Value::as_u64);
        let (Some(offset), Some(len), Some(flag)) = (num(0), num(1), num(2)) else {
            return Err(Error::Key(at));
        };
        if len > MAX_FILE {
            return Err(Error::TooBig(at));
        }
        let stored = if flag == 0 {
            Stored::Plain
        } else {
            Stored::Zlib
        };
        out.push(Piece {
            at: offset,
            len,
            stored,
        });
    }
    Ok(out)
}

fn changes(v: &Value, key: Key, path: &str) -> Result<Vec<Change>, Error> {
    let list = items(v, key, path)?;
    let mut out = Vec::with_capacity(list.len());
    for (i, c) in list.iter().enumerate() {
        let at = format!("{path}.{key}[{i}]");
        let offset = c.get(0).and_then(Value::as_u64);
        let old = c.get(1).and_then(Value::as_str);
        let new = c.get(2).and_then(Value::as_str).and_then(base64);
        let (Some(offset), Some(old), Some(new)) = (offset, old, new) else {
            return Err(Error::Key(at));
        };
        out.push(Change {
            at: usize::try_from(offset).map_err(|_| Error::TooBig(at.clone()))?,
            old: prefix(old).ok_or_else(|| Error::Key(at.clone()))?,
            new,
        });
    }
    Ok(out)
}

/// Reads an `installer/car.json`.
///
/// # Errors
/// It is not JSON, or a key the build needs is missing or of another type.
pub fn read(text_of: &str) -> Result<Recipe, Error> {
    let v: Value = serde_json::from_str(text_of).map_err(Error::Json)?;
    let mut tables = Vec::new();
    for (i, t) in items(&v, Key::Tables, "")?.iter().enumerate() {
        let path = format!("{}[{i}]", Key::Tables);
        let sha_also = items(t, Key::ShaAlso, &path)?
            .iter()
            .map(|s| s.as_str().and_then(hex32))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| missing(&path, Key::ShaAlso))?;
        tables.push(Table {
            file: text(t, Key::File, &path)?,
            archive: text(t, Key::Archive, &path)?,
            size: number(t, Key::Size, &path)?,
            needed: t.get(Key::Needed.as_str()).and_then(Value::as_bool) != Some(false),
            without: t
                .get(Key::Without.as_str())
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            pieces: pieces(t, Key::Parts, &path)?,
            changes: changes(t, Key::Changes, &path)?,
            extra: changes(t, Key::Extra, &path)?,
            sha: sha(t, Key::Sha, &path)?,
            sha_both: match t.get(Key::ShaBoth.as_str()) {
                None | Some(Value::Null) => None,
                Some(_) => Some(sha(t, Key::ShaBoth, &path)?),
            },
            sha_also,
        });
    }
    let mut parts = Vec::new();
    for (i, p) in items(&v, Key::Parts, "")?.iter().enumerate() {
        let path = format!("{}[{i}]", Key::Parts);
        let old_hex = text(p, Key::Old, &path)?;
        let old = prefix(&old_hex).ok_or_else(|| missing(&path, Key::Old))?;
        parts.push(Part {
            file: text(p, Key::File, &path)?,
            archive: text(p, Key::Archive, &path)?,
            pieces: pieces(p, Key::Parts, &path)?,
            old,
            patch: text(p, Key::Patch, &path)?,
            sha: sha(p, Key::Sha, &path)?,
        });
    }
    let files = items(&v, Key::Files, "")?
        .iter()
        .filter_map(|f| f.get(Key::File.as_str()).and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    let other = v
        .get(Key::Other.as_str())
        .and_then(|o| o.get(Key::Id.as_str()))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(Recipe {
        id: text(&v, Key::Id, "")?,
        name: text(&v, Key::Name, "")?,
        donor: text(&v, Key::Donor, "")?,
        other,
        tables,
        parts,
        files,
    })
}

/// Base64 text as bytes; padding is optional.
fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for c in s.bytes().filter(|&c| c != BASE64_PAD) {
        let v = BASE64.iter().position(|&x| x == c)?;
        acc = (acc << BASE64_BITS) | u32::try_from(v).ok()?;
        bits += BASE64_BITS;
        if bits >= u8::BITS {
            bits -= u8::BITS;
            out.push(u8::try_from(acc >> bits).ok()?);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Adds a piece's bytes, read from the game, to `out` as the installer joins them.
///
/// # Errors
/// A zlib piece does not inflate, or the joined bytes pass [`MAX_FILE`].
pub fn join(piece: Piece, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), Error> {
    let at = format!("0x{:x}", piece.at);
    match piece.stored {
        Stored::Plain => out.extend_from_slice(bytes),
        Stored::Zlib => {
            let body = bytes
                .get(ZLIB_HEADER..)
                .ok_or_else(|| Error::Inflate(at.clone()))?;
            let room = MAX_FILE.saturating_sub(out.len() as u64);
            flate2::read::DeflateDecoder::new(body)
                .take(room.saturating_add(1))
                .read_to_end(out)
                .map_err(|_| Error::Inflate(at.clone()))?;
        }
    }
    if out.len() as u64 > MAX_FILE {
        return Err(Error::TooBig(at));
    }
    Ok(())
}

/// The SHA-256 of `b`.
pub(crate) fn digest(b: &[u8]) -> Sha {
    Sha256::digest(b).into()
}

/// Changes the joined pieces of `t` into the table, every change and the result checked.
///
/// # Errors
/// The game's bytes are not the ones the recipe was made for: another size, other bytes where a
/// change goes, or another result.
pub fn build_table(t: &Table, mut d: Vec<u8>, pair: Pair) -> Result<Vec<u8>, Error> {
    if d.len() as u64 != t.size {
        return Err(Error::NotStock(t.file.clone()));
    }
    let extra: &[Change] = match pair {
        Pair::Alone => &[],
        Pair::WithOther => &t.extra,
    };
    for c in t.changes.iter().chain(extra) {
        let end = c.at.checked_add(c.new.len());
        let Some(old) = end.and_then(|e| d.get_mut(c.at..e)) else {
            return Err(Error::NotStock(t.file.clone()));
        };
        if !digest(old).starts_with(&c.old) {
            return Err(Error::NotStock(format!("{} at 0x{:x}", t.file, c.at)));
        }
        old.copy_from_slice(&c.new);
    }
    let want = match (pair, t.sha_both) {
        (Pair::WithOther, Some(both)) => both,
        _ => t.sha,
    };
    let got = digest(&d);
    if got != want && !t.sha_also.contains(&got) {
        return Err(Error::NotStock(t.file.clone()));
    }
    Ok(d)
}

/// The `i32` at word `n` of a patch, as a size.
fn word(r: &[u8], n: usize) -> Option<usize> {
    let at = n.checked_mul(WORD)?;
    let end = at.checked_add(WORD)?;
    let b: [u8; WORD] = r.get(at..end)?.try_into().ok()?;
    usize::try_from(i32::from_le_bytes(b)).ok()
}

/// Builds `p` from the game's stock file and the pack's patch: copies of the stock bytes, then a
/// byte added to each byte of the output.
///
/// # Errors
/// The stock file is not the one the recipe was made for, or the patch is damaged.
pub fn build_part(part: &Part, stock: &[u8], patch: PatchBytes<'_>) -> Result<Vec<u8>, Error> {
    if !digest(stock).starts_with(&part.old) {
        return Err(Error::NotStock(part.file.clone()));
    }
    let damaged = || Error::Patch(part.patch.clone());
    let body = (patch.0.strip_prefix(PATCH_MAGIC))
        .and_then(|rest| rest.get(ZLIB_HEADER..))
        .ok_or_else(damaged)?;
    let mut words = Vec::new();
    flate2::read::DeflateDecoder::new(body)
        .take(MAX_FILE.saturating_mul(2))
        .read_to_end(&mut words)
        .map_err(|_| Error::Inflate(part.patch.clone()))?;
    let size = word(&words, 0).ok_or_else(damaged)?;
    let copies = word(&words, 1).ok_or_else(damaged)?;
    if size as u64 > MAX_FILE {
        return Err(Error::TooBig(part.file.clone()));
    }
    let mut out = vec![0u8; size];
    for copy in 0..copies {
        let first = HEAD_WORDS + copy * COPY_WORDS;
        let at = |n: usize| word(&words, first + n);
        let (Some(to), Some(from), Some(len)) = (at(0), at(1), at(2)) else {
            return Err(damaged());
        };
        let src = (stock.get(from..from.saturating_add(len))).ok_or_else(damaged)?;
        let dst = (out.get_mut(to..to.saturating_add(len))).ok_or_else(damaged)?;
        dst.copy_from_slice(src);
    }
    let adds_at = (HEAD_WORDS + copies * COPY_WORDS) * WORD;
    let adds = (words.get(adds_at..adds_at.saturating_add(size))).ok_or_else(damaged)?;
    for (byte, add) in out.iter_mut().zip(adds) {
        *byte = byte.wrapping_add(*add);
    }
    if digest(&out) != part.sha {
        return Err(damaged());
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
