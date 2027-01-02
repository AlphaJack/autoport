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

use autoport_ir::hash::name_hash as h64;
use autoport_ir::ir::Renaming;
use autoport_ir::ir::s21::{Block as FragmentBlock, Fragment, Place};
use autoport_ir::le::{self, put32, put64, u16_at, u32_at, u64_at};
use autoport_ir::span::Span;
use vicerpf_core::hash::joaat as h32;

/// Why a register does not read, or a car can't be made from the donor's.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// A game file ends before the bytes read.
    #[error("a game file is cut short")]
    CutShort,
    /// A list of a kind of value not known (its kind).
    #[error("a register list of an unknown kind ({0:x})")]
    ListKind(u32),
    #[error("a register's text has no end")]
    TextEnd,
    #[error("a register is too short")]
    TooShort,
    #[error("a register has no root")]
    NoRoot,
    /// A pointer that is not into the register's blocks.
    #[error("a register is not laid out as expected")]
    Unlaid,
    #[error("a register points outside itself")]
    Outside,
    /// No structure of this name hash.
    #[error("a register has no structure {0:08x}")]
    NoStructure(u32),
    #[error("a register structure runs past its end")]
    StructurePastEnd,
    #[error("a register list without its element's kind")]
    ListElement,
    #[error("a register list runs past its end")]
    ListPastEnd,
    #[error("a register piece runs past the register")]
    PiecePastEnd,
    #[error("a register list in a block of another kind")]
    ListInOtherBlock,
    /// The donor's vehicleinfo has no car record.
    #[error("the donor's vehicleinfo has no car in it")]
    NoCar,
    /// A record of the donor is named as the donor.
    #[error("a record of the donor has the donor's own name: pick another donor")]
    DonorNamed,
    /// The new car's name is a record name of the game already.
    #[error("the name {0} is already used in the game: pick another")]
    NameUsed(String),
    #[error("the new name is longer than the donor's")]
    NameTooLong,
    /// The donor's car record does not load this file of its own.
    #[error("the donor's record does not load its own {0}: pick another donor")]
    NotLoaded(&'static str),
    #[error("a record of the new car still has the game's name")]
    GameName,
    #[error("a record the new car shares with the donor was changed")]
    SharedChanged,
}

