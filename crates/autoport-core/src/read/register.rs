//! Registers: resources that carry their own structure tables.
//!
//! A car's `vehicleinfo` and the game's merged `lights_and_vehicleinfo` are such. Ported from LCK
//! Car Maker 0.2 (`source/CarCore.cs`: `Reg`, `RegPiece`, `Identity`; GPL-3.0, THIRD-PARTY.txt).
//!
//! A pack's whole register against the game's ([`Reg::own`]): the records it has that the
//! game's has not, or has otherwise, copied out as an `S21REG01` piece ([`Reg::piece`]), the
//! fragment s21carloader merges (`write/s21build/register.rs`).

#![expect(
    clippy::many_single_char_names,
    reason = "the names of LCK Car Maker's code it is compared with"
)]

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::hash::name_hash as h64;
use crate::span::Span;
use vicerpf_core::hash::joaat as h32;

/// Why a register does not read, or a car can't be made from the donor's.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A game file ends before the bytes read.
    CutShort,
    /// A list of a kind of value not known (its kind).
    ListKind(u32),
    TextEnd,
    TooShort,
    NoRoot,
    /// A pointer that is not into the register's blocks.
    Unlaid,
    Outside,
    /// No structure of this name hash.
    NoStructure(u32),
    StructurePastEnd,
    ListElement,
    ListPastEnd,
    PiecePastEnd,
    ListInOtherBlock,
    /// The donor's vehicleinfo has no car record.
    NoCar,
    /// A record of the donor is named as the donor.
    DonorNamed,
    /// The new car's name is a record name of the game already.
    NameUsed(String),
    NameTooLong,
    /// The donor's car record does not load this file of its own.
    NotLoaded(&'static str),
    GameName,
    SharedChanged,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CutShort => f.write_str("a game file is cut short"),
            Self::ListKind(k) => write!(f, "a register list of an unknown kind ({k:x})"),
            Self::TextEnd => f.write_str("a register's text has no end"),
            Self::TooShort => f.write_str("a register is too short"),
            Self::NoRoot => f.write_str("a register has no root"),
            Self::Unlaid => f.write_str("a register is not laid out as expected"),
            Self::Outside => f.write_str("a register points outside itself"),
            Self::NoStructure(t) => write!(f, "a register has no structure {t:08x}"),
            Self::StructurePastEnd => f.write_str("a register structure runs past its end"),
            Self::ListElement => f.write_str("a register list without its element's kind"),
            Self::ListPastEnd => f.write_str("a register list runs past its end"),
            Self::PiecePastEnd => f.write_str("a register piece runs past the register"),
            Self::ListInOtherBlock => f.write_str("a register list in a block of another kind"),
            Self::NoCar => f.write_str("the donor's vehicleinfo has no car in it"),
            Self::DonorNamed => {
                f.write_str("a record of the donor has the donor's own name: pick another donor")
            }
            Self::NameUsed(name) => {
                write!(
                    f,
                    "the name {name} is already used in the game: pick another"
                )
            }
            Self::NameTooLong => f.write_str("the new name is longer than the donor's"),
            Self::NotLoaded(k) => write!(
                f,
                "the donor's record does not load its own {k}: pick another donor"
            ),
            Self::GameName => f.write_str("a record of the new car still has the game's name"),
            Self::SharedChanged => {
                f.write_str("a record the new car shares with the donor was changed")
            }
        }
    }
}

impl std::error::Error for Error {}

/// The bytes of `d` at `at`.
///
/// # Errors
/// The bytes end before.
pub fn cut(d: &[u8], at: Span) -> Result<&[u8], Error> {
    at.of(d).ok_or(Error::CutShort)
}

/// A list of `count` elements from `at`.
#[derive(Debug, Clone, Copy)]
struct Run {
    at: usize,
    count: usize,
}

/// A pointer of a piece to write: at `at` of block `block`, pointing to `to` (block, offset).
#[derive(Debug, Clone, Copy)]
struct Link {
    block: usize,
    at: usize,
    to: (usize, usize),
}

/// A little-endian word at `o`, for the s21 car writer too.
///
/// # Errors
/// The bytes end before.
pub fn at16(d: &[u8], o: usize) -> Result<u16, Error> {
    let b = cut(d, Span { at: o, len: 2 })?;
    Ok(u16::from_le_bytes([b[0], b[1]]))
}

/// A little-endian word at `o`, for the s21 car writer too.
///
/// # Errors
/// The bytes end before.
pub fn at32(d: &[u8], o: usize) -> Result<u32, Error> {
    let mut w = [0; size_of::<u32>()];
    let n = w.len();
    w.copy_from_slice(cut(d, Span { at: o, len: n })?);
    Ok(u32::from_le_bytes(w))
}

