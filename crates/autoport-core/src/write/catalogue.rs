//! The vehicle catalogue `lights_and_vehicleinfo` with new vehicles cloned from stock donors (M2).
//!
//! The table is one PSO resource (layout and where it is: FORMATS.md -> "The vehicle catalogue").
//! [`extend`] adds, for each [`AddOn`], a copy of its donor's rows in the pools a vehicle needs to
//! be known: its group, the appearances and presets linked to the group's family key, and its
//! model definition, with fresh keys, the add-on's model hash and name, and its `vehicleinfostr`
//! (and optionally `handlinginfo`) dependency. The new rows are registered in the root vector.
//! An add-on's own values ([`Set`]) then go in the fields the table's schema names. Wheels, plates,
//! attachments and a model's own component catalogue are left as the donor's.
//!
//! Ported from Vehicle Forge (GPL-3.0, <https://github.com/zexrox/vehicle-forge>, `b1e9ac9`):
//! `research/startup_family.py` `extend` and `linked_id` (its path without `own_body`,
//! `early_info`, wheels, plates and labels; classes, years, layouts and paint as [`Set`]s), and the helpers
//! `directory`, `address` and `model` of `research/late_vehicle_package.py`. Differences:
//! - Vehicle Forge pins the stock table by SHA-256 and the pools by their directory index; here
//!   the invariants it relies on are read from the table and checked instead: the pools by type
//!   tag, row sizes and field types from the table's own schema, pool contiguity, the root vector.
//! - Pools grow in the area that starts at the root vector and ends at the directory; when it is
//!   full, the fewest pools from its end move to the zero bytes at the end of the resource
//!   (Vehicle Forge always moves the same two there).
//! - All five dependency arrays of a model definition are copied (Vehicle Forge copies four), and
//!   the dependency keys are found by value, each exactly once.

use std::collections::{BTreeMap, BTreeSet};

use crate::hash::{joaat_exact, name_hash};
use vicerpf_core::hash::joaat;
use vicerpf_core::rpf::Entry;

mod errors;
pub use errors::{Error, Readback};

type R<T> = Result<T, Error>;
/// A row: (pool index, offset in the pool, its bytes).
type Row<'a> = (usize, usize, &'a [u8]);
/// A dependency array: (where its `cap` word is in the row, (pool index, byte offset), cap).
type Array = (usize, (usize, usize), usize);
/// A schema field: (offset, type word, extra).
type Field = (usize, u32, u32);

/// The table's name in `packs.rpf` (its key is [`name_hash`] of it).
pub const NAME: &str = "lights_and_vehicleinfo";

/// A new vehicle: `name` gets a copy of `donor`'s catalogue rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddOn {
    pub name: String,
    /// A stock model name, as the table spells it.
    pub donor: String,
    /// Also link `<name>_handlinginfo` and the handling id `name`: only with a handling row named
    /// `name` in the `vehiclehandling` staged with it (a car copy's, cloned from its donor's).
    pub handling: bool,
    /// Values set in the copied rows.
    pub sets: Vec<Set>,
}

pub use crate::ir::catalogue::{Rows, Set, Value};

/// The archive of the game that holds the table.
pub const ARCHIVE: &str = "packs.rpf";
/// The loose file Autoport stages for vise-vfs: the table whole, replaced by name.
pub const FILE: &str = "lights_and_vehicleinfo.zmt";

/// The game's own table, and which stock donor each add-on is cloned from.
#[derive(Debug, Clone)]
pub struct Stock {
    pub decoded: Vec<u8>,
    entry: Entry,
    /// Add-on name -> donor. An add-on without one is refused.
    pub donors: BTreeMap<String, String>,
    /// Add-ons with a handling row and a `handlinginfo` of their own ([`AddOn::handling`]).
    pub handling: BTreeSet<String>,
    /// Add-on name -> its own values ([`AddOn::sets`]).
    pub sets: BTreeMap<String, Vec<Set>>,
    /// Add-ons whose rows the shared tables already hold (s21 cars': `copies.rs`): in, with no
    /// row of their own here.
    pub covered: BTreeSet<String>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Built {
    /// The loose file ([`FILE`]), or the register fragment ([`Stock::fragment`]); `None` when no
    /// add-on went in.
    pub file: Option<Vec<u8>>,
    pub added: Vec<String>,
    /// Add-ons left out, with why.
    pub refused: Vec<String>,
}

impl Stock {
    /// The table from the game in `game_dir`, found by name in [`ARCHIVE`] and its nested
    /// archives, and checked to be one [`extend`] understands.
    ///
    /// # Errors
    /// The game cannot be read, the table is not there once, or is laid out otherwise.
    pub fn from_game(fs: &dyn crate::files::Files, game_dir: &std::path::Path) -> R<Self> {
        Self::read(crate::read::game::Archives::open(fs, game_dir)?)
    }

    /// Builds over `decoded` (the game's table with other records added, as s21's) instead of
    /// the game's own.
    ///
    /// # Errors
    /// `decoded` is laid out otherwise than [`extend`] understands.
    pub fn over(&mut self, decoded: Vec<u8>) -> R<()> {
        Table::parse(&decoded).map_err(|e| Error::InTable(Box::new(e)))?;
        self.decoded = decoded;
        Ok(())
    }

    /// [`Self::from_game`] from a game already open.
    fn read(mut game: crate::read::game::Archives) -> R<Self> {
        let (archive, entry) = game.find(ARCHIVE, name_hash(NAME))?;
        if entry.ty.and_then(|t| game.ext(t)) != Some("zmt") {
            return Err(Error::NotZmt);
        }
        let decoded = game.read_entry(archive, &entry)?;
        Table::parse(&decoded).map_err(|e| Error::InTable(Box::new(e)))?;
        Ok(Self {
            decoded,
            entry,
            donors: BTreeMap::new(),
            handling: BTreeSet::new(),
            sets: BTreeMap::new(),
            covered: BTreeSet::new(),
        })
    }

    /// The table with as many of `vehicles` as go in, in order (each is tried with those before
    /// it that went in), as the loose file vise-vfs takes.
    #[must_use]
    pub fn build(&self, vehicles: &[String]) -> Built {
        self.made(vehicles, &|addons: &[AddOn]| {
            let t = extend(&self.decoded, addons)?;
            Ok(crate::read::game::loose(&self.entry, &t)?)
        })
    }

    /// As many of `vehicles` as go in, in order, as a register fragment ([`fragment`]) for
    /// vise-vfs to merge at its start: no room in the table needed.
    #[must_use]
    pub fn fragment(&self, vehicles: &[String]) -> Built {
        self.made(vehicles, &|addons: &[AddOn]| {
            fragment(&self.decoded, addons)
        })
    }