impl From<le::Short> for Error {
    fn from(_: le::Short) -> Self {
        Self::CutShort
    }
}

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
        let blocks = u64_at(&r.d, BLOCK_TABLE)?;
        let t = r.off(blocks)?;
        for k in 0..usize::from(u16_at(&r.d, BLOCK_COUNT)?) {
            let b = t + BLOCK_ROW * k;
            let at = u64_at(&r.d, b + BLOCK_AT)?;
            let block = Block {
                ty: u32_at(&r.d, b)?,
                size: u32_at(&r.d, b + BLOCK_SIZE)? as usize,
                at: r.off(at)?,
            };
            r.blocks.push(block);
        }
        let structs = u64_at(&r.d, STRUCT_TABLE)?;
        let t = r.off(structs)?;
        for k in 0..usize::from(u16_at(&r.d, STRUCT_COUNT)?) {
            let a = t + STRUCT_ROW * k;
            let h = u32_at(&r.d, a)?;
            let fields = u64_at(&r.d, a + STRUCT_FIELDS)?;
            let p = r.off(fields)?;
            let n = (u32_at(&r.d, a + STRUCT_COUNTS)? >> HIGH_HALF) as usize;
            r.size_of.insert(h, u32_at(&r.d, a + STRUCT_SIZE)? as usize);
            let mut l = Vec::with_capacity(n);
            for i in 0..n {
                let f = p + FIELD_ROW * i;
                l.push(Field {
                    hash: u32_at(&r.d, f)?,
                    at: u32_at(&r.d, f + FIELD_AT)? as usize,
                    kind: u32_at(&r.d, f + FIELD_KIND)?,
                    extra: u32_at(&r.d, f + FIELD_EXTRA)?,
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
        let count = u32_at(&r.d, root + ROOT_COUNT)? as usize;
        let first = u64_at(&r.d, root + ROOT_LIST)?;
        let (_, list) = r.loc(first)?;
        for i in 0..count {
            let rec = u64_at(&r.d, list + W64 * i)?;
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
        self.name_at(t)
            .map_or(Ok(0), |a| Ok(u32_at(&self.d, o + a)?))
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
        let v = u64_at(&self.d, o + ptr_off(k))?;
        let n = match k {
            LIST => u32_at(&self.d, o)? as usize,
            k if SHORT_LISTS.contains(&k) => usize::from(u16_at(&self.d, o + SHORT_COUNT)?),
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
    pub fn piece(&self, recs: &[Rec]) -> Result<Fragment, Error> {
        let mut piece = Piece::new(self);
        for x in recs {
            piece.add(*x)?;
        }
        Ok(piece.fragment())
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
    const fn new(r: &'a Reg<'a>) -> Self {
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
                    put64(&mut self.data[b], here, 0)?;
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
                })?;
            }
        }
        Ok(at)
    }

    fn point(&mut self, link: Link) -> Result<(), Error> {
        let Link { block: b, at, to } = link;
        put64(
            &mut self.data[b],
            at,
            (to.0 as u64 + 1) | (to.1 as u64) << BLOCK_BITS,
        )?;
        self.fix.push((b, at));
        Ok(())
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
                        put64(&mut self.data[b], here, 0)?;
                    } else {
                        let to = self.list(tt, Run { at: a, count: c }, e, level - 1)?;
                        self.point(Link {
                            block: b,
                            at: here,
                            to,
                        })?;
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

    fn fragment(self) -> Fragment {
        let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        let place = |&(block, at): &(usize, usize)| Place {
            block: n(block),
            at: n(at),
        };
        Fragment {
            records: self.recs.iter().map(place).collect(),
            fixes: self.fix.iter().map(place).collect(),
            blocks: (self.types.into_iter().zip(self.data))
                .map(|(kind, bytes)| FragmentBlock { kind, bytes })
                .collect(),
        }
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
    pub register: Fragment,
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

/// The donor's names and the car's, 32-bit and 64-bit.
#[derive(Clone, Copy)]
struct Names {
    donor32: u32,
    name32: u32,
    donor64: u64,
    name64: u64,
}

/// The game's merged register: its records by type and name, and every name it uses.
struct Known<'a, 's> {
    stock: &'a Reg<'s>,
    index: BTreeMap<(u32, u32), Rec>,
    used: BTreeSet<u32>,
}

impl<'a, 's> Known<'a, 's> {
    fn new(stock: &'a Reg<'s>) -> Self {
        let mut index = BTreeMap::new();
        let mut used = BTreeSet::new();
        for x in &stock.recs {
            index.insert((x.ty, x.name), *x);
            used.insert(x.name);
        }
        Self { stock, index, used }
    }
}

/// The hash of `width` bytes at `at` in `d`, as 64 bits.
fn word(d: &[u8], hash: (usize, usize)) -> Result<u64, Error> {
    let (at, width) = hash;
    if width == W32 {
        Ok(u64::from(u32_at(d, at)?))
    } else {
        Ok(u64_at(d, at)?)
    }
}

/// Step 1: the records of `v` (over `d`) that differ from the game's, the car itself, and all that
/// name the car.
fn differing(
    v: &Reg<'_>,
    d: &[u8],
    known: &Known<'_, '_>,
    names: Names,
) -> Result<BTreeSet<Rec>, Error> {
    let mut own: BTreeSet<Rec> = BTreeSet::new();
    for x in &v.recs {
        if x.ty == CAR {
            own.insert(*x);
            continue;
        }
        match known.index.get(&(x.ty, x.name)) {
            Some(s) if v.same(*x, known.stock, *s)? => {}
            _ => {
                own.insert(*x);
                continue;
            }
        }
        for (o, n) in v.hashes(x.ty, x.at)? {
            let w = word(d, (o, n))?;
            if (n == W32 && w == u64::from(names.donor32)) || (n == W64 && w == names.donor64) {
                own.insert(*x);
                break;
            }
        }
    }
    Ok(own)
}

/// Step 2: `own`, and what refers to one of those by name, until nothing more does.
fn referrers(v: &Reg<'_>, d: &[u8], own: &mut BTreeSet<Rec>) -> Result<(), Error> {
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
                if n == W32 && Some(o) != name_at && names.contains(&u32_at(d, o)?) {
                    hit = true;
                }
            }
            if hit {
                own.insert(*x);
                more = true;
            }
        }
        if !more {
            return Ok(());
        }
    }
}

/// Step 3: a name no other car has, after `name`, for each of `own`'s: the new 32-bit name by the
/// old, and its text.
fn new_names(
    own: &BTreeSet<Rec>,
    name: &str,
    used: &BTreeSet<u32>,
) -> (BTreeMap<u32, u32>, BTreeMap<u32, String>) {
    let mut to: BTreeMap<u32, u32> = BTreeMap::new();
    let mut renamed = BTreeMap::new();
    let olds: BTreeSet<u32> = own.iter().map(|x| x.name).filter(|x| *x != 0).collect();
    for h in olds {
        let mut text = format!("{name}_{h:08x}");
        let mut key = h32(&text);
        let mut i = 2;
        while used.contains(&key) || key == 0 || to.values().any(|v| *v == key) {
            text = format!("{name}_{h:08x}_{i}");
            key = h32(&text);
            i += 1;
        }
        to.insert(h, key);
        renamed.insert(h, text);
    }
    (to, renamed)
}

/// What the records' names become: the new names by the old, the car files the car's record
/// loads (the donor's by the car's), whose handling row they name, and the names.
struct Renames {
    to: BTreeMap<u32, u32>,
    loads: BTreeMap<u32, u32>,
    handling: HandlingRow,
    names: Names,
}

/// The car's record lists the files the game loads with it: they have to be the new car's.
fn loads(car: Renaming<'_>) -> BTreeMap<u32, u32> {
    let Renaming { donor, name } = car;
    LOADED
        .iter()
        .map(|k| (h32(&format!("{donor}/{k}")), h32(&format!("{name}/{k}"))))
        .collect()
}

/// How far the renaming has gone: the places seen (a hash's, or not, a text's), the car files
/// found loaded, how many names changed.
#[derive(Default)]
struct Rewrite {
    seen: BTreeSet<(bool, usize)>,
    loaded: BTreeSet<u32>,
    changed: usize,
}

/// The names of record `x` of `v` renamed in `d`: its own, the files the car loads, the donor's
/// handling with [`HandlingRow::Own`], and the donor's 64-bit name.
fn rename_hashes(
    v: &Reg<'_>,
    data: &mut [u8],
    x: Rec,
    renames: &Renames,
    rewrite: &mut Rewrite,
) -> Result<(), Error> {
    let names = renames.names;
    for (o, n) in v.hashes(x.ty, x.at)? {
        if !rewrite.seen.insert((true, o)) {
            continue;
        }
        if n == W32 {
            let was = u32_at(data, o)?;
            if let Some(k) = renames.to.get(&was) {
                put32(data, o, *k)?;
                rewrite.changed += 1;
            } else if let (true, Some(k)) = (x.ty == CAR, renames.loads.get(&was)) {
                put32(data, o, *k)?;
                rewrite.loaded.insert(was);
                rewrite.changed += 1;
            } else if renames.handling == HandlingRow::Own && was == names.donor32 {
                put32(data, o, names.name32)?;
                rewrite.changed += 1;
            }
        } else if u64_at(data, o)? == names.donor64 {
            put64(data, o, names.name64)?;
            rewrite.changed += 1;
        }
    }
    Ok(())
}

/// The texts of the car's record `x` of `v` that are the donor's name, the car's name in `d`.
fn rename_texts(
    v: &Reg<'_>,
    data: &mut [u8],
    x: Rec,
    car: Renaming<'_>,
    rewrite: &mut Rewrite,
) -> Result<(), Error> {
    let Renaming { donor, name } = car;
    for p in v.ptrs(x.ty)? {
        if p.k != TEXT {
            continue;
        }
        let (c, _, at) = v.target(x.at + p.at, p.k)?;
        if c == 0 || !rewrite.seen.insert((false, at)) {
            continue;
        }
        let len = text_len(data, at)? - 1;
        if !data[at..at + len].eq_ignore_ascii_case(donor.as_bytes()) {
            continue;
        }
        if name.len() > len {
            return Err(Error::NameTooLong);
        }
        data[at..at + len].fill(0);
        data[at..at + name.len()].copy_from_slice(name.as_bytes());
        rewrite.changed += 1;
    }
    Ok(())
}

/// Step 4: nothing of ours has a name the game has; the rest is still the game's own. The register
/// piece of `own` (records of `v`, renamed in `d`), how many records are ours and shared.
fn own_piece(
    v: &Reg<'_>,
    own: &BTreeSet<Rec>,
    d: &[u8],
    known: &Known<'_, '_>,
) -> Result<(Fragment, usize, usize), Error> {
    let after = Reg::new(d)?;
    let mut piece = Piece::new(&after);
    let (mut mine, mut shared) = (0, 0);
    for (was, x) in v.recs.iter().zip(&after.recs) {
        let there = known.index.get(&(x.ty, x.name));
        if own.contains(was) {
            if there.is_some() && x.ty != CAR {
                return Err(Error::GameName);
            }
            piece.add(*x)?;
            mine += 1;
        } else {
            match there {
                Some(s) if after.same(*x, known.stock, *s)? => shared += 1,
                _ => {
                    return Err(Error::SharedChanged);
                }
            }
        }
    }
    Ok((piece.fragment(), mine, shared))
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
    pub fn new(
        info: &[u8],
        stock: &Reg<'_>,
        car: Renaming<'_>,
        handling: HandlingRow,
    ) -> Result<Self, Error> {
        let Renaming { donor, name } = car;
        let v = Reg::new(info)?;
        let names = Names {
            donor32: h32(donor),
            name32: h32(name),
            donor64: h64(donor),
            name64: h64(name),
        };
        let known = Known::new(stock);
        let mut own = differing(&v, info, &known, names)?;
        if !own.iter().any(|x| x.ty == CAR) {
            return Err(Error::NoCar);
        }
        referrers(&v, info, &mut own)?;
        // the donor's 32-bit name stays (it points at the donor's handling), unless the car has
        // a handling row of its own
        if own.iter().any(|x| x.name == names.donor32) {
            return Err(Error::DonorNamed);
        }
        if known.used.contains(&names.name32) {
            return Err(Error::NameUsed(name.to_owned()));
        }
        let (to, renamed) = new_names(&own, name, &known.used);
        let renaming = Renames {
            to,
            loads: loads(car),
            handling,
            names,
        };
        let mut d = info.to_vec();
        let mut rewrite = Rewrite::default();
        for x in &v.recs {
            if !own.contains(x) {
                continue;
            }
            rename_hashes(&v, &mut d, *x, &renaming, &mut rewrite)?;
            if x.ty == CAR {
                rename_texts(&v, &mut d, *x, car, &mut rewrite)?;
            }
        }
        for k in ["vehicleinfostr", "hullinfo", "handlinginfo"] {
            if !rewrite.loaded.contains(&h32(&format!("{donor}/{k}"))) {
                return Err(Error::NotLoaded(k));
            }
        }
        let (register, mine, shared) = own_piece(&v, &own, &d, &known)?;
        Ok(Self {
            register,
            info: d,
            renamed,
            counts: (mine, shared, rewrite.changed),
        })
    }
}

#[cfg(test)]
mod tests;
