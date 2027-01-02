//! The vehicle catalogue `lights_and_vehicleinfo` with new vehicles cloned from stock donors.
//!
//! The table is one PSO resource (layout and where it is: FORMATS.md -> "The vehicle catalogue").
//! [`extend`] adds, for each [`AddOn`], a copy of its donor's rows in the pools a vehicle needs to
//! be known: its group, the appearances and presets linked to the group's family key, and its
//! model definition, with fresh keys, the add-on's model hash and name, and its `vehicleinfostr`
//! (and optionally `handlinginfo`) dependency. The new rows are registered in the root vector.
//! An add-on's own values ([`Set`]) then go in the fields the table's schema names. A Vehicle
//! Forge package's own body ([`Rows::Body`]) takes its body, part, appearance and preset rows
//! (`body.rs`); any other add-on keeps the donor's wheels, plates and attachments.
//!
//! Ported from Vehicle Forge (GPL-3.0, <https://github.com/zexrox/vehicle-forge>, `b1e9ac9`):
//! `research/startup_family.py` `extend` and `linked_id` (its path without `early_info` and
//! labels; `own_body` in `body.rs`; classes, years, layouts and paint as [`Set`]s), and the helpers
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

use autoport_ir::hash::{joaat_exact, name_hash};
use autoport_ir::ir::s21::Fragment;
use vicerpf_core::rpf::Entry;

mod added;
mod body;
mod clones;
mod cloning;
mod errors;
mod record;
mod vehicles;
mod words;
use autoport_ir::le::{u16_at, u32_at, u64_at};
pub use clones::{Cloned, NoClone};
pub use cloning::{extend, fragment};
pub use errors::{Error, Readback};
use record::field_hash;
pub use record::{own_hashes, set_model_hash, set_own};
pub use vehicles::{Vehicle, vehicle};
use words::{align16, section_at, usize_at, usize_of};

type R<T> = Result<T, Error>;
/// A row: (pool index, offset in the pool, its bytes).
type Row<'a> = (usize, usize, &'a [u8]);
/// A dependency array: (where its `cap` word is in the row, (pool index, byte offset), cap).
type Array = (usize, (usize, usize), usize);
/// A schema field: (offset, type word, extra).
type Field = (usize, u32, u32);

/// The table's name in `packs.rpf` (its key is [`name_hash`] of it).
pub const NAME: &str = "lights_and_vehicleinfo";

/// A value of the enum hashed `tag`.
#[derive(Debug, Clone, Copy)]
struct EnumValue {
    tag: u32,
    value: u32,
}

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

use autoport_ir::files;
use autoport_ir::game;
use autoport_ir::ir::catalogue::Rows;
use autoport_ir::ir::catalogue::Set;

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
    /// The cars' register fragments staged as `tables/register.s21reg`
    /// ([`autoport_ir::ir::vise::REGISTER_DATA`]), decoded by the session, by the pack whose
    /// package has it (`None`: the shared one): the add-ons' rows of that package go in after it.
    pub staged: BTreeMap<Option<String>, Fragment>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Built<T = Vec<u8>> {
    /// The loose file ([`FILE`]), or the register fragment ([`Stock::fragment`]); `None` when no
    /// add-on went in.
    pub file: Option<T>,
    pub added: Vec<String>,
    /// Add-ons left out, with why.
    pub refused: Vec<String>,
}

impl<T> Built<T> {
    /// The file, and the add-ons that went in and those refused, without it.
    #[must_use]
    pub fn split(self) -> (Option<T>, Built<()>) {
        let Self {
            file,
            added,
            refused,
        } = self;
        (
            file,
            Built {
                file: None,
                added,
                refused,
            },
        )
    }
}