    /// As many of `vehicles` as `make` takes, in order (each is tried with those before it that
    /// went in), and what `make` makes of them.
    fn made(&self, vehicles: &[String], make: &dyn Fn(&[AddOn]) -> R<Vec<u8>>) -> Built {
        let mut out = Built::default();
        let mut addons: Vec<AddOn> = Vec::new();
        let (covered, vehicles): (Vec<&String>, Vec<&String>) =
            vehicles.iter().partition(|v| self.covered.contains(*v));
        out.added.extend(covered.into_iter().cloned());
        for v in vehicles {
            let Some(donor) = self.donors.get(v) else {
                out.refused
                    .push(format!("{v}: no stock donor known for its catalogue rows"));
                continue;
            };
            addons.push(AddOn {
                name: v.clone(),
                donor: donor.clone(),
                handling: self.handling.contains(v),
                sets: self.sets.get(v).cloned().unwrap_or_default(),
            });
            if let Err(e) = make(&addons) {
                addons.pop();
                out.refused.push(format!("{v}: catalogue: {e}"));
            }
        }
        if addons.is_empty() {
            return out;
        }
        match make(&addons) {
            Ok(file) => {
                out.file = Some(file);
                out.added.extend(addons.into_iter().map(|a| a.name));
            }
            Err(e) => out
                .refused
                .extend(addons.iter().map(|a| format!("{}: catalogue: {e}", a.name))),
        }
        out
    }
}

impl Stock {
    /// A made-up table (a donor `donor1`) as the game's, for other modules' tests.
    #[cfg(test)]
    pub(crate) fn synthetic(donors: &[(&str, &str)]) -> Self {
        let decoded = tests::synthetic(16384);
        let size = u32::try_from(decoded.len()).unwrap_or(0);
        Self {
            entry: Entry {
                name: name_hash(NAME),
                hash32: None,
                ty: Some(11),
                offset: 0,
                stored: 0,
                size: u64::from(size),
                cipher: None,
                chunks: Vec::new(),
                chunk_fmt: 0,
                digest: None,
                virt: u64::from(size),
                rsc: Some([size, 0]),
            },
            decoded,
            donors: donors
                .iter()
                .map(|(a, d)| ((*a).to_owned(), (*d).to_owned()))
                .collect(),
            handling: BTreeSet::new(),
            sets: BTreeMap::new(),
            covered: BTreeSet::new(),
        }
    }
}

const U32: usize = size_of::<u32>();
const U64: usize = size_of::<u64>();
/// Structures start at multiples of this.
const ALIGN: usize = 16;

/// The resource's header: its magic, then the root reference (`u32`), the schema, enums and
/// directory pointers, and the schema row, enum row and pool counts (`u16`).
const MAGIC_AT: usize = 0x10;
const MAGIC: &[u8] = b"0DRP";
const ROOT_REF_AT: usize = 32;
const SCHEMA_AT: usize = 40;
const ENUMS_AT: usize = 48;
const DIRECTORY_AT: usize = 56;
const SCHEMA_ROWS_AT: usize = 72;
const ENUM_ROWS_AT: usize = 74;
const POOLS_AT: usize = 76;

/// A pointer: [`VIRTUAL`] above [`SECTION_SHIFT`], the byte offset in [`SECTION_OFFSET`].
const SECTION_SHIFT: u32 = 28;
const VIRTUAL: u64 = 0x5;
const SECTION_OFFSET: u64 = 0x0FFF_FFFF;

/// A reference: the offset above [`REF_OFFSET_SHIFT`], the pool number (1-based) in [`REF_POOL`],
/// the [`REF_ZERO`] bits above [`REF_ZERO_SHIFT`] clear.
const REF_OFFSET_SHIFT: u32 = 20;
const MAX_POOL: usize = 0xFFF;
const REF_POOL: u64 = MAX_POOL as u64;
const REF_ZERO_SHIFT: u32 = 12;
const REF_ZERO: u64 = 0xFF;

/// A directory entry: tag, size (`u32`), pointer.
const DIR_ENTRY: usize = 16;
const DIR_SIZE: usize = U32;
const DIR_POINTER: usize = DIR_SIZE + U32;

/// A schema row: type, ..., the fields pointer, the size (`u32`), the field count (`u16`).
const SCHEMA_ROW: usize = 32;
const SCHEMA_FIELDS: usize = 16;
const SCHEMA_SIZE: usize = 24;
const SCHEMA_FIELD_COUNT: usize = 30;
/// A field: name hash, offset, type word, extra (`u32` each).
const FIELD: usize = 4 * U32;
const FIELD_OFFSET: usize = U32;
const FIELD_TYPE: usize = 2 * U32;
const FIELD_EXTRA: usize = 3 * U32;
/// A type word: the type code in its low bits, an array's element field number above
/// [`ELEMENT_SHIFT`].
const TYPE_CODE: u32 = 0xFFFF;
const ELEMENT_SHIFT: u32 = 16;

/// An enum row: ..., the entries pointer, the entry count (`u16`); its entries take 16 bytes each.
const ENUM_ROW: usize = 24;
const ENUM_ENTRIES: usize = 8;
const ENUM_COUNT: usize = 16;
const ENUM_ENTRY: usize = 16;
/// An enum entry: its value (`u32`), ..., its name hash (`u32`).
const ENUM_ENTRY_NAME: usize = 2 * U32;

/// An array: two count words (`u32`), then a reference.
const ARRAY_WORDS: usize = 2 * U32;
const ARRAY_COUNT: usize = U32;
const ARRAY_REF: usize = ARRAY_WORDS;

/// Row fields the writer touches (the specs below check their types). A group, an appearance and
/// a preset keep their key at [`KEY`] (a group's is its family key).
const KEY: usize = 8;
const GROUP_MODEL: usize = 24;
const APPEARANCE_FAMILY: usize = 16;
const APPEARANCE_HANDLING: usize = 20;
const PRESET_FAMILY: usize = 12;
const PRESET_HANDLING: usize = 16;
const PRESET_MODEL: usize = 24;
const PRESET_PARENT: usize = 124;
const MODEL_NAME: usize = 8;
const MODEL_HANDLING: usize = 172;

/// Suffixes tried for a free key.
const KEY_TRIES: u32 = 256;
const BYTE_VALUES: usize = u8::MAX as usize + 1;

fn get<const N: usize>(b: &[u8], at: usize) -> R<[u8; N]> {
    b.get(at..at + N)
        .and_then(|s| s.try_into().ok())
        .ok_or(Error::PastEnd { at })
}
fn u16_at(b: &[u8], at: usize) -> R<u16> {
    get(b, at).map(u16::from_le_bytes)
}
fn u32_at(b: &[u8], at: usize) -> R<u32> {
    get(b, at).map(u32::from_le_bytes)
}
fn u64_at(b: &[u8], at: usize) -> R<u64> {
    get(b, at).map(u64::from_le_bytes)
}
fn put32(b: &mut [u8], at: usize, v: u32) {
    b[at..at + U32].copy_from_slice(&v.to_le_bytes());
}
fn put64(b: &mut [u8], at: usize, v: u64) {
    b[at..at + U64].copy_from_slice(&v.to_le_bytes());
}
fn align16(x: usize) -> usize {
    x.div_ceil(ALIGN) * ALIGN
}
fn usize_of(v: u64) -> R<usize> {
    usize::try_from(v).map_err(|_| Error::TooLarge(v))
}

/// The `u32` at `at` as a size or a count.
fn usize_at(b: &[u8], at: usize) -> R<usize> {
    let v = u32_at(b, at)?;
    usize_of(u64::from(v))
}
/// The virtual-section pointer at `at` as an offset (see [`section`]).
fn section_at(b: &[u8], at: usize) -> R<usize> {
    let ptr = u64_at(b, at)?;
    section(ptr)
}

/// A pointer of the resource's virtual section: `0x5` in bits 28-31, the offset below.
fn section(ptr: u64) -> R<usize> {
    if ptr >> SECTION_SHIFT != VIRTUAL {
        return Err(Error::NotVirtual(ptr));
    }
    usize_of(ptr & SECTION_OFFSET)
}
fn pointer(at: usize) -> R<u64> {
    let at = u64::try_from(at).map_err(|_| Error::OffsetTooLarge)?;
    if at > SECTION_OFFSET {
        return Err(Error::PastPointer(at));
    }
    Ok((VIRTUAL << SECTION_SHIFT) | at)
}

/// Bytes in a pool: its number (1-based) and their offset in it.
#[derive(Debug, Clone, Copy)]
struct Pooled {
    pool: usize,
    offset: usize,
}

/// A reference into a pool: `offset << 20 | pool number`, bits 12-19 clear.
fn reference(at: Pooled) -> R<u64> {
    let Pooled { pool, offset } = at;
    if pool == 0 || pool > MAX_POOL {
        return Err(Error::PoolNumber(pool));
    }
    let offset = u64::try_from(offset).map_err(|_| Error::OffsetTooLarge)?;
    Ok((offset << REF_OFFSET_SHIFT) | pool as u64)
}

/// Field type codes of the table's schema (low 16 bits of a field's type word).
const T_STRUCT: u32 = 0x05;
const T_REF: u32 = 0x07;
const T_STRING: u32 = 0x42;
const T_HASH: u32 = 0x4A;
const T_ARRAY: u32 = 0x5C;
const T_I32: u32 = 0x14;
/// A colour: red, green, blue, alpha bytes.
const T_COLOUR: u32 = 0x15;
const RGB: usize = 3;
/// A 32-bit enum value; the field's extra word is the enum's hash.
const T_ENUM: u32 = 0x62;
const T_HASH64: u32 = 0x54F;

/// Block tags that are type codes, not structures.
const POOL_STRINGS: u32 = 0x10;
const POOL_HASHES: u32 = T_HASH;
const POOL_REFS: u32 = T_REF;

#[derive(Clone, Copy)]
enum Kind {
    Hash,
    Hash64,
    Str,
    /// An array of [`T_HASH`] (`cap: u32, count: u32, ref: u64`).
    Hashes,
    /// An array of [`T_REF`].
    Refs,
    /// A structure laid in place, with these fields of its own.
    Inline(&'static [(usize, Self)]),
}

/// A row type the writer reads or writes: its tag, its size, and the fields it touches.
struct Spec {
    what: &'static str,
    tag: u32,
    size: usize,
    fields: &'static [(usize, Kind)],
}

/// Field offsets: Vehicle Forge `startup_family.py` `extend` and `validate_body_spawn`.
const APPEARANCE: Spec = Spec {
    what: "appearance",
    tag: 0x5101_9114,
    size: 144,
    fields: &[
        (KEY, Kind::Hash),
        (APPEARANCE_FAMILY, Kind::Hash),
        (APPEARANCE_HANDLING, Kind::Hash),
    ],
};
const PRESET: Spec = Spec {
    what: "preset",
    tag: 0xFC1C_7000,
    size: 240,
    fields: &[
        (KEY, Kind::Hash),
        (PRESET_FAMILY, Kind::Hash),
        (PRESET_HANDLING, Kind::Hash),
        (PRESET_MODEL, Kind::Hash64),
        (PRESET_PARENT, Kind::Hash),
    ],
};
const GROUP: Spec = Spec {
    what: "group",
    tag: 0x7881_4510,
    size: 208,
    fields: &[(KEY, Kind::Hash), (GROUP_MODEL, Kind::Hash64)],
};
/// The arrays of dependency keys in a model definition, by where their `cap` word is.
const DEPENDENCIES: [usize; 5] = [64, 80, 96, 128, 144];
const MODEL: Spec = Spec {
    what: "model",
    tag: 0xE59A_A857,
    size: 1152,
    // name, three dependency arrays, a structure with two more, handling id
    fields: &[
        (MODEL_NAME, Kind::Str),
        (64, Kind::Hashes),
        (80, Kind::Hashes),
        (96, Kind::Hashes),
        (120, Kind::Inline(&[(8, Kind::Hashes), (24, Kind::Hashes)])),
        (MODEL_HANDLING, Kind::Hash),
    ],
};
/// Where the root keeps its vector of registered rows.
const ROOT_VECTOR: usize = 40;

#[derive(Debug, Clone, Copy)]
struct Block {
    tag: u32,
    size: usize,
    at: usize,
}

/// A parsed table, checked as far as the writer depends on it.
struct Table<'a> {
    b: &'a [u8],
    blocks: Vec<Block>,
    dir: usize,
    root: usize,
    /// Index of the root vector's pool.
    refs: usize,
    /// Where zero bytes start that no structure reaches, to the end.
    tail: usize,
}

impl<'a> Table<'a> {
    fn parse(b: &'a [u8]) -> R<Self> {
        if b.get(MAGIC_AT..MAGIC_AT + MAGIC.len()) != Some(MAGIC) {
            return Err(Error::NotPso);
        }
        let dir = section_at(b, DIRECTORY_AT)?;
        let count = usize::from(u16_at(b, POOLS_AT)?);
        let mut blocks = Vec::with_capacity(count);
        for i in 0..count {
            let at = dir + DIR_ENTRY * i;
            let size = usize_at(b, at + DIR_SIZE)?;
            let start = section_at(b, at + DIR_POINTER)?;
            if start + size > b.len() {
                return Err(Error::PoolPastEnd(i + 1));
            }
            blocks.push(Block {
                tag: u32_at(b, at)?,
                size,
                at: start,
            });
        }
        let mut t = Table {
            b,
            blocks,
            dir,
            root: 0,
            refs: 0,
            tail: 0,
        };
        for s in [&APPEARANCE, &PRESET, &GROUP, &MODEL] {
            t.check(s)?;
        }
        // The root: its vector holds every registered row, count == capacity == the whole pool.
        let root_ref = u32_at(b, ROOT_REF_AT)?;
        let (root_pool, root) = t.address(u64::from(root_ref), ROOT_VECTOR + ARRAY_REF + U64)?;
        let root_tag = t.blocks[root_pool].tag;
        t.check(&Spec {
            what: "root",
            tag: root_tag,
            size: 0,
            fields: &[(ROOT_VECTOR, Kind::Refs)],
        })?;
        let (n, cap, vec) = (
            u32_at(b, root + ROOT_VECTOR)?,
            u32_at(b, root + ROOT_VECTOR + ARRAY_COUNT)?,
            u64_at(b, root + ROOT_VECTOR + ARRAY_REF)?,
        );
        let (refs, at) = t.address(vec, 0)?;
        let pool = t.blocks[refs];
        if n != cap || at != pool.at || pool.tag != POOL_REFS || pool.size != U64 * n as usize {
            return Err(Error::RootVector);
        }
        t.root = root;
        t.refs = refs;
        t.tail = t.free_tail()?;
        Ok(t)
    }

