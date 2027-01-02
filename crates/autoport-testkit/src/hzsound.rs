//! A made-up `.hzsound` (hazey's own car sound in the game's audio).
//!
//! Laid out as the BMW M2 G87 Vorsteiner 0.2's `g87v.hzsound` (FORMATS.md -> "Own sound in the
//! game's audio"): the magic, then the objects, the records, the bank and the volumes, each with
//! its size before it.

use autoport_ir::hash::{fnv, name_hash};
use autoport_ir::ir::hzsound::{MAGIC, VOLUME_HEAD};
use vicerpf_core::hash::joaat;

use crate::words::len32;

/// The game's entries a sound is made over, and how many names each audio settings file has.
#[derive(Debug, Clone, Copy)]
pub struct Over<'a> {
    pub objects: &'a [u8],
    pub object_names: u32,
    pub records: &'a [u8],
    pub record_names: u32,
    pub bank: &'a [u8],
}

/// The engine object's type, and its record's.
const ENGINE: u8 = 9;
const RECORD: u8 = 69;
/// Where the record's volume is, and its value (hundredths of a decibel).
pub const VOLUME_AT: u32 = 8;
const VOLUME: i16 = 1200;
/// The car's recordings, between the game bank's first 4 bytes and the rest.
pub const RECORDINGS: &[u8] = b"the car's own recordings";
const BANK_HEAD: u32 = 4;
/// A piece of new bytes, and one of the game's bank.
const NEW: u32 = 0;
const STOCK: u32 = 1;

fn word(b: &mut Vec<u8>, w: u32) {
    b.extend(w.to_le_bytes());
}

/// `rows` with their count before them.
fn rows(b: &mut Vec<u8>, rows: &[&[u8]]) {
    word(b, len32(rows.len()));
    for r in rows {
        b.extend(*r);
    }
}

/// `w` as a word record.
fn words(w: &[u32]) -> Vec<Vec<u8>> {
    w.iter().map(|x| x.to_le_bytes().to_vec()).collect()
}

fn refs(v: &[Vec<u8>]) -> Vec<&[u8]> {
    v.iter().map(Vec::as_slice).collect()
}

/// What a car adds to one audio settings file `stock` of `names` names: `data`, its index records
/// (`short`, `long`), places, names and the places of names.
struct Added<'a> {
    stock: &'a [u8],
    names: u32,
    data: Vec<u8>,
    short: Vec<Vec<u8>>,
    long: Vec<Vec<u8>>,
    places: [Vec<u32>; 3],
    own: Vec<(u32, u32)>,
    named: Vec<u32>,
}

fn added(a: &Added<'_>) -> Vec<u8> {
    let mut b = Vec::new();
    word(&mut b, len32(a.stock.len()));
    b.extend(fnv(a.stock).to_le_bytes());
    word(&mut b, a.names);
    word(&mut b, len32(a.data.len()));
    b.extend(&a.data);
    rows(&mut b, &refs(&a.short));
    rows(&mut b, &refs(&a.long));
    for p in &a.places {
        rows(&mut b, &refs(&words(p)));
    }
    let names: Vec<Vec<u8>> = (a.own.iter())
        .map(|&(h, f)| [h.to_le_bytes(), f.to_le_bytes()].concat())
        .collect();
    rows(&mut b, &refs(&names));
    rows(&mut b, &refs(&words(&a.named)));
    b
}

/// An index record: `key`, then offset 0.
fn key(key: &[u8]) -> Vec<u8> {
    [key, &0u32.to_le_bytes()].concat()
}

/// `name`'s engine object (type 9, keyed by the car's name as the real one is), naming its sound
/// list (a name of its own) and a group.
fn objects(name: &str, over: &Over<'_>) -> Vec<u8> {
    let mut data = vec![ENGINE, 0, 0, 0];
    word(&mut data, over.object_names);
    word(&mut data, 0);
    let sounds = format!("{name}_sounds");
    added(&Added {
        stock: over.objects,
        names: over.object_names,
        data,
        short: vec![key(&joaat(name).to_le_bytes())],
        long: vec![key(&name_hash(name).to_le_bytes())],
        places: [vec![], vec![], vec![8]],
        own: vec![(joaat(&sounds), 1)],
        named: vec![4],
    })
}

/// `name`'s sound list record: its volume after [`VOLUME_HEAD`], and its bank's place.
fn records(name: &str, over: &Over<'_>) -> Vec<u8> {
    let mut data = vec![RECORD, 0, 0, 0];
    data.extend(VOLUME_HEAD);
    data.extend(VOLUME.to_le_bytes());
    data.extend([0, 0]);
    word(&mut data, 0);
    added(&Added {
        stock: over.records,
        names: over.record_names,
        data,
        short: vec![key(&joaat(&format!("{name}_sounds")).to_le_bytes())],
        long: vec![],
        places: [vec![], vec![12], vec![]],
        own: vec![],
        named: vec![],
    })
}

/// The game's bank `stock` with [`RECORDINGS`] after its first 4 bytes.
fn bank(stock: &[u8]) -> Vec<u8> {
    let rest = len32(stock.len()).saturating_sub(BANK_HEAD);
    let mut b = Vec::new();
    word(&mut b, len32(stock.len()));
    b.extend(fnv(stock).to_le_bytes());
    word(&mut b, len32(stock.len() + RECORDINGS.len()));
    word(&mut b, 3);
    for w in [STOCK, BANK_HEAD, 0, NEW, len32(RECORDINGS.len())] {
        word(&mut b, w);
    }
    b.extend(RECORDINGS);
    for w in [STOCK, rest, BANK_HEAD] {
        word(&mut b, w);
    }
    b
}

/// The `.hzsound` of the car `name` over the game's entries `over`.
#[must_use]
pub fn file(name: &str, over: &Over<'_>) -> Vec<u8> {
    let mut volume = Vec::new();
    rows(&mut volume, &refs(&words(&[VOLUME_AT])));
    let mut b = MAGIC.to_vec();
    for part in [
        objects(name, over),
        records(name, over),
        bank(over.bank),
        volume,
    ] {
        word(&mut b, len32(part.len()));
        b.extend(part);
    }
    b
}