/// A little-endian word at `o`, for the s21 car writer too.
///
/// # Errors
/// The bytes end before.
pub fn at64(d: &[u8], o: usize) -> Result<u64, Error> {
    let mut w = [0; size_of::<u64>()];
    let n = w.len();
    w.copy_from_slice(cut(d, Span { at: o, len: n })?);
    Ok(u64::from_le_bytes(w))
}

/// A little-endian word at `o`, for the s21 car writer too.
pub fn put32(d: &mut [u8], o: usize, v: u32) {
    if let Some(s) = d.get_mut(o..o + size_of::<u32>()) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}

/// A little-endian word at `o`, for the s21 car writer too.
pub fn put64(d: &mut [u8], o: usize, v: u64) {
    if let Some(s) = d.get_mut(o..o + size_of::<u64>()) {
        s.copy_from_slice(&v.to_le_bytes());
    }
}

/// The root structure, the field holding a record's name, and a car's record.
const ROOT: u32 = 0xd25f_fb01;
const NAME_FIELD: u32 = 0xe6e1_7f14;
pub const CAR: u32 = 0xe59a_a857;
/// Where pointers point from.
const BASE: u64 = 0x5000_0000;
/// A field that only says what the next list holds.
const ELEMENT: u32 = 0x100;
/// Field kinds: a structure inside, a structure pointed to, text, lists, 32- and 64-bit hashes.
const INSIDE: u32 = 5;
const POINTED: u32 = 7;
const TEXT: u32 = 0x42;
const LIST: u32 = 0x5c;
const SHORT_LISTS: [u32; 2] = [0x50, 0x52];
const HASH32: u32 = 0x4a;
const HASH64: u32 = 0x4f;
/// A field's kind is its low byte.
const KIND_MASK: u32 = 0xff;
/// Bytes of a 32-bit and a 64-bit word, and the alignment of a piece's blocks.
const W32: usize = 4;
const W64: usize = 8;
const ALIGN: usize = 16;
/// The bytes of each scalar list kind.
const SCALARS: [(u32, usize); 18] = [
    (0x01, 1),
    (0x10, 1),
    (0x11, 1),
    (0x12, 2),
    (0x13, 2),
    (0x20, 2),
    (0x60, 2),
    (0x14, 4),
    (0x15, 4),
    (0x21, 4),
    (0x4a, 4),
    (0x4d, 4),
    (0x62, 4),
    (0x16, 8),
    (0x17, 8),
    (0x4f, 8),
    (0x33, 16),
    (0x44, 16),
];
const VECTORS: std::ops::RangeInclusive<u32> = 0x33..=0x35;
const VECTOR: usize = 16;
/// A list pointer: count, then the pointer at +8, 16 bytes; a short list: pointer, then the count
/// (u16) at +8, 12 bytes; any other pointer is 8 bytes.
const LIST_WIDTH: usize = 16;
const LIST_POINTER: usize = 8;
const SHORT_WIDTH: usize = 12;
const SHORT_COUNT: usize = 8;
/// The register's head: its length at least, the block table and its count, the structure
/// table and its count.
const HEAD: usize = 0x60;
const BLOCK_TABLE: usize = 0x38;
const BLOCK_COUNT: usize = 0x4c;
const STRUCT_TABLE: usize = 0x28;
const STRUCT_COUNT: usize = 0x48;
/// A block row: type, size at +4, pointer at +8; 16 bytes.
const BLOCK_ROW: usize = 16;
const BLOCK_SIZE: usize = 4;
const BLOCK_AT: usize = 8;
/// A structure row: hash, fields pointer at +16, size at +24, field count in the high half of
/// +28; 32 bytes.
const STRUCT_ROW: usize = 32;
const STRUCT_FIELDS: usize = 16;
const STRUCT_SIZE: usize = 24;
const STRUCT_COUNTS: usize = 28;
const HIGH_HALF: u32 = 16;
/// A field row: hash, offset at +4, kind at +8, extra at +12; 16 bytes.
const FIELD_ROW: usize = 16;
const FIELD_AT: usize = 4;
const FIELD_KIND: usize = 8;
const FIELD_EXTRA: usize = 12;
/// The root's record count and list.
const ROOT_COUNT: usize = 0x28;
const ROOT_LIST: usize = 0x30;
/// A block pointer: block number + 1 in the low 20 bits, offset above.
const BLOCK_BITS: u32 = 20;
const BLOCK_MASK: u64 = (1 << BLOCK_BITS) - 1;

#[derive(Debug, Clone)]
struct Field {
    hash: u32,
    kind: u32,
    extra: u32,
    at: usize,
}

impl Field {
    const fn k(&self) -> u32 {
        self.kind & KIND_MASK
    }
}

#[derive(Debug, Clone)]
struct Ptr {
    at: usize,
    k: u32,
    elem: Vec<Field>,
}

#[derive(Debug, Clone, Copy)]
struct Block {
    ty: u32,
    size: usize,
    at: usize,
}

/// A record of the root list: its structure, where it is, its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Rec {
    pub ty: u32,
    pub at: usize,
    pub name: u32,
}