    /// Schema row of type `tag`: (size, fields offset, field count).
    fn schema(&self, tag: u32) -> R<(usize, usize, usize)> {
        let start = section_at(self.b, SCHEMA_AT)?;
        let n = usize::from(u16_at(self.b, SCHEMA_ROWS_AT)?);
        let mut found = None;
        for j in 0..n {
            let row = start + SCHEMA_ROW * j;
            if u32_at(self.b, row)? == tag {
                if found.is_some() {
                    return Err(Error::TypeTwice(tag));
                }
                found = Some((
                    usize_at(self.b, row + SCHEMA_SIZE)?,
                    section_at(self.b, row + SCHEMA_FIELDS)?,
                    usize::from(u16_at(self.b, row + SCHEMA_FIELD_COUNT)?),
                ));
            }
        }
        found.ok_or(Error::NoType(tag))
    }

    /// The field records of type `tag`: (offset, type word, extra).
    fn fields(&self, tag: u32) -> R<(usize, Vec<Field>)> {
        let (size, named) = self.named_fields(tag)?;
        Ok((size, named.into_iter().map(|f| f.1).collect()))
    }

    /// [`Self::fields`] with each field's name hash.
    fn named_fields(&self, tag: u32) -> R<(usize, Vec<(u32, Field)>)> {
        let (size, at, n) = self.schema(tag)?;
        let mut out = Vec::with_capacity(n);
        for k in 0..n {
            let f = at + FIELD * k;
            out.push((
                u32_at(self.b, f)?,
                (
                    usize_at(self.b, f + FIELD_OFFSET)?,
                    u32_at(self.b, f + FIELD_TYPE)?,
                    u32_at(self.b, f + FIELD_EXTRA)?,
                ),
            ));
        }
        Ok((size, out))
    }