impl Stock {
    /// The table from the game in `game_dir`, found by name in [`ARCHIVE`] and its nested
    /// archives, and checked to be one [`extend`] understands.
    ///
    /// # Errors
    /// The game cannot be read, the table is not there once, or is laid out otherwise.
    pub fn from_game(fs: &dyn files::Files, game_dir: &std::path::Path) -> R<Self> {
        Self::read(game::Archives::open(fs, game_dir)?)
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
    fn read(mut game: game::Archives) -> R<Self> {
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
            staged: BTreeMap::new(),
        })
    }

    /// The table with as many of `vehicles` as go in, in order (each is tried with those before
    /// it that went in), as the loose file vise-vfs takes.
    #[must_use]
    pub fn build(&self, vehicles: &[String]) -> Built {
        self.made(vehicles, &|addons: &[AddOn]| {
            let t = extend(&self.decoded, addons)?;
            Ok(game::loose(&self.entry, &t)?)
        })
    }

    /// As many of `vehicles` as go in, in order, as a register fragment ([`fragment`]) for
    /// vise-vfs to merge at its start: no room in the table needed.
    #[must_use]
    pub fn fragment(&self, vehicles: &[String]) -> Built<Fragment> {
        self.made(vehicles, &|addons: &[AddOn]| {
            fragment(&self.decoded, addons)
        })
    }

    /// The add-on `name` as its rows are cloned: its donor, handling row and values; `None` with
    /// no donor known.
    fn addon(&self, name: &str) -> Option<AddOn> {
        Some(AddOn {
            name: name.to_owned(),
            donor: self.donors.get(name)?.clone(),
            handling: self.handling.contains(name),
            sets: self.sets.get(name).cloned().unwrap_or_default(),
        })
    }

    /// As many of `vehicles` as `make` takes, in order (each is tried with those before it that
    /// went in), and what `make` makes of them.
    fn made<T: Default>(&self, vehicles: &[String], make: &dyn Fn(&[AddOn]) -> R<T>) -> Built<T> {
        let mut out = Built::default();
        let mut addons: Vec<AddOn> = Vec::new();
        let (covered, vehicles): (Vec<&String>, Vec<&String>) =
            vehicles.iter().partition(|v| self.covered.contains(*v));
        out.added.extend(covered.into_iter().cloned());
        for v in vehicles {
            let Some(addon) = self.addon(v) else {
                out.refused
                    .push(format!("{v}: no stock donor known for its catalogue rows"));
                continue;
            };
            addons.push(addon);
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
    /// An array of structures of this type.
    Structs(u32),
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

/// Sets the model-row values of `sets` in `row`, a model definition that starts there.
///
/// Those of [`Rows::Model`], in a car's own `vehicleinfo` record of the type, by the names in the
/// schema and enums of `table`, the game's catalogue decoded.
///
/// # Errors
/// The table does not read, `row` is shorter than a model definition, or a value does not go in
/// (as [`extend`] refuses it).
pub fn set_model(table: &[u8], sets: &[Set], row: &mut [u8]) -> R<()> {
    let t = Table::parse(table)?;
    let size = row.len();
    let row = row.get_mut(..MODEL.size).ok_or(Error::RowSize {
        what: MODEL.what,
        size,
        want: MODEL.size,
    })?;
    vehicles::apply(&t, &MODEL, Rows::Model, sets, row)
}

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
        let h = field_hash(name);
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

    /// The entries of the enum hashed `tag`: where they start, and how many there are.
    fn enum_entries(&self, tag: u32) -> R<(usize, usize)> {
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
        Ok((at, usize::from(u16_at(self.b, row + ENUM_COUNT)?)))
    }

    /// The value of entry `name` of the enum hashed `tag`.
    fn enum_value(&self, tag: u32, name: &str) -> R<u32> {
        let (at, count) = self.enum_entries(tag)?;
        let h = joaat_exact(name);
        let mut values = Vec::new();
        for k in 0..count {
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

    /// The name hash of the one entry of the enum hashed `of.tag` whose value is `of.value`.
    fn enum_entry(&self, of: EnumValue) -> R<u32> {
        let EnumValue { tag, value } = of;
        let (at, count) = self.enum_entries(tag)?;
        let mut names = Vec::new();
        for k in 0..count {
            let e = at + ENUM_ENTRY * k;
            if u32_at(self.b, e)? == value {
                names.push(u32_at(self.b, e + ENUM_ENTRY_NAME)?);
            }
        }
        match names.as_slice() {
            [n] => Ok(*n),
            _ => Err(Error::NoEntry {
                tag,
                entry: format!("of value {value}"),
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
                ([(_, f)], Kind::Structs(tag)) => {
                    let element = (f.1 >> ELEMENT_SHIFT) as usize;
                    f.1 & TYPE_CODE == T_ARRAY
                        && fields
                            .get(element)
                            .is_some_and(|e| e.1 == T_STRUCT && e.2 == tag)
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

    /// Where the pools that can grow start: the root vector's pool, or the first of the pools
    /// that lead up to it, each less than 16 zero bytes before the next (on 1.0.2.1, the second
    /// part pool: Vehicle Forge's own body starts there, `startup_family.py` `extend`).
    fn area_start(&self) -> usize {
        let mut start = self.blocks[self.refs].at;
        while let Some(b) = self.blocks.iter().find(|b| {
            let end = b.at + b.size;
            b.at < start
                && end <= start
                && start - end < ALIGN
                && self.b[end..start].iter().all(|&c| c == 0)
        }) {
            start = b.at;
        }
        start
    }

    /// The pools from [`Self::area_start`] to the directory, by address. They must follow each
    /// other with less than 16 zero bytes between them, and the last end before the directory.
    fn area(&self) -> R<Vec<usize>> {
        let start = self.area_start();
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

#[cfg(test)]
mod tests;