/// A register read where it lies: borrowed from a file's bytes, or owned when made here.
#[derive(Debug)]
pub struct Reg<'d> {
    pub d: Cow<'d, [u8]>,
    blocks: Vec<Block>,
    size_of: BTreeMap<u32, usize>,
    fields: BTreeMap<u32, Vec<Field>>,
    pub recs: Vec<Rec>,
}

fn scalar_size(k: u32) -> Result<usize, Error> {
    if VECTORS.contains(&k) {
        return Ok(VECTOR);
    }
    SCALARS
        .iter()
        .find(|(kind, _)| *kind == k)
        .map(|(_, n)| *n)
        .ok_or(Error::ListKind(k))
}

const fn ptr_width(k: u32) -> usize {
    match k {
        LIST => LIST_WIDTH,
        k if k == SHORT_LISTS[0] || k == SHORT_LISTS[1] => SHORT_WIDTH,
        _ => W64,
    }
}

const fn ptr_off(k: u32) -> usize {
    if k == LIST { LIST_POINTER } else { 0 }
}

/// Text from `at` up to its zero, the zero included.
fn text_len(d: &[u8], at: usize) -> Result<usize, Error> {
    d.get(at..)
        .and_then(|t| t.iter().position(|b| *b == 0))
        .map(|e| e + 1)
        .ok_or(Error::TextEnd)
}

impl<'d> Reg<'d> {
    /// # Errors
    /// The bytes are not a register laid out as expected.
    pub fn new(d: impl Into<Cow<'d, [u8]>>) -> Result<Self, Error> {
        let d = d.into();
        if d.len() < HEAD {
            return Err(Error::TooShort);
        }
        let mut r = Self {
            d,
            blocks: Vec::new(),
            size_of: BTreeMap::new(),
            fields: BTreeMap::new(),
            recs: Vec::new(),
        };
        let blocks = at64(&r.d, BLOCK_TABLE)?;
        let t = r.off(blocks)?;
        for k in 0..usize::from(at16(&r.d, BLOCK_COUNT)?) {
            let b = t + BLOCK_ROW * k;
            let at = at64(&r.d, b + BLOCK_AT)?;
            let block = Block {
                ty: at32(&r.d, b)?,
                size: at32(&r.d, b + BLOCK_SIZE)? as usize,
                at: r.off(at)?,
            };
            r.blocks.push(block);
        }
        let structs = at64(&r.d, STRUCT_TABLE)?;
        let t = r.off(structs)?;
        for k in 0..usize::from(at16(&r.d, STRUCT_COUNT)?) {
            let a = t + STRUCT_ROW * k;
            let h = at32(&r.d, a)?;
            let fields = at64(&r.d, a + STRUCT_FIELDS)?;
            let p = r.off(fields)?;
            let n = (at32(&r.d, a + STRUCT_COUNTS)? >> HIGH_HALF) as usize;
            r.size_of.insert(h, at32(&r.d, a + STRUCT_SIZE)? as usize);
            let mut l = Vec::with_capacity(n);
            for i in 0..n {
                let f = p + FIELD_ROW * i;
                l.push(Field {
                    hash: at32(&r.d, f)?,
                    at: at32(&r.d, f + FIELD_AT)? as usize,
                    kind: at32(&r.d, f + FIELD_KIND)?,
                    extra: at32(&r.d, f + FIELD_EXTRA)?,
                });
            }
            r.fields.insert(h, l);
        }
        let root = r
            .blocks
            .iter()
            .find(|b| b.ty == ROOT)
            .ok_or(Error::NoRoot)?
            .at;
        let count = at32(&r.d, root + ROOT_COUNT)? as usize;
        let first = at64(&r.d, root + ROOT_LIST)?;
        let (_, list) = r.loc(first)?;
        for i in 0..count {
            let rec = at64(&r.d, list + W64 * i)?;
            let (ty, at) = r.loc(rec)?;
            let name = r.name_of(ty, at)?;
            r.recs.push(Rec { ty, at, name });
        }
        Ok(r)
    }

    fn off(&self, q: u64) -> Result<usize, Error> {
        q.checked_sub(BASE)
            .and_then(|o| usize::try_from(o).ok().filter(|o| *o < self.d.len()))
            .ok_or(Error::Unlaid)
    }

    /// Where a block pointer points: (structure, offset in the bytes).
    fn loc(&self, v: u64) -> Result<(u32, usize), Error> {
        let i = usize::try_from(v & BLOCK_MASK).unwrap_or(0).checked_sub(1);
        let o = usize::try_from(v >> BLOCK_BITS).unwrap_or(usize::MAX);
        match i.and_then(|i| self.blocks.get(i)) {
            Some(b) if o < b.size.max(1) => Ok((b.ty, b.at + o)),
            _ => Err(Error::Outside),
        }
    }