    /// The one field of `spec`'s rows named `name`, which a value of `width` bytes fits.
    fn named(&self, spec: &Spec, name: &str, width: usize) -> R<Field> {
        let (size, fields) = self.named_fields(spec.tag)?;
        let h = joaat_exact(name);
        let hit: Vec<Field> = fields
            .into_iter()
            .filter(|f| f.0 == h)
            .map(|f| f.1)
            .collect();
        match hit.as_slice() {
            [f] if f.0 + width <= size => Ok(*f),
            _ => Err(Error::NamedField {
                what: spec.what,
                field: name.to_owned(),
                count: hit.len(),
            }),
        }
    }

    /// The value of entry `name` of the enum hashed `tag`.
    fn enum_value(&self, tag: u32, name: &str) -> R<u32> {
        let start = section_at(self.b, ENUMS_AT)?;
        let n = usize::from(u16_at(self.b, ENUM_ROWS_AT)?);
        let mut rows = Vec::new();
        for j in 0..n {
            let row = start + ENUM_ROW * j;
            if u32_at(self.b, row)? == tag {
                rows.push(row);
            }
        }
        let [row] = rows.as_slice() else {
            return Err(Error::NoEnum(tag));
        };
        let at = section_at(self.b, row + ENUM_ENTRIES)?;
        let h = joaat_exact(name);
        let mut values = Vec::new();
        for k in 0..usize::from(u16_at(self.b, row + ENUM_COUNT)?) {
            let e = at + ENUM_ENTRY * k;
            if u32_at(self.b, e + ENUM_ENTRY_NAME)? == h {
                values.push(u32_at(self.b, e)?);
            }
        }
        match values.as_slice() {
            [v] => Ok(*v),
            _ => Err(Error::NoEntry {
                tag,
                entry: name.to_owned(),
            }),
        }
    }

    /// The schema says what `spec` says: its size, and each field's type at its offset.
    fn check(&self, spec: &Spec) -> R<()> {
        let (size, _) = self.fields(spec.tag)?;
        if spec.size != 0 && size != spec.size {
            return Err(Error::RowSize {
                what: spec.what,
                size,
                want: spec.size,
            });
        }
        self.check_fields(spec.what, spec.tag, spec.fields)
    }

    fn check_fields(&self, what: &'static str, tag: u32, want: &[(usize, Kind)]) -> R<()> {
        let (_, fields) = self.fields(tag)?;
        for &(off, kind) in want {
            // element records sit at offset 0 too; a named field has a non-placeholder name, so
            // match on offset and on a type other than an element's
            let hit: Vec<_> = fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.0 == off && !(off == 0 && f.1 == T_HASH))
                .collect();
            let ok = match (hit.as_slice(), kind) {
                ([(_, f)], Kind::Hash) => f.1 == T_HASH,
                ([(_, f)], Kind::Hash64) => f.1 == T_HASH64,
                ([(_, f)], Kind::Str) => f.1 == T_STRING,
                ([(_, f)], Kind::Hashes | Kind::Refs) => {
                    let element = (f.1 >> ELEMENT_SHIFT) as usize;
                    let want = if matches!(kind, Kind::Hashes) {
                        T_HASH
                    } else {
                        T_REF
                    };
                    f.1 & TYPE_CODE == T_ARRAY
                        && fields.get(element).is_some_and(|e| e.1 & TYPE_CODE == want)
                }
                ([(_, f)], Kind::Inline(inner)) => {
                    f.1 == T_STRUCT && self.check_fields(what, f.2, inner).is_ok()
                }
                _ => false,
            };
            if !ok {
                return Err(Error::Field { what, offset: off });
            }
        }
        Ok(())
    }

    /// Where `r` points: (pool index, byte offset), with `need` bytes there.
    fn address(&self, r: u64, need: usize) -> R<(usize, usize)> {
        let pool = usize_of(r & REF_POOL)?;
        if pool == 0 || pool > self.blocks.len() || (r >> REF_ZERO_SHIFT) & REF_ZERO != 0 {
            return Err(Error::NotAPool(r));
        }
        let b = self.blocks[pool - 1];
        let off = usize_of(r >> REF_OFFSET_SHIFT)?;
        if off + need > b.size {
            return Err(Error::PastPool(r));
        }
        Ok((pool - 1, b.at + off))
    }

