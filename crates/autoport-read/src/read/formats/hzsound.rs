//! hazey's own car sound in the game's audio (a `.hzsound` file), decoded.
//!
//! Hazey Car Loader 2.1's file that `s21car.json`'s `native_sound` names, decoded into
//! [`autoport_ir::ir::hzsound::Sound`].
//!
//! Little-endian: [`MAGIC`], then four parts, each with its size (`u32`) before it: the objects,
//! the records, the bank and the volumes. The objects and the records are each a change of one of
//! the game's audio settings files: the game's file's length (`u32`) and FNV-1a (`u64`), its count
//! of names, the new data (size, bytes), then lists each with its count before it: index records
//! by 32-bit name (8 bytes) and by 64-bit name (12 bytes), three lists of places (4 bytes), names
//! (8 bytes) and the places holding a name's index (4 bytes). The bank: the game's bank's length
//! and FNV-1a, the new bank's size, a count of pieces, each a kind (`u32`: 0 new bytes, 1 a range
//! of the game's bank), a length, and the bytes, or the range's start. The volumes: a count of
//! offsets in the records' data. After hazey's `source/builder/src/snd.rs` (`open`, `add`, `bank`,
//! `louder`) of his BMW M2 G87 Vorsteiner 0.2, <https://github.com/RandomNoob402/cars>, `baf9d57`.

use autoport_ir::audio::{self, Cursor, PLACE_LISTS, ix, word_at};
use autoport_ir::ir::hzsound::{Added, BANK_MAX, Bank, MAGIC, Piece, Sound, Stock, VOLUME_HEAD};
use autoport_ir::text::len_u64;

/// Why a `.hzsound` does not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("not a sound package this loader knows (no HZSOUND1)")]
    Magic,
    /// A part is cut short, or has bytes after its last list.
    #[error("the sound package does not read; {0}")]
    Parts(#[from] audio::Error),
    /// An index record or a place points past the new data (its offset, the data's size).
    #[error("the sound package points outside itself ({0} past {1} bytes)")]
    Outside(u32, usize),
    /// A place holds a name index past the game's and the car's names.
    #[error("the sound package has a wrong name ({0})")]
    Named(u32),
    /// A volume is not after [`VOLUME_HEAD`] in the records.
    #[error("the sound package has a wrong volume place ({0})")]
    Volume(u32),
    /// A piece of the bank is of no known kind, reaches past the game's bank, or the pieces do not
    /// make the bank's size.
    #[error("the recordings are damaged")]
    Bank,
    /// The new bank is past what the game plays.
    #[error("the recordings are too big for the game ({0} bytes)")]
    BankSize(u32),
}

type R<T> = Result<T, Error>;

const WORD: usize = size_of::<u32>();
/// What a volume is: an `i16`.
const VOLUME: usize = size_of::<i16>();
/// A piece of new bytes, and one of the game's bank.
const NEW: u32 = 0;
const STOCK: u32 = 1;

/// Reads the `.hzsound` `b`.
///
/// # Errors
/// It is not one, or it points outside itself ([`Error`]).
pub fn read(b: &[u8]) -> R<Sound> {
    let rest = b.strip_prefix(MAGIC.as_slice()).ok_or(Error::Magic)?;
    let mut c = Cursor::new(rest);
    let objects = c.part()?;
    let records = c.part()?;
    let bank_part = c.part()?;
    let volume_part = c.part()?;
    c.end()?;
    let mut v = Cursor::new(&volume_part);
    let volume = v.words()?;
    v.end()?;
    let objects = added(&objects)?;
    let records = added(&records)?;
    for &o in &volume {
        let at = ix(o);
        let head = (at.checked_sub(VOLUME_HEAD.len())).and_then(|h| records.data.get(h..at));
        if head != Some(VOLUME_HEAD.as_slice()) || at.saturating_add(VOLUME) > records.data.len() {
            return Err(Error::Volume(o));
        }
    }
    let bank = bank(&bank_part)?;
    Ok(Sound {
        objects,
        records,
        bank,
        volume,
    })
}

/// One part of objects or records added to a file.
fn added(b: &[u8]) -> R<Added> {
    let mut c = Cursor::new(b);
    let len = c.word()?;
    let fnv = c.long()?;
    let stock_names = c.word()?;
    let data = c.part()?;
    let short = c.short_keys()?;
    let long = c.long_keys()?;
    let mut places: [Vec<u32>; PLACE_LISTS] = Default::default();
    for p in &mut places {
        *p = c.words()?;
    }
    let names = c.names()?;
    let name_places = c.words()?;
    c.end()?;
    let a = Added {
        stock: Stock { len, fnv },
        stock_names,
        data,
        short,
        long,
        places,
        names,
        named: name_places,
    };
    inside(&a)?;
    Ok(a)
}

/// Checks that `a`'s index records and places point into its data, and that its places of
/// names hold the index of a name there is.
fn inside(a: &Added) -> R<()> {
    let within = |at: u32, n: usize| {
        let end = ix(at).checked_add(n);
        if end.is_some_and(|e| e <= a.data.len()) {
            Ok(())
        } else {
            Err(Error::Outside(at, a.data.len()))
        }
    };
    let keyed = (a.short.iter().map(|k| k.at)).chain(a.long.iter().map(|k| k.at));
    for at in keyed {
        within(at, 1)?;
    }
    for &at in a.places.iter().flatten().chain(&a.named) {
        within(at, WORD)?;
    }
    let all = u64::from(a.stock_names) + len_u64(a.names.len());
    for &at in &a.named {
        let n = word_at(&a.data, ix(at)).unwrap_or(u32::MAX);
        if u64::from(n) >= all {
            return Err(Error::Named(n));
        }
    }
    Ok(())
}

/// The bank part.
fn bank(b: &[u8]) -> R<Bank> {
    let mut c = Cursor::new(b);
    let stock_len = c.word()?;
    let fnv = c.long()?;
    let size = c.word()?;
    if size > BANK_MAX.max(stock_len) {
        return Err(Error::BankSize(size));
    }
    let n = c.count()?;
    let mut pieces = Vec::new();
    let mut made = 0u64;
    for _ in 0..n {
        let kind = c.word()?;
        let len = c.word()?;
        let piece = match kind {
            NEW => Piece::New(c.take(ix(len))?.to_vec()),
            STOCK => {
                let at = c.word()?;
                if u64::from(at) + u64::from(len) > u64::from(stock_len) {
                    return Err(Error::Bank);
                }
                Piece::Stock { at, len }
            }
            _ => return Err(Error::Bank),
        };
        made += u64::from(len);
        if made > u64::from(size) {
            return Err(Error::Bank);
        }
        pieces.push(piece);
    }
    c.end()?;
    if made != u64::from(size) {
        return Err(Error::Bank);
    }
    Ok(Bank {
        stock: Stock {
            len: stock_len,
            fnv,
        },
        size,
        pieces,
    })
}

#[cfg(test)]
mod tests;