    /// Where structure `t` keeps its name, if it has one.
    #[must_use]
    pub fn name_at(&self, t: u32) -> Option<usize> {
        self.fields
            .get(&t)?
            .iter()
            .find(|f| f.hash == NAME_FIELD)
            .map(|f| f.at)
    }

    fn name_of(&self, t: u32, o: usize) -> Result<u32, Error> {
        self.name_at(t).map_or(Ok(0), |a| at32(&self.d, o + a))
    }

    fn size(&self, t: u32) -> Result<usize, Error> {
        self.size_of.get(&t).copied().ok_or(Error::NoStructure(t))
    }

    fn fields_of(&self, t: u32) -> Result<&[Field], Error> {
        self.fields
            .get(&t)
            .map(Vec::as_slice)
            .ok_or(Error::NoStructure(t))
    }

    /// The pointing fields of a structure, those of structures inside it too.
    fn ptrs(&self, t: u32) -> Result<Vec<Ptr>, Error> {
        let mut r = Vec::new();
        let mut pend = Vec::new();
        for f in self.fields_of(t)? {
            if f.hash == ELEMENT {
                pend.push(f.clone());
                continue;
            }
            match f.k() {
                INSIDE => {
                    for p in self.ptrs(f.extra)? {
                        r.push(Ptr {
                            at: f.at + p.at,
                            ..p
                        });
                    }
                }
                k if k == LIST || SHORT_LISTS.contains(&k) => r.push(Ptr {
                    at: f.at,
                    k,
                    elem: std::mem::take(&mut pend),
                }),
                k @ (TEXT | POINTED) => r.push(Ptr {
                    at: f.at,
                    k,
                    elem: vec![f.clone()],
                }),
                _ => {}
            }
            pend.clear();
        }
        Ok(r)
    }

    /// The hash fields of a structure: (offset, 4 or 8).
    fn hash_fields(&self, t: u32) -> Result<Vec<(usize, usize)>, Error> {
        let mut r = Vec::new();
        for f in self.fields_of(t)? {
            if f.hash == ELEMENT {
                continue;
            }
            match f.k() {
                INSIDE => {
                    for (o, n) in self.hash_fields(f.extra)? {
                        r.push((f.at + o, n));
                    }
                }
                HASH32 => r.push((f.at, W32)),
                HASH64 => r.push((f.at, W64)),
                _ => {}
            }
        }
        Ok(r)
    }

    /// How many elements a pointing field at `o` has, their structure and where (0: none).
    fn target(&self, o: usize, k: u32) -> Result<(usize, u32, usize), Error> {
        let v = at64(&self.d, o + ptr_off(k))?;
        let n = match k {
            LIST => at32(&self.d, o)? as usize,
            k if SHORT_LISTS.contains(&k) => usize::from(at16(&self.d, o + SHORT_COUNT)?),
            _ => 1,
        };
        if n == 0 || v == 0 {
            return Ok((0, 0, 0));
        }
        let (ty, at) = self.loc(v)?;
        Ok((n, ty, at))
    }

    /// Everything a structure holds, what it points to written in place: two structures say
    /// the same when this is equal.
    fn write(&self, t: u32, o: usize, m: &mut Vec<u8>) -> Result<(), Error> {
        let size = self.size(t)?;
        let mut d = self
            .d
            .get(o..o + size)
            .ok_or(Error::StructurePastEnd)?
            .to_vec();
        let ps = self.ptrs(t)?;
        for p in &ps {
            if let Some(s) = d.get_mut(p.at..p.at + ptr_width(p.k)) {
                s.fill(0);
            }
        }
        m.extend_from_slice(&d);
        for p in &ps {
            let (n, tt, at) = self.target(o + p.at, p.k)?;
            m.extend_from_slice(&u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes());
            if n == 0 {
                continue;
            }
            match p.k {
                TEXT => {
                    let len = text_len(&self.d, at)?;
                    m.extend_from_slice(&self.d[at..at + len]);
                }
                POINTED => {
                    m.extend_from_slice(&tt.to_le_bytes());
                    self.write(tt, at, m)?;
                }
                _ => self.write_list(Run { at, count: n }, &p.elem, p.elem.len(), m)?,
            }
        }
        Ok(())
    }

    fn write_list(
        &self,
        run: Run,
        e: &[Field],
        level: usize,
        m: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let Run { at, count: n } = run;
        let f = level
            .checked_sub(1)
            .and_then(|l| e.get(l))
            .ok_or(Error::ListElement)?;
        match f.k() {
            INSIDE => {
                let size = self.size(f.extra)?;
                for i in 0..n {
                    self.write(f.extra, at + i * size, m)?;
                }
            }
            LIST => {
                for i in 0..n {
                    let (c, _, a) = self.target(at + LIST_WIDTH * i, LIST)?;
                    m.extend_from_slice(&u32::try_from(c).unwrap_or(u32::MAX).to_le_bytes());
                    if c > 0 {
                        self.write_list(Run { at: a, count: c }, e, level - 1, m)?;
                    }
                }
            }
            k => {
                let len = n * scalar_size(k)?;
                let s = self.d.get(at..at + len).ok_or(Error::ListPastEnd)?;
                m.extend_from_slice(s);
            }
        }
        Ok(())
    }