    /// The string at reference `r`, without its NUL.
    fn string(&self, r: u64) -> R<&'a [u8]> {
        let (pool, at) = self.address(r, 1)?;
        let b = self.blocks[pool];
        if b.tag != POOL_STRINGS {
            return Err(Error::NotString);
        }
        let end = b.at + b.size;
        let n = self.b[at..end]
            .iter()
            .position(|&c| c == 0)
            .ok_or(Error::NoNul)?;
        Ok(&self.b[at..at + n])
    }

    /// Every row of the pools tagged `spec.tag`: (pool index, offset in pool, the bytes).
    fn rows(&self, spec: &Spec) -> R<Vec<Row<'a>>> {
        let mut out = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            if b.tag != spec.tag {
                continue;
            }
            if b.size % spec.size != 0 {
                return Err(Error::NotWholeRows {
                    what: spec.what,
                    pool: i + 1,
                });
            }
            for off in (0..b.size).step_by(spec.size) {
                out.push((i, off, &self.b[b.at + off..b.at + off + spec.size]));
            }
        }
        Ok(out)
    }

    /// The pools from the root vector's pool to the directory, by address. They must follow each
    /// other with less than 16 zero bytes between them, and the last end before the directory.
    fn area(&self) -> R<Vec<usize>> {
        let start = self.blocks[self.refs].at;
        let mut inside: Vec<usize> = (0..self.blocks.len())
            .filter(|&i| (start..self.dir).contains(&self.blocks[i].at))
            .collect();
        inside.sort_by_key(|&i| self.blocks[i].at);
        let mut cursor = start;
        for &i in &inside {
            let b = self.blocks[i];
            if b.at < cursor
                || b.at - cursor >= ALIGN
                || self.b[cursor..b.at].iter().any(|&c| c != 0)
            {
                return Err(Error::NotContiguous(i + 1));
            }
            cursor = b.at + b.size;
        }
        if cursor > self.dir
            || self.dir - cursor >= ALIGN
            || self.b[cursor..self.dir].iter().any(|&c| c != 0)
        {
            return Err(Error::PoolsEnd);
        }
        Ok(inside)
    }

    /// The pool tagged `tag` in [`Table::area`], which must be exactly one.
    fn target(&self, area: &[usize], tag: u32, what: &'static str) -> R<usize> {
        match area
            .iter()
            .copied()
            .filter(|&i| self.blocks[i].tag == tag)
            .collect::<Vec<_>>()
            .as_slice()
        {
            [one] => Ok(*one),
            _ => Err(Error::NoGrowPool(what)),
        }
    }

    /// Start of the zero bytes at the end that no block, schema or enum reaches.
    fn free_tail(&self) -> R<usize> {
        let b = self.b;
        let mut end = self.dir + DIR_ENTRY * self.blocks.len();
        for x in &self.blocks {
            end = end.max(x.at + x.size);
        }
        let schema = section_at(b, SCHEMA_AT)?;
        let n = usize::from(u16_at(b, SCHEMA_ROWS_AT)?);
        end = end.max(schema + SCHEMA_ROW * n);
        for j in 0..n {
            let row = schema + SCHEMA_ROW * j;
            let at = section_at(b, row + SCHEMA_FIELDS)?;
            end = end.max(at + FIELD * usize::from(u16_at(b, row + SCHEMA_FIELD_COUNT)?));
        }
        let enums = section_at(b, ENUMS_AT)?;
        let n = usize::from(u16_at(b, ENUM_ROWS_AT)?);
        end = end.max(enums + ENUM_ROW * n);
        for j in 0..n {
            let row = enums + ENUM_ROW * j;
            let at = section_at(b, row + ENUM_ENTRIES)?;
            end = end.max(at + ENUM_ENTRY * usize::from(u16_at(b, row + ENUM_COUNT)?));
        }
        let last = b.iter().rposition(|&c| c != 0).map_or(0, |p| p + 1);
        Ok(align16(end.max(last)).min(b.len()))
    }
}

/// A vehicle's rows as the table holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vehicle {
    pub group: Vec<u8>,
    pub appearances: Vec<Vec<u8>>,
    pub presets: Vec<Vec<u8>>,
    pub model: Vec<u8>,
    /// The model's dependency keys, all arrays in order.
    pub dependencies: Vec<u32>,
    /// Every row above is in the root vector.
    pub registered: bool,
}

fn one<T>(mut v: Vec<T>, what: &str) -> R<T> {
    match v.len() {
        1 => Ok(v.remove(0)),
        0 => Err(Error::NoneOf(what.to_owned())),
        count => Err(Error::Many {
            count,
            what: what.to_owned(),
        }),
    }
}

/// The dependency arrays of a model row: (cap offset, (pool, byte offset), cap).
fn dependency_arrays(t: &Table<'_>, row: &[u8]) -> R<Vec<Array>> {
    let mut out = Vec::new();
    for f in DEPENDENCIES {
        let cap = u32_at(row, f)?;
        let n = u32_at(row, f + ARRAY_COUNT)?;
        let r = u64_at(row, f + ARRAY_REF)?;
        if cap == 0 && n == 0 && r == 0 {
            continue;
        }
        let cap = cap as usize;
        let at = t.address(r, U32 * cap)?;
        if t.blocks[at.0].tag != POOL_HASHES || n as usize > cap {
            return Err(Error::NotKeyList);
        }
        out.push((f, at, cap));
    }
    Ok(out)
}

fn find_vehicle(t: &Table<'_>, name: &str) -> R<(Vehicle, Vec<u64>)> {
    let id = name_hash(name);
    let at64 = |r: &[u8], o| u64_at(r, o).unwrap_or(0);
    let at32 = |r: &[u8], o| u32_at(r, o).unwrap_or(0);
    let groups: Vec<_> = t
        .rows(&GROUP)?
        .into_iter()
        .filter(|r| at64(r.2, GROUP_MODEL) == id)
        .collect();
    let group = one(groups, &format!("{name} group"))?;
    let family = at32(group.2, KEY);
    let appearances: Vec<_> = t
        .rows(&APPEARANCE)?
        .into_iter()
        .filter(|r| at32(r.2, APPEARANCE_FAMILY) == family)
        .collect();
    let presets: Vec<_> = t
        .rows(&PRESET)?
        .into_iter()
        .filter(|r| at32(r.2, PRESET_FAMILY) == family)
        .collect();
    if appearances.is_empty()
        || presets.is_empty()
        || presets.iter().any(|r| at64(r.2, PRESET_MODEL) != id)
    {
        return Err(Error::NotFamily(name.to_owned()));
    }
    let model = model_row(t, name)?;
    let mut dependencies = Vec::new();
    for (_, (_, at), cap) in dependency_arrays(t, model.2)? {
        for k in 0..cap {
            dependencies.push(u32_at(t.b, at + U32 * k)?);
        }
    }
    let rows: Vec<&Row<'_>> = std::iter::once(&group)
        .chain(&appearances)
        .chain(&presets)
        .chain(std::iter::once(&model))
        .collect();
    let mut refs = Vec::with_capacity(rows.len());
    for r in &rows {
        refs.push(reference(Pooled {
            pool: r.0 + 1,
            offset: r.1,
        })?);
    }
    let rv = t.blocks[t.refs];
    let mut missing: BTreeSet<u64> = refs.iter().copied().collect();
    for k in 0..rv.size / U64 {
        if missing.is_empty() {
            break;
        }
        missing.remove(&u64_at(t.b, rv.at + U64 * k)?);
    }
    let registered = missing.is_empty();
    Ok((
        Vehicle {
            group: group.2.to_vec(),
            appearances: appearances.iter().map(|r| r.2.to_vec()).collect(),
            presets: presets.iter().map(|r| r.2.to_vec()).collect(),
            model: model.2.to_vec(),
            dependencies,
            registered,
        },
        refs,
    ))
}

/// The model row named `name` (any case).
fn model_row<'a>(t: &Table<'a>, name: &str) -> R<Row<'a>> {
    let mut models = Vec::new();
    for r in t.rows(&MODEL)? {
        let model_name = u64_at(r.2, MODEL_NAME)?;
        if t.string(model_name)?.eq_ignore_ascii_case(name.as_bytes()) {
            models.push(r);
        }
    }
    one(models, &format!("{name} model"))
}

/// The rows of vehicle `name` in `table` (a model name as the table spells it, any case).
///
/// # Errors
/// The table is not one the writer understands, or the vehicle's rows are missing or ambiguous.
pub fn vehicle(table: &[u8], name: &str) -> R<Vehicle> {
    let t = Table::parse(table)?;
    find_vehicle(&t, name).map(|v| v.0)
}

