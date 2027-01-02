//! A car's build recipe, `installer/car.json` (the BMW M2 and M5 since 1.3.0): files the pack's
//! installer builds from the player's own game, read as its `installer/install.ps1` builds them.
//!
//! Layout and checks: `FORMATS.md`, "Car recipe (`installer/car.json`)". Pure: the caller reads the
//! game's pieces and the pack's patches, and writes what is built.

use std::io::Read as _;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde_json::Value;

use autoport_ir::hash::sha256 as digest;
use autoport_ir::le;
use autoport_ir::names::CarJsonKey as Key;
use autoport_ir::text::{SHA_LEN, hex_bytes, hex32};

use autoport_ir::ir::car_recipe::Change;
use autoport_ir::ir::car_recipe::Part;
use autoport_ir::ir::car_recipe::PartPatch;
use autoport_ir::ir::car_recipe::Piece;
use autoport_ir::ir::car_recipe::Recipe;
use autoport_ir::ir::car_recipe::Sha;
use autoport_ir::ir::car_recipe::StockCopy;
use autoport_ir::ir::car_recipe::Stored;
use autoport_ir::ir::car_recipe::Table;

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
/// How the changes' new bytes are read: the standard alphabet, padding optional, and the unused
/// low bits of the last character ignored.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{FILE}: {0}", FILE = FILE)]
    Json(#[source] serde_json::Error),
    /// A key the recipe needs is missing or of another type (`tables[2].sha`).
    #[error("{FILE}: {0} missing or not of its type", FILE = FILE)]
    Key(String),
    /// A piece, a part or a table is larger than [`MAX_FILE`].
    #[error("{0}: too big")]
    TooBig(String),
    /// A deflated piece or a patch does not inflate.
    #[error("{0}: does not inflate")]
    Inflate(String),
    /// The game's bytes are not the ones the recipe was made for (another game version).
    #[error("{0}: the game's bytes are not the ones the recipe was made for; another game version")]
    NotStock(String),
    /// A patch of `installer/parts` is damaged, or its result is not the part the recipe names.
    #[error("{0}: damaged patch; download the pack again")]
    Patch(String),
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
    BASE64.decode(s).ok()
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

/// The `i32` at word `n` of a patch, as a size.
fn word(r: &[u8], n: usize) -> Option<usize> {
    let at = n.checked_mul(WORD)?;
    let v = le::i32_at(r, at).ok()?;
    usize::try_from(v).ok()
}

/// The patch of `part`, decoded, once the game's stock file `stock` is checked.
///
/// The part's size, its copies of the stock bytes, then the byte added to each byte of it;
/// `write/from_game.rs` `build_part` builds the part from them.
///
/// # Errors
/// The stock file is not the one the recipe was made for, or the patch is damaged.
pub fn part_patch(part: &Part, stock: &[u8], patch: PatchBytes<'_>) -> Result<PartPatch, Error> {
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
    let count = word(&words, 1).ok_or_else(damaged)?;
    if size as u64 > MAX_FILE {
        return Err(Error::TooBig(part.file.clone()));
    }
    let mut copies = Vec::new();
    for copy in 0..count {
        let first = HEAD_WORDS + copy * COPY_WORDS;
        let at = |n: usize| word(&words, first + n);
        let (Some(to), Some(from), Some(len)) = (at(0), at(1), at(2)) else {
            return Err(damaged());
        };
        copies.push(StockCopy { to, from, len });
    }
    let adds_at = (HEAD_WORDS + count * COPY_WORDS) * WORD;
    let adds = (words.get(adds_at..adds_at.saturating_add(size))).ok_or_else(damaged)?;
    Ok(PartPatch {
        size,
        copies,
        adds: adds.to_vec(),
    })
}

#[cfg(test)]
mod tests;