    /// Every hash a structure holds, in its lists too: (offset, 4 or 8).
    fn each_hash(&self, t: u32, o: usize, see: &mut Vec<(usize, usize)>) -> Result<(), Error> {
        for (h, n) in self.hash_fields(t)? {
            see.push((o + h, n));
        }
        for p in self.ptrs(t)? {
            let (n, tt, at) = self.target(o + p.at, p.k)?;
            if n == 0 || p.k == TEXT {
                continue;
            }
            if p.k == POINTED {
                self.each_hash(tt, at, see)?;
            } else {
                self.hash_list(Run { at, count: n }, &p.elem, p.elem.len(), see)?;
            }
        }
        Ok(())
    }

    fn hash_list(
        &self,
        run: Run,
        e: &[Field],
        level: usize,
        see: &mut Vec<(usize, usize)>,
    ) -> Result<(), Error> {
        let Run { at, count: n } = run;
        let Some(f) = level.checked_sub(1).and_then(|l| e.get(l)) else {
            return Ok(());
        };
        match f.k() {
            INSIDE => {
                let size = self.size(f.extra)?;
                for i in 0..n {
                    self.each_hash(f.extra, at + i * size, see)?;
                }
            }
            LIST => {
                for i in 0..n {
                    let (c, _, a) = self.target(at + LIST_WIDTH * i, LIST)?;
                    if c > 0 {
                        self.hash_list(Run { at: a, count: c }, e, level - 1, see)?;
                    }
                }
            }
            HASH32 => see.extend((0..n).map(|i| (at + W32 * i, W32))),
            HASH64 => see.extend((0..n).map(|i| (at + W64 * i, W64))),
            _ => {}
        }
        Ok(())
    }

    fn hashes(&self, t: u32, o: usize) -> Result<Vec<(usize, usize)>, Error> {
        let mut see = Vec::new();
        self.each_hash(t, o, &mut see)?;
        Ok(see)
    }

    /// Whether record `x` of `self` says the same as record `y` of `b`.
    fn same(&self, x: Rec, b: &Reg<'_>, y: Rec) -> Result<bool, Error> {
        match (self.size_of.get(&x.ty), b.size_of.get(&y.ty)) {
            (Some(s), Some(t)) if s == t => {}
            _ => return Ok(false),
        }
        let (mut m, mut n) = (Vec::new(), Vec::new());
        self.write(x.ty, x.at, &mut m)?;
        b.write(y.ty, y.at, &mut n)?;
        Ok(m == n)
    }
}

/// The records of a pack's register that the game's has not, and those it has otherwise.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Own {
    /// Records whose structure and name the game's register has none of.
    pub added: Vec<Rec>,
    /// Records whose structure and name it has, but none that says the same.
    pub changed: Vec<Rec>,
    /// Added records that reach a structure the game's register has no layout for (a class
    /// sheet's item): vise-vfs refuses a fragment holding one whole, so they stay out.
    pub foreign: Vec<Rec>,
}

impl Reg<'_> {
    /// What `self` (a pack's register, the game's with records of its own) has that `stock`
    /// (the game's) has not, by structure and name; records without a name are compared by
    /// what they say.
    ///
    /// # Errors
    /// A record does not read.
    pub fn own(&self, stock: &Reg<'_>) -> Result<Own, Error> {
        let mut index: BTreeMap<(u32, u32), Vec<Rec>> = BTreeMap::new();
        for x in &stock.recs {
            index.entry((x.ty, x.name)).or_default().push(*x);
        }
        let mut out = Own::default();
        for x in &self.recs {
            let Some(there) = index.get(&(x.ty, x.name)) else {
                out.added.push(*x);
                continue;
            };
            let mut same = false;
            for s in there {
                if self.same(*x, stock, *s)? {
                    same = true;
                    break;
                }
            }
            if !same && x.name != 0 {
                out.changed.push(*x);
            } else if !same {
                out.added.push(*x);
            }
        }
        let mut added = Vec::with_capacity(out.added.len());
        for x in std::mem::take(&mut out.added) {
            if self.fits(x, stock)? {
                added.push(x);
            } else {
                out.foreign.push(x);
            }
        }
        out.added = added;
        Ok(out)
    }

    /// Whether every structure `x` reaches has a layout in `stock`.
    fn fits(&self, x: Rec, stock: &Reg<'_>) -> Result<bool, Error> {
        let mut piece = Piece::new(self);
        piece.add(x)?;
        Ok(piece.types.iter().all(|t| stock.size_of.contains_key(t)))
    }

    /// `recs` (records of `self`) and what they point to, as an `S21REG01` piece.
    ///
    /// # Errors
    /// A record does not read.
    pub fn piece(&self, recs: &[Rec]) -> Result<Vec<u8>, Error> {
        let mut piece = Piece::new(self);
        for x in recs {
            piece.add(*x)?;
        }
        Ok(piece.bytes())
    }
}