/// `sets` of `which` rows in `row`, a new row of `spec`'s type.
fn apply(t: &Table<'_>, spec: &Spec, which: Rows, sets: &[Set], row: &mut [u8]) -> R<()> {
    for s in sets.iter().filter(|s| s.rows == which) {
        let (off, ty, extra) = t.named(spec, &s.field, U32)?;
        let kind = |want: &[u32]| {
            if want.contains(&ty) {
                Ok(())
            } else {
                Err(Error::FieldKind {
                    what: spec.what,
                    field: s.field.clone(),
                })
            }
        };
        match &s.value {
            Value::Enum(entry) => {
                kind(&[T_ENUM])?;
                put32(row, off, t.enum_value(extra, entry)?);
            }
            Value::I32(v) => {
                kind(&[T_I32])?;
                row[off..off + U32].copy_from_slice(&v.to_le_bytes());
            }
            Value::SameAs(model) => {
                kind(if which == Rows::Model {
                    &[T_HASH, T_I32, T_ENUM]
                } else {
                    &[]
                })?;
                let from = model_row(t, model)?.2;
                row[off..off + U32].copy_from_slice(&from[off..off + U32]);
            }
            Value::Rgb(rgb) => {
                kind(&[T_COLOUR])?;
                row[off..off + RGB].copy_from_slice(rgb);
            }
            Value::Hash(key) => {
                kind(&[T_HASH])?;
                put32(row, off, *key);
            }
        }
    }
    Ok(())
}

/// What the 1 MiB limit of a pool counts: the pool grown in place, or only its new bytes (a
/// register fragment's block, which vise-vfs lays beside the stock one when both do not fit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Room {
    Pool,
    Added,
}

/// Bytes appended to pools, by pool index, and where they hold references to other new bytes.
struct Additions {
    by_pool: BTreeMap<usize, Vec<u8>>,
    /// (pool index, offset in its new bytes) of each reference to new bytes.
    refs_at: Vec<(usize, usize)>,
    room: Room,
}

/// Vehicle Forge's limit on a pool (`StartupCapacityError`); no stock pool is larger. vise-vfs's
/// limit on a register block (`MOST`) is the same.
const POOL_LIMIT: usize = 1 << 20;

impl Additions {
    const fn new(room: Room) -> Self {
        Self {
            by_pool: BTreeMap::new(),
            refs_at: Vec::new(),
            room,
        }
    }

    fn add(&mut self, t: &Table<'_>, pool: usize, bytes: &[u8]) -> R<u64> {
        let extra = self.by_pool.entry(pool).or_default();
        let off = t.blocks[pool].size + extra.len();
        let counted = match self.room {
            Room::Pool => off,
            Room::Added => extra.len(),
        };
        if counted + bytes.len() > POOL_LIMIT {
            return Err(Error::PoolLimit(pool + 1));
        }
        extra.extend_from_slice(bytes);
        reference(Pooled {
            pool: pool + 1,
            offset: off,
        })
    }

    /// [`Self::add`] of a row that holds references to new bytes at `refs` (offsets in the row).
    fn add_row(&mut self, t: &Table<'_>, pool: usize, row: &[u8], refs: &[usize]) -> R<u64> {
        let start = self.by_pool.get(&pool).map_or(0, Vec::len);
        let r = self.add(t, pool, row)?;
        self.refs_at
            .extend(refs.iter().map(|at| (pool, start + at)));
        Ok(r)
    }
}

/// Which of `wanted` occur anywhere in `hay` as 4 little-endian bytes.
fn present(hay: &[u8], wanted: &BTreeSet<u32>) -> BTreeSet<u32> {
    // a first-byte filter keeps this one pass cheap without optimisation (tests)
    let mut first = [false; BYTE_VALUES];
    for v in wanted {
        first[usize::from(v.to_le_bytes()[0])] = true;
    }
    let mut found = BTreeSet::new();
    for (at, window) in hay.windows(U32).enumerate() {
        if first[usize::from(hay[at])] {
            let v = u32::from_le_bytes(window.try_into().unwrap_or_default());
            if wanted.contains(&v) {
                found.insert(v);
            }
        }
    }
    found
}

/// A new 32-bit key for each donor key: Jenkins one-at-a-time of `<name>_<key:08x>`, then of
/// `..._<n>` while it is 0, taken, or anywhere in the stock table (Vehicle Forge `linked_id`).
fn new_keys(
    stock: &[u8],
    name: &str,
    keys: &[u32],
    reserved: &BTreeSet<u32>,
) -> R<BTreeMap<u32, u32>> {
    let stem = |k: u32, n: u32| {
        if n == 0 {
            format!("{name}_{k:08x}")
        } else {
            format!("{name}_{k:08x}_{n}")
        }
    };
    let first: BTreeSet<u32> = keys.iter().map(|&k| joaat(&stem(k, 0))).collect();
    let taken_first = present(stock, &first);
    let mut ids = BTreeMap::new();
    for &k in keys {
        if ids.contains_key(&k) {
            return Err(Error::DonorKeyTwice {
                name: name.to_owned(),
                key: k,
            });
        }
        let mut got = None;
        for n in 0..KEY_TRIES {
            let v = joaat(&stem(k, n));
            let in_stock = if n == 0 {
                taken_first.contains(&v)
            } else {
                !present(stock, &BTreeSet::from([v])).is_empty()
            };
            if v != 0 && !reserved.contains(&v) && !ids.values().any(|&x| x == v) && !in_stock {
                got = Some(v);
                break;
            }
        }
        let id = got.ok_or_else(|| Error::NoFreeKey {
            name: name.to_owned(),
            key: k,
        })?;
        ids.insert(k, id);
    }
    Ok(ids)
}

/// The pools the writer appends to.
struct Targets {
    appearance: usize,
    preset: usize,
    group: usize,
    model: usize,
    strings: usize,
    hashes: usize,
}

/// The donor's model definition with the add-on's name and its dependency keys, copied with the
/// add-on's own `vehicleinfostr` (and `handlinginfo`).
fn clone_model(
    t: &Table<'_>,
    to: &Targets,
    add: &AddOn,
    from: &[u8],
    adds: &mut Additions,
) -> R<u64> {
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    let handling_id = (joaat(donor), joaat(name));
    let mut model = from.to_vec();
    let arrays = dependency_arrays(t, from)?;
    let (pool, lo) = arrays
        .iter()
        .map(|a| a.1)
        .min_by_key(|a| a.1)
        .ok_or_else(|| Error::NoDependencies(donor.to_owned()))?;
    let words: usize = arrays.iter().map(|a| a.2).sum();
    let hi = arrays.iter().map(|a| a.1.1 + U32 * a.2).max().unwrap_or(lo);
    if arrays.iter().any(|a| a.1.0 != pool) || hi - lo != U32 * words {
        return Err(Error::NotOneAllocation(donor.to_owned()));
    }
    let mut payload = t.b[lo..hi].to_vec();
    let mut swap = |old: &str, new: &str| -> R<()> {
        let (old, new) = (joaat(old), joaat(new));
        let at: Vec<usize> = (0..words)
            .filter(|k| u32_at(&payload, U32 * k).is_ok_and(|v| v == old))
            .collect();
        let [k] = at.as_slice() else {
            return Err(Error::Dependency {
                donor: donor.to_owned(),
                key: old,
            });
        };
        put32(&mut payload, U32 * k, new);
        Ok(())
    };
    swap(
        &format!("{donor}/vehicleinfostr"),
        &format!("{name}_vehicleinfostr"),
    )?;
    if add.handling {
        if u32_at(&model, MODEL_HANDLING)? != handling_id.0 {
            return Err(Error::HandlingId(donor.to_owned()));
        }
        put32(&mut model, MODEL_HANDLING, handling_id.1);
        swap(
            &format!("{donor}/handlinginfo"),
            &format!("{name}_handlinginfo"),
        )?;
    }
    let base = adds.add(t, to.hashes, &payload)?;
    for (field, (_, at), _) in &arrays {
        put64(
            &mut model,
            field + ARRAY_REF,
            base + (((at - lo) as u64) << REF_OFFSET_SHIFT),
        );
    }
    apply(t, &MODEL, Rows::Model, &add.sets, &mut model)?;
    let mut text = name.as_bytes().to_vec();
    text.push(0);
    put64(&mut model, MODEL_NAME, adds.add(t, to.strings, &text)?);
    let refs: Vec<usize> = arrays
        .iter()
        .map(|(field, ..)| field + ARRAY_REF)
        .chain([MODEL_NAME])
        .collect();
    adds.add_row(t, to.model, &model, &refs)
}