/// Records of a register copied out as an `S21REG01` piece.
struct Piece<'a> {
    r: &'a Reg<'a>,
    types: Vec<u32>,
    data: Vec<Vec<u8>>,
    recs: Vec<(usize, usize)>,
    fix: Vec<(usize, usize)>,
    done: BTreeMap<String, (usize, usize)>,
}

impl<'a> Piece<'a> {
    fn new(r: &'a Reg<'a>) -> Self {
        Self {
            r,
            types: Vec::new(),
            data: Vec::new(),
            recs: Vec::new(),
            fix: Vec::new(),
            done: BTreeMap::new(),
        }
    }

    fn block(&mut self, t: u32) -> usize {
        if let Some(i) = self.types.iter().position(|x| *x == t) {
            return i;
        }
        self.types.push(t);
        self.data.push(Vec::new());
        self.types.len() - 1
    }

    fn sub(&self, at: Span) -> Result<&'a [u8], Error> {
        at.of(&self.r.d).ok_or(Error::PiecePastEnd)
    }

    fn structure(&mut self, t: u32, run: Run) -> Result<(usize, usize), Error> {
        let Run { at: o, count: n } = run;
        let key = format!("{t}:{o}:{n}");
        if let Some(at) = self.done.get(&key) {
            return Ok(*at);
        }
        let b = self.block(t);
        let size = self.r.size(t)?;
        let at = (b, self.data[b].len());
        self.done.insert(key, at);
        let bytes = self.sub(Span {
            at: o,
            len: size * n,
        })?;
        self.data[b].extend_from_slice(bytes);
        for i in 0..n {
            for p in self.r.ptrs(t)? {
                let (c, tt, a) = self.r.target(o + i * size + p.at, p.k)?;
                let here = at.1 + i * size + p.at + ptr_off(p.k);
                if c == 0 {
                    put64(&mut self.data[b], here, 0);
                    continue;
                }
                let to = match p.k {
                    TEXT => self.text(tt, a)?,
                    POINTED => self.structure(tt, Run { at: a, count: 1 })?,
                    _ => self.list(tt, Run { at: a, count: c }, &p.elem, p.elem.len())?,
                };
                self.point(Link {
                    block: b,
                    at: here,
                    to,
                });
            }
        }
        Ok(at)
    }

    fn point(&mut self, link: Link) {
        let Link { block: b, at, to } = link;
        put64(
            &mut self.data[b],
            at,
            (to.0 as u64 + 1) | (to.1 as u64) << BLOCK_BITS,
        );
        self.fix.push((b, at));
    }

    fn text(&mut self, t: u32, o: usize) -> Result<(usize, usize), Error> {
        let len = text_len(&self.r.d, o)?;
        self.raw(t, Span { at: o, len })
    }

    fn aligned(&mut self, t: u32) -> usize {
        let b = self.block(t);
        while !self.data[b].len().is_multiple_of(ALIGN) {
            self.data[b].push(0);
        }
        b
    }

    fn raw(&mut self, t: u32, span: Span) -> Result<(usize, usize), Error> {
        let Span { at: o, len: bytes } = span;
        let key = format!("{t}:{o}#{bytes}");
        if let Some(at) = self.done.get(&key) {
            return Ok(*at);
        }
        let b = self.aligned(t);
        let at = (b, self.data[b].len());
        self.done.insert(key, at);
        let s = self.sub(span)?;
        self.data[b].extend_from_slice(s);
        Ok(at)
    }

    fn list(
        &mut self,
        t: u32,
        run: Run,
        e: &[Field],
        level: usize,
    ) -> Result<(usize, usize), Error> {
        let Run { at: o, count: n } = run;
        let f = level
            .checked_sub(1)
            .and_then(|l| e.get(l))
            .ok_or(Error::ListElement)?
            .clone();
        match f.k() {
            INSIDE => {
                if t != f.extra {
                    return Err(Error::ListInOtherBlock);
                }
                self.structure(t, run)
            }
            LIST => {
                let key = format!("{t}:{o}@{n}");
                if let Some(at) = self.done.get(&key) {
                    return Ok(*at);
                }
                let b = self.aligned(t);
                let at = (b, self.data[b].len());
                self.done.insert(key, at);
                let s = self.sub(Span {
                    at: o,
                    len: LIST_WIDTH * n,
                })?;
                self.data[b].extend_from_slice(s);
                for i in 0..n {
                    let (c, tt, a) = self.r.target(o + LIST_WIDTH * i, LIST)?;
                    let here = at.1 + LIST_WIDTH * i + LIST_POINTER;
                    if c == 0 {
                        put64(&mut self.data[b], here, 0);
                    } else {
                        let to = self.list(tt, Run { at: a, count: c }, e, level - 1)?;
                        self.point(Link {
                            block: b,
                            at: here,
                            to,
                        });
                    }
                }
                Ok(at)
            }
            k => self.raw(
                t,
                Span {
                    at: o,
                    len: n * scalar_size(k)?,
                },
            ),
        }
    }

    fn add(&mut self, x: Rec) -> Result<(), Error> {
        let at = self.structure(x.ty, Run { at: x.at, count: 1 })?;
        self.recs.push(at);
        Ok(())
    }

    fn bytes(&self) -> Vec<u8> {
        let mut o = b"S21REG01".to_vec();
        let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        for v in [
            n(self.types.len()),
            n(self.recs.len()),
            n(self.fix.len()),
            0,
        ] {
            o.extend_from_slice(&v.to_le_bytes());
        }
        for (t, d) in self.types.iter().zip(&self.data) {
            o.extend_from_slice(&t.to_le_bytes());
            o.extend_from_slice(&n(d.len()).to_le_bytes());
            o.extend_from_slice(d);
            o.resize(o.len() + d.len().next_multiple_of(ALIGN) - d.len(), 0);
        }
        for (a, b) in self.recs.iter().chain(&self.fix) {
            o.extend_from_slice(&n(*a).to_le_bytes());
            o.extend_from_slice(&n(*b).to_le_bytes());
        }
        o
    }
}

/// Whose handling row a new car's records name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandlingRow {
    /// The donor's, as the copy found them.
    Donor,
    /// Its own: one named after the car, which the car adds.
    Own,
}

/// A car's `vehicleinfo` with a new identity, and the records only it has.
#[derive(Debug)]
pub struct Identity {
    /// The `vehicleinfo` under the new names.
    pub info: Vec<u8>,
    /// Its own records as an `S21REG01` piece.
    pub register: Vec<u8>,
    /// The new name of each of its own records, by the old 32-bit name.
    pub renamed: BTreeMap<u32, String>,
    /// Records of its own, records shared with the donor, names changed.
    pub counts: (usize, usize, usize),
}

/// The car files the car's record loads with it, by the hash of `car/file`.
const LOADED: [&str; 5] = [
    "vehicleinfo",
    "vehicleinfostr",
    "hullinfo",
    "handlinginfo",
    "lights",
];

/// A car made over a donor: the donor's short name, and the new car's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Renaming<'a> {
    pub donor: &'a str,
    pub name: &'a str,
}

impl Identity {
    /// `info` (the donor's `vehicleinfo`) under the new car's name, checked against the game's
    /// merged register `stock`.
    ///
    /// With [`HandlingRow::Own`], the car's records name its own handling row where they named
    /// the donor's.
    ///
    /// # Errors
    /// The files are not as expected, or the donor or the name can't be used.
    #[expect(
        clippy::too_many_lines,
        reason = "one pass of LCK Car Maker's, kept in its order"
    )]
    pub fn new(
        info: &[u8],
        stock: &Reg<'_>,
        car: Renaming<'_>,
        handling: HandlingRow,
    ) -> Result<Self, Error> {
        let Renaming { donor, name } = car;
        let v = Reg::new(info)?;
        let mut d = info.to_vec();
        let (dj, nj) = (h32(donor), h32(name));
        let (d64, n64) = (h64(donor), h64(name));
        let mut index = BTreeMap::new();
        let mut used = BTreeSet::new();
        for x in &stock.recs {
            index.insert((x.ty, x.name), *x);
            used.insert(x.name);
        }
        let word = |d: &[u8], o: usize, n: usize| -> Result<u64, Error> {
            if n == W32 {
                at32(d, o).map(u64::from)
            } else {
                at64(d, o)
            }
        };
        // 1. records that differ from the game's, the car itself, and all that name the car
        let mut own: BTreeSet<Rec> = BTreeSet::new();
        for x in &v.recs {
            if x.ty == CAR {
                own.insert(*x);
                continue;
            }
            match index.get(&(x.ty, x.name)) {
                Some(s) if v.same(*x, stock, *s)? => {}
                _ => {
                    own.insert(*x);
                    continue;
                }
            }
            for (o, n) in v.hashes(x.ty, x.at)? {
                let w = word(&d, o, n)?;
                if (n == W32 && w == u64::from(dj)) || (n == W64 && w == d64) {
                    own.insert(*x);
                    break;
                }
            }
        }
        if !own.iter().any(|x| x.ty == CAR) {
            return Err(Error::NoCar);
        }
        // 2. and what refers to one of those by name
        loop {
            let names: BTreeSet<u32> = own.iter().map(|x| x.name).filter(|x| *x != 0).collect();
            let mut more = false;
            for x in &v.recs {
                if own.contains(x) {
                    continue;
                }
                let name_at = v.name_at(x.ty).map(|a| x.at + a);
                let mut hit = false;
                for (o, n) in v.hashes(x.ty, x.at)? {
                    if n == W32 && Some(o) != name_at && names.contains(&at32(&d, o)?) {
                        hit = true;
                    }
                }
                if hit {
                    own.insert(*x);
                    more = true;
                }
            }
            if !more {
                break;
            }
        }
        // 3. each of them gets a name no other car has; the donor's 32-bit name stays (it points
        // at the donor's handling), unless the car has a handling row of its own
        if own.iter().any(|x| x.name == dj) {
            return Err(Error::DonorNamed);
        }
        if used.contains(&nj) {
            return Err(Error::NameUsed(name.to_owned()));
        }
        let mut to: BTreeMap<u32, u32> = BTreeMap::new();
        let mut renamed = BTreeMap::new();
        let olds: BTreeSet<u32> = own.iter().map(|x| x.name).filter(|x| *x != 0).collect();
        for h in olds {
            let mut t = format!("{name}_{h:08x}");
            let mut k = h32(&t);
            let mut i = 2;
            while used.contains(&k) || k == 0 || to.values().any(|v| *v == k) {
                t = format!("{name}_{h:08x}_{i}");
                k = h32(&t);
                i += 1;
            }
            to.insert(h, k);
            renamed.insert(h, t);
        }
        // the car's record lists the files the game loads with it: they have to be the new car's
        let loads: BTreeMap<u32, u32> = LOADED
            .iter()
            .map(|k| (h32(&format!("{donor}/{k}")), h32(&format!("{name}/{k}"))))
            .collect();
        let mut loaded = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut changed = 0;
        for x in &v.recs {
            if !own.contains(x) {
                continue;
            }
            for (o, n) in v.hashes(x.ty, x.at)? {
                if !seen.insert((true, o)) {
                    continue;
                }
                if n == W32 {
                    let was = at32(&d, o)?;
                    if let Some(k) = to.get(&was) {
                        put32(&mut d, o, *k);
                        changed += 1;
                    } else if let (true, Some(k)) = (x.ty == CAR, loads.get(&was)) {
                        put32(&mut d, o, *k);
                        loaded.insert(was);
                        changed += 1;
                    } else if handling == HandlingRow::Own && was == dj {
                        put32(&mut d, o, nj);
                        changed += 1;
                    }
                } else if at64(&d, o)? == d64 {
                    put64(&mut d, o, n64);
                    changed += 1;
                }
            }
            if x.ty == CAR {
                for p in v.ptrs(x.ty)? {
                    if p.k != TEXT {
                        continue;
                    }
                    let (c, _, at) = v.target(x.at + p.at, p.k)?;
                    if c == 0 || !seen.insert((false, at)) {
                        continue;
                    }
                    let len = text_len(&d, at)? - 1;
                    if !d[at..at + len].eq_ignore_ascii_case(donor.as_bytes()) {
                        continue;
                    }
                    if name.len() > len {
                        return Err(Error::NameTooLong);
                    }
                    d[at..at + len].fill(0);
                    d[at..at + name.len()].copy_from_slice(name.as_bytes());
                    changed += 1;
                }
            }
        }
        for k in ["vehicleinfostr", "hullinfo", "handlinginfo"] {
            if !loaded.contains(&h32(&format!("{donor}/{k}"))) {
                return Err(Error::NotLoaded(k));
            }
        }
        // 4. nothing of ours has a name the game has; the rest is still the game's own
        let after = Reg::new(d.as_slice())?;
        let mut piece = Piece::new(&after);
        let (mut mine, mut shared) = (0, 0);
        for (was, x) in v.recs.iter().zip(&after.recs) {
            let there = index.get(&(x.ty, x.name));
            if own.contains(was) {
                if there.is_some() && x.ty != CAR {
                    return Err(Error::GameName);
                }
                piece.add(*x)?;
                mine += 1;
            } else {
                match there {
                    Some(s) if after.same(*x, stock, *s)? => shared += 1,
                    _ => {
                        return Err(Error::SharedChanged);
                    }
                }
            }
        }
        Ok(Self {
            register: piece.bytes(),
            info: d,
            renamed,
            counts: (mine, shared, changed),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::s21build::register::{merge, tests as made_up};

    #[test]
    fn a_pack_s_own_records_out_as_the_piece_s21carloader_merges() {
        let stock = made_up::synthetic();
        let piece = made_up::fragment(0x33);
        let pack = merge(&stock, std::slice::from_ref(&piece)).unwrap();
        let (stock, pack) = (Reg::new(stock).unwrap(), Reg::new(pack).unwrap());
        let own = pack.own(&stock).unwrap();
        assert_eq!(
            (own.added.len(), own.changed.len(), own.foreign.len()),
            (1, 0, 0)
        );
        assert_eq!(pack.piece(&own.added).unwrap(), piece);
        assert_eq!(stock.own(&stock).unwrap(), Own::default());
    }
}