/// Clones `add`'s donor rows into `adds`, returning the new rows' references.
fn clone_vehicle(
    t: &Table<'_>,
    to: &Targets,
    add: &AddOn,
    adds: &mut Additions,
    reserved: &mut BTreeSet<u32>,
) -> R<Vec<u64>> {
    let (name, donor) = (add.name.as_str(), add.donor.as_str());
    if !crate::read::changeset::valid_name(name) {
        return Err(Error::InvalidName(name.to_owned()));
    }
    let id = name_hash(name);
    let key = id.to_le_bytes();
    if t.b.windows(key.len()).any(|w| w == key)
        || !present(t.b, &BTreeSet::from([joaat(name)])).is_empty()
    {
        return Err(Error::HashTaken(name.to_owned()));
    }
    let (from, _) = find_vehicle(t, donor).map_err(|e| Error::Donor {
        donor: donor.to_owned(),
        error: Box::new(e),
    })?;
    let family = u32_at(&from.group, KEY)?;
    let keys: Vec<u32> = std::iter::once(&from.group)
        .chain(&from.appearances)
        .chain(&from.presets)
        .map(|r| u32_at(r, KEY))
        .collect::<R<_>>()?;
    let ids = new_keys(t.b, name, &keys, reserved)?;
    let key = |k: u32| ids[&k];
    let handling_id = (joaat(donor), joaat(name));
    let mut refs = Vec::new();

    for r in &from.appearances {
        let mut r = r.clone();
        if add.handling {
            if u32_at(&r, APPEARANCE_HANDLING)? != handling_id.0 {
                return Err(Error::AppearanceHandling(donor.to_owned()));
            }
            put32(&mut r, APPEARANCE_HANDLING, handling_id.1);
        }
        let k = key(u32_at(&r, KEY)?);
        put32(&mut r, KEY, k);
        put32(&mut r, APPEARANCE_FAMILY, key(family));
        apply(t, &APPEARANCE, Rows::Appearances, &add.sets, &mut r)?;
        refs.push(adds.add(t, to.appearance, &r)?);
    }
    for r in &from.presets {
        let mut r = r.clone();
        if add.handling {
            if u32_at(&r, PRESET_HANDLING)? != handling_id.0 {
                return Err(Error::PresetHandling(donor.to_owned()));
            }
            put32(&mut r, PRESET_HANDLING, handling_id.1);
        }
        let k = key(u32_at(&r, KEY)?);
        put32(&mut r, KEY, k);
        put32(&mut r, PRESET_FAMILY, key(family));
        put64(&mut r, PRESET_MODEL, id);
        if let Some(&p) = ids.get(&u32_at(&r, PRESET_PARENT)?) {
            put32(&mut r, PRESET_PARENT, p);
        }
        refs.push(adds.add(t, to.preset, &r)?);
    }
    let mut group = from.group.clone();
    put32(&mut group, KEY, key(family));
    put64(&mut group, GROUP_MODEL, id);
    refs.push(adds.add(t, to.group, &group)?);

    refs.push(clone_model(t, to, add, &from.model, adds)?);

    if ids.values().any(|v| reserved.contains(v)) {
        return Err(Error::KeyShared(name.to_owned()));
    }
    reserved.extend(ids.values());
    Ok(refs)
}

/// `stock` with each of `addons` added; `stock` again, byte for byte, when there is none.
///
/// Every new row is a donor row with its keys, model hash and name replaced, appended to the pool
/// of its type where pools can grow, and registered in the root vector. The result is the same
/// size as `stock`. Afterwards every pool's old bytes are checked to be unchanged and each
/// add-on and donor read back.
///
/// # Errors
/// The table is not one the writer understands (another game version), a name is invalid or
/// taken, a donor is missing or not laid out as expected, or the rows do not fit.
pub fn extend(stock: &[u8], addons: &[AddOn]) -> R<Vec<u8>> {
    let t = Table::parse(stock)?;
    let area = t.area()?;
    let (mut adds, refs) = additions(&t, &area, addons, Room::Pool)?;
    let packed: Vec<u8> = refs.iter().flat_map(|r| r.to_le_bytes()).collect();
    if !packed.is_empty() {
        adds.add(&t, t.refs, &packed)?;
    }
    let mut out = relocate(&t, &area, &adds.by_pool)?;
    let n = u32::try_from(refs.len()).map_err(|_| Error::TooManyRows)?;
    let count = u32_at(&out, t.root + ROOT_VECTOR)? + n;
    put32(&mut out, t.root + ROOT_VECTOR, count);
    put32(&mut out, t.root + ROOT_VECTOR + ARRAY_COUNT, count);
    verify(&t, &out, addons, &refs)?;
    Ok(out)
}

/// Each of `addons`' rows cloned into new bytes of the pools of `area` (`room` says what their
/// limit counts), and the new rows' references, in the order the root vector takes them.
fn additions(
    t: &Table<'_>,
    area: &[usize],
    addons: &[AddOn],
    room: Room,
) -> R<(Additions, Vec<u64>)> {
    let to = Targets {
        appearance: t.target(area, APPEARANCE.tag, "appearance")?,
        preset: t.target(area, PRESET.tag, "preset")?,
        group: t.target(area, GROUP.tag, "group")?,
        model: t.target(area, MODEL.tag, "model")?,
        strings: t.target(area, POOL_STRINGS, "string")?,
        hashes: t.target(area, POOL_HASHES, "key list")?,
    };
    let mut adds = Additions::new(room);
    let mut reserved = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut refs = Vec::new();
    for a in addons {
        if !names.insert(a.name.as_str()) {
            return Err(Error::AddedTwice(a.name.clone()));
        }
        refs.extend(clone_vehicle(t, &to, a, &mut adds, &mut reserved)?);
    }
    Ok((adds, refs))
}

/// `S21REG01`: magic, then the block, record and fix-up counts (`u32` at 8, 12, 16); from 24 each
/// block `{type: u32, length: u32, bytes padded to 16}`, then records and fix-ups, `{u32, u32}`
/// each (`s21build/register.rs`, vise-vfs `table_merge.hpp`).
const FRAGMENT_MAGIC: &[u8] = b"S21REG01";
const FRAGMENT_HEAD: usize = 24;

/// Each of `addons`' rows as a register fragment (`S21REG01`) over `stock`, for vise-vfs to merge.
///
/// One block per pool that takes new rows, holding them; a record for each row the
/// root vector would take; a fix-up at each reference to new bytes (a model's key lists and name).
/// The rows' other references stay those of the stock rows they are cloned from. vise-vfs lays a
/// block beside the stock one of its type when the two together pass 1 MiB, so the rows need no
/// room in the table, only each block at most 1 MiB.
///
/// # Errors
/// As [`extend`], but for room: the table is not one the writer understands, a name is invalid
/// or taken, a donor is missing or not laid out as expected, or a block would pass 1 MiB.
pub fn fragment(stock: &[u8], addons: &[AddOn]) -> R<Vec<u8>> {
    let t = Table::parse(stock)?;
    let area = t.area()?;
    let (adds, refs) = additions(&t, &area, addons, Room::Added)?;
    let pools: Vec<usize> = adds.by_pool.keys().copied().collect();
    // a reference to new bytes as (fragment block, offset in it)
    let block_of = |pool: usize| pools.iter().position(|&other| other == pool);
    let local = |value: u64| -> R<(usize, usize)> {
        let number = usize_of(value & REF_POOL)?;
        let offset = usize_of(value >> REF_OFFSET_SHIFT)?;
        number
            .checked_sub(1)
            .and_then(|pool| {
                let block = block_of(pool)?;
                Some((block, offset.checked_sub(t.blocks[pool].size)?))
            })
            .ok_or(Error::NotAdded(value))
    };
    let mut blocks: Vec<Vec<u8>> = adds.by_pool.values().cloned().collect();
    let mut fixes = Vec::new();
    for &(pool, at) in &adds.refs_at {
        let block = block_of(pool).ok_or(Error::PoolNumber(pool + 1))?;
        let value = u64_at(&blocks[block], at)?;
        let (to, offset) = local(value)?;
        let moved = reference(Pooled {
            pool: to + 1,
            offset,
        })?;
        put64(&mut blocks[block], at, moved);
        fixes.push((block, at));
    }
    let records = refs
        .iter()
        .map(|&value| local(value))
        .collect::<R<Vec<_>>>()?;
    let word = |v: usize| u32::try_from(v).map_err(|_| Error::TooManyRows);
    let mut out = FRAGMENT_MAGIC.to_vec();
    for count in [blocks.len(), records.len(), fixes.len()] {
        out.extend(word(count)?.to_le_bytes());
    }
    out.resize(FRAGMENT_HEAD, 0);
    for (&pool, data) in pools.iter().zip(&blocks) {
        out.extend(t.blocks[pool].tag.to_le_bytes());
        out.extend(word(data.len())?.to_le_bytes());
        out.extend(data);
        // padded by its own length, not to the fragment's alignment
        out.resize(out.len() + align16(data.len()) - data.len(), 0);
    }
    for (block, at) in records.into_iter().chain(fixes) {
        out.extend(word(block)?.to_le_bytes());
        out.extend(word(at)?.to_le_bytes());
    }
    Ok(out)
}

/// The table with each pool of `area` holding its bytes and its additions: packed in address
/// order from the root vector's pool on, and when that passes the directory, the fewest pools
/// from the end of the area moved to the zero tail.
fn relocate(t: &Table<'_>, area: &[usize], adds: &BTreeMap<usize, Vec<u8>>) -> R<Vec<u8>> {
    let start = t.blocks[t.refs].at;
    let size = |i: usize| t.blocks[i].size + adds.get(&i).map_or(0, Vec::len);
    // where the last pool of `pools` ends when packed from `from`
    let end = |pools: &[usize], from: usize| {
        pools
            .iter()
            .fold((from, from), |(p, _), &i| {
                (align16(p + size(i)), p + size(i))
            })
            .1
    };
    let mut tail_pools = 0;
    loop {
        let (main, moved) = area.split_at(area.len() - tail_pools);
        if end(main, start) <= t.dir && end(moved, t.tail) <= t.b.len() {
            break;
        }
        if tail_pools == area.len() {
            return Err(Error::NoFit);
        }
        tail_pools += 1;
    }
    let mut out = t.b.to_vec();
    out[start..t.dir].fill(0);
    let (main, moved) = area.split_at(area.len() - tail_pools);
    let place = |i: usize, at: &mut usize, out: &mut Vec<u8>| -> R<()> {
        let b = t.blocks[i];
        let n = size(i);
        out[*at..*at + b.size].copy_from_slice(&t.b[b.at..b.at + b.size]);
        if let Some(extra) = adds.get(&i) {
            out[*at + b.size..*at + n].copy_from_slice(extra);
        }
        let entry = t.dir + DIR_ENTRY * i;
        put32(
            out,
            entry + DIR_SIZE,
            u32::try_from(n).map_err(|_| Error::PoolTooLarge)?,
        );
        put64(out, entry + DIR_POINTER, pointer(*at)?);
        *at = align16(*at + n);
        Ok(())
    };
    let mut at = start;
    for &i in main {
        place(i, &mut at, &mut out)?;
    }
    let mut at = t.tail;
    for &i in moved {
        place(i, &mut at, &mut out)?;
    }
    Ok(out)
}

/// What [`extend`] wrote reads back: old pool bytes unchanged, new references resolve, each
/// add-on and its donor found, donor rows unchanged.
fn verify(old: &Table<'_>, out: &[u8], addons: &[AddOn], refs: &[u64]) -> R<()> {
    let t = Table::parse(out)?;
    if t.blocks.len() != old.blocks.len() {
        return Err(Readback::PoolCount.into());
    }
    for (i, (a, b)) in old.blocks.iter().zip(&t.blocks).enumerate() {
        let mut before = old.b[a.at..a.at + a.size].to_vec();
        let Some(after) = out.get(b.at..b.at + a.size) else {
            return Err(Readback::Shrank(i + 1).into());
        };
        let mut after = after.to_vec();
        // the root's count words change
        let r = old.root + ROOT_VECTOR;
        if (a.at..a.at + a.size).contains(&r) {
            before[r - a.at..r - a.at + ARRAY_WORDS].fill(0);
            after[r - a.at..r - a.at + ARRAY_WORDS].fill(0);
        }
        if a.tag != b.tag || b.size < a.size || before != after {
            return Err(Readback::Changed(i + 1).into());
        }
    }
    let rv = t.blocks[t.refs];
    let n = rv.size / U64;
    for (k, r) in refs.iter().enumerate() {
        if u64_at(out, rv.at + U64 * (n - refs.len() + k))? != *r {
            return Err(Readback::RootVector.into());
        }
        t.address(*r, 1)?;
    }
    for a in addons {
        let readback = |e| Readback::Vehicle(Box::new(e));
        let (new, _) = find_vehicle(&t, &a.name).map_err(readback)?;
        let donor = find_vehicle(&t, &a.donor).map_err(readback)?;
        let before = find_vehicle(old, &a.donor)?;
        if donor.0 != before.0
            || !new.registered
            || new.appearances.len() != before.0.appearances.len()
            || new.presets.len() != before.0.presets.len()
        {
            return Err(Readback::Rows(a.name.clone()).into());
        }
        if !new
            .dependencies
            .contains(&joaat(&format!("{}_vehicleinfostr", a.name)))
        {
            return Err(Readback::NoInfoStr(a.name.clone()).into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the synthetic table, for the test game"
)]
pub(crate) mod tests;
