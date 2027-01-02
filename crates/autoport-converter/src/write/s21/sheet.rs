//! A vehicle class's sheet (`PSIN`) and the donor's rows in it under a new name, as the
//! `S21PSIN1` piece s21build adds to the compact class's sheet. Ported from LCK Car Maker
//! (`Sheet` in `CarCore.cs`, GPL-3.0).

use std::collections::BTreeMap;

use super::words::h64;
use autoport_ir::span::Span;

use super::{Refused, SUFFIXES};
use autoport_ir::ir::Renaming;
use autoport_ir::le::{le32, put32, put64, u32_at, u64_at};
use autoport_write::write::register::cut;

const MAGIC: &[u8] = b"PSIN";
const PIECE_MAGIC: &[u8] = b"S21PSIN1";
/// The smallest sheet: magic, then one 16-byte type row.
const SMALLEST: usize = 32;
/// The type rows start here: type, block size at +4, filler at +8; 16 bytes.
const ROWS: usize = 8;
const ROW: usize = 16;
const ROW_SIZE: usize = 4;
const ROW_FILL: usize = 8;
/// Filler of a type row that more rows follow, and the start of the blocks after the last.
const FILL: u64 = 0xAAAA_AAAA_AAAA_AAAA;
const END: u64 = 0x7070_7070_7070_7070;
const ALIGN: usize = 16;

/// The car part, its row (0x38 bytes) and the list number in it; the model part and its row.
const CAR: u32 = 0x06b5_10a2;
const CAR_ROW: usize = 0x38;
const LIST_ID: usize = 0x34;
const LIST_ON: usize = 0x30;
const MODEL: u32 = 0x3511_3883;
const MODEL_ROW: usize = 0xb0;
/// The name in a row.
const NAME: usize = 8;
/// The record list of the sheet and its row.
const RECORDS: u32 = 0x70a0_6c31;
const RECORD_SIZE: u32 = 0x28;
const RECORD_WORD: u32 = 8;
/// A block pointer: block number + 1 in the low 20 bits, offset above.
const BLOCK_BITS: u32 = 20;
const BLOCK_MASK: u64 = (1 << BLOCK_BITS) - 1;
/// The car row's two lists: count, pointer, part, bytes each.
const CAR_LISTS: [(usize, usize, u32, usize); 2] =
    [(0x10, 0x18, 0xfa7c_f588, 0x1c), (0x20, 0x28, 0x13, 2)];
/// Model-row parts this port does not know (their pointers must be empty).
const UNKNOWN: [usize; 3] = [0x48, 0x88, 0x98];
/// The model row's detail levels: count, pointer, part, row; each lists its model names (count
/// at +8, pointer at +0x10).
const LODS: (usize, usize, u32, usize) = (0x10, 0x18, 0xa735_68b2, 0x18);
const LOD_COUNT: usize = 8;
const LOD_KEYS: usize = 0x10;
const KEYS: u32 = 0x4f;
const KEY: usize = 8;
/// The model row's bytes list, its sub-lists (count, then pointer at +8; 16 bytes; each of part
/// 1), its 0x110-byte rows and its light points (16 bytes each).
const BYTES: (usize, usize, u32) = (0x20, 0x28, 0x11);
const SUBS: (usize, usize, u32, usize) = (0x30, 0x38, 0x5c, 16);
const SUB_AT: usize = 8;
const SUB_PART: u32 = 1;
const WIDE: (usize, usize, u32, usize) = (0xa0, 0xa8, 0x101, 0x110);
const LIGHTS: (usize, usize, u32, usize) = (0x70, 0x78, 0x34, 16);
/// The car whose list number a car takes when the compact sheet lists none of its own.
const FALLBACK: &str = "blista2";

/// A class sheet: its part types and their blocks.
#[derive(Debug)]
pub struct Sheet {
    types: Vec<u32>,
    blocks: Vec<Vec<u8>>,
}

/// A row's place in the piece: (block number in the target sheet, offset in that block's part).
type At = (usize, usize);

/// A part a row points to: the pointer at `ptr` of the row, to `bytes` bytes of part `ty`.
#[derive(Clone, Copy)]
struct Pointee {
    ptr: usize,
    ty: u32,
    bytes: usize,
}

impl Sheet {
    /// Reads a sheet.
    ///
    /// # Errors
    /// It is not a `PSIN` file or is cut short.
    pub fn new(d: &[u8]) -> Result<Self, Refused> {
        if d.len() < SMALLEST || !d.starts_with(MAGIC) {
            return Err(Refused::NotSheet);
        }
        let (mut types, mut sizes) = (Vec::new(), Vec::new());
        let mut at = ROWS;
        loop {
            types.push(u32_at(d, at)?);
            sizes.push(u32_at(d, at + ROW_SIZE)? as usize);
            let fill = u64_at(d, at + ROW_FILL)?;
            at += ROW;
            if u64_at(d, at)? == END || fill != FILL {
                break;
            }
        }
        let mut blocks = Vec::with_capacity(sizes.len());
        for s in sizes {
            let o = at.next_multiple_of(ALIGN);
            blocks.push(cut(d, Span { at: o, len: s })?.to_vec());
            at = o + s;
        }
        Ok(Self { types, blocks })
    }

    /// The block of the one part of `ty`.
    fn of(&self, ty: u32) -> Result<usize, Refused> {
        let mut hits = self.types.iter().enumerate().filter(|(_, t)| **t == ty);
        match (hits.next(), hits.next()) {
            (Some((i, _)), None) => Ok(i),
            _ => Err(Refused::NoPart(ty)),
        }
    }

    fn block(&self, ty: u32) -> Result<&[u8], Refused> {
        self.of(ty).map(|i| self.blocks[i].as_slice())
    }

    /// Where the row named `name` starts in `b` (rows of `size`).
    fn row(b: &[u8], size: usize, name: u64) -> Option<usize> {
        (0..b.len() / size)
            .map(|i| i * size)
            .find(|o| u64_at(b, o + NAME).is_ok_and(|n| n == name))
    }

    /// Whether one of the sheet's cars has the list number `id`.
    fn lists(&self, id: u32) -> Result<bool, Refused> {
        let b = self.block(CAR)?;
        Ok((0..b.len() / CAR_ROW).any(|i| u32_at(b, i * CAR_ROW + LIST_ID).is_ok_and(|v| v == id)))
    }

    fn list_id(&self, car: &str) -> Result<u32, Refused> {
        let b = self.block(CAR)?;
        let o =
            Self::row(b, CAR_ROW, h64(car)).ok_or_else(|| Refused::NotCompact(car.to_owned()))?;
        Ok(u32_at(b, o + LIST_ID)?)
    }

    /// Whether the sheet has a model row for `car`.
    ///
    /// # Errors
    /// The sheet has no single model part.
    pub fn has(&self, car: &str) -> Result<bool, Refused> {
        let b = self.block(MODEL)?;
        Ok(Self::row(b, MODEL_ROW, h64(car)).is_some())
    }

    /// The bytes of `row` that `of` says.
    fn take(&self, row: &[u8], of: Pointee) -> Result<Vec<u8>, Refused> {
        let Pointee { ptr, ty, bytes } = of;
        let q = u64_at(row, ptr)?;
        let b = usize::try_from(q & BLOCK_MASK)
            .ok()
            .and_then(|b| b.checked_sub(1))
            .filter(|b| self.types.get(*b) == Some(&ty))
            .ok_or_else(|| Refused::DonorRow)?;
        let o = usize::try_from(q >> BLOCK_BITS).unwrap_or(usize::MAX);
        Ok(cut(&self.blocks[b], Span { at: o, len: bytes })?.to_vec())
    }

    /// The donor's rows under the new car's name, as an `S21PSIN1` piece for `into` (the compact class's
    /// sheet). The light points are rounded to 1/`grain`.
    ///
    /// # Errors
    /// The donor is not in this sheet, or its rows are not as expected.
    pub fn piece(&self, into: &Self, car: Renaming<'_>, grain: u32) -> Result<Vec<u8>, Refused> {
        let Renaming { donor, name } = car;
        let names: BTreeMap<u64, u64> = SUFFIXES
            .iter()
            .map(|s| (h64(&format!("{donor}{s}")), h64(&format!("{name}{s}"))))
            .collect();
        let mut piece = Piece::new(into);
        let cars = self.block(CAR)?;
        let models = self.block(MODEL)?;
        let m = Self::row(models, MODEL_ROW, h64(donor))
            .ok_or_else(|| Refused::NotInSheet(donor.to_owned()))?;
        if let Some(c) = Self::row(cars, CAR_ROW, h64(donor)) {
            let row = cut(
                cars,
                Span {
                    at: c,
                    len: CAR_ROW,
                },
            )?;
            self.car_row(&mut piece, row, name)?;
        }
        let row = cut(
            models,
            Span {
                at: m,
                len: MODEL_ROW,
            },
        )?
        .to_vec();
        self.model_row(&mut piece, row, &Naming { name, names, grain })?;
        piece.bytes()
    }

    /// The bytes of `row` that `of` says, when it says any.
    fn take_any(&self, row: &[u8], of: Pointee) -> Result<Option<Vec<u8>>, Refused> {
        if of.bytes == 0 {
            return Ok(None);
        }
        self.take(row, of).map(Some)
    }

    /// The donor's car row `row` under `name` into `piece`, with its lists; its list number one
    /// the compact class's folder lists.
    fn car_row(&self, piece: &mut Piece<'_>, row: &[u8], name: &str) -> Result<(), Refused> {
        let mut r = row.to_vec();
        let mut lists = Vec::new();
        for (count, ptr, ty, size) in CAR_LISTS {
            let n = count_at(&r, count)?;
            lists.push(self.take_any(
                &r,
                Pointee {
                    ptr,
                    ty,
                    bytes: n * size,
                },
            )?);
        }
        put64(&mut r, NAME, h64(name))?;
        for (_, ptr, _, _) in CAR_LISTS {
            put64(&mut r, ptr, 0)?;
        }
        // The list number names an entry of the class folder the sheet lies in; a car with
        // the switch on and a number that folder does not list shows its coarsest shell only.
        if u32_at(&r, LIST_ON)? != 0 {
            let id = u32_at(&r, LIST_ID)?;
            if !piece.into.lists(id)? {
                let fallback = piece.into.list_id(FALLBACK)?;
                put32(&mut r, LIST_ID, fallback)?;
            }
        }
        let me = piece.put(CAR, &r)?;
        piece.items.push(me);
        for ((_, ptr, ty, _), list) in CAR_LISTS.iter().zip(lists) {
            if let Some(l) = list {
                let to = piece.put(*ty, &l)?;
                piece.point(me, *ptr, to);
            }
        }
        Ok(())
    }

    /// The lists of the donor's model row `r`.
    fn model_lists(&self, r: &[u8]) -> Result<ModelLists, Refused> {
        let lods = count_at(r, LODS.0)?;
        let bytes = count_at(r, BYTES.0)?;
        let subs = count_at(r, SUBS.0)?;
        let wide = count_at(r, WIDE.0)?;
        let lights = count_at(r, LIGHTS.0)?;
        let lod = self.take(
            r,
            Pointee {
                ptr: LODS.1,
                ty: LODS.2,
                bytes: lods * LODS.3,
            },
        )?;
        let a1 = self.take(
            r,
            Pointee {
                ptr: BYTES.1,
                ty: BYTES.2,
                bytes,
            },
        )?;
        let a2 = self.take(
            r,
            Pointee {
                ptr: SUBS.1,
                ty: SUBS.2,
                bytes: subs * SUBS.3,
            },
        )?;
        let a3 = self.take_any(
            r,
            Pointee {
                ptr: WIDE.1,
                ty: WIDE.2,
                bytes: wide * WIDE.3,
            },
        )?;
        let a4 = self.take_any(
            r,
            Pointee {
                ptr: LIGHTS.1,
                ty: LIGHTS.2,
                bytes: lights * LIGHTS.3,
            },
        )?;
        Ok(ModelLists {
            lods: (lod, lods),
            bytes: a1,
            subs: (a2, subs),
            wide: a3,
            lights: a4,
        })
    }

    /// The donor's model row `r` under the new name into `piece`, with its lists.
    fn model_row(
        &self,
        piece: &mut Piece<'_>,
        mut r: Vec<u8>,
        naming: &Naming<'_>,
    ) -> Result<(), Refused> {
        for z in UNKNOWN {
            if u64_at(&r, z)? != 0 {
                return Err(Refused::UnknownPart);
            }
        }
        let lists = self.model_lists(&r)?;
        put64(&mut r, NAME, h64(naming.name))?;
        // The light count stays: the game crashes when a car comes without that list.
        for z in [LODS.1, BYTES.1, SUBS.1, LIGHTS.1, WIDE.1] {
            put64(&mut r, z, 0)?;
        }
        let me = piece.put(MODEL, &r)?;
        piece.items.push(me);
        self.put_lods(piece, me, lists.lods, &naming.names)?;
        let to = piece.put(BYTES.2, &lists.bytes)?;
        piece.point(me, BYTES.1, to);
        self.put_subs(piece, me, lists.subs)?;
        if let Some(a) = lists.wide {
            let to = piece.put(WIDE.2, &a)?;
            piece.point(me, WIDE.1, to);
        }
        if let Some(a) = lists.lights {
            let to = piece.put(LIGHTS.2, &rounded(a, naming.grain))?;
            piece.point(me, LIGHTS.1, to);
        }
        Ok(())
    }

    /// The detail levels `lods` (their rows and count) of the model row `me` into `piece`, their
    /// model names renamed by `names`.
    fn put_lods(
        &self,
        piece: &mut Piece<'_>,
        me: At,
        lods: (Vec<u8>, usize),
        names: &BTreeMap<u64, u64>,
    ) -> Result<(), Refused> {
        let (mut lod, count_lods) = lods;
        let mut keys = Vec::with_capacity(count_lods);
        for i in 0..count_lods {
            let row = i * LODS.3;
            let count = count_at(&lod, row + LOD_COUNT)?;
            let mut k = self.take(
                &lod,
                Pointee {
                    ptr: row + LOD_KEYS,
                    ty: KEYS,
                    bytes: count * KEY,
                },
            )?;
            for j in 0..count {
                let was = u64_at(&k, j * KEY)?;
                let now = names.get(&was).ok_or_else(|| Refused::ManyModels)?;
                put64(&mut k, j * KEY, *now)?;
            }
            put64(&mut lod, row + LOD_KEYS, 0)?;
            keys.push(k);
        }
        let l = piece.put(LODS.2, &lod)?;
        piece.point(me, LODS.1, l);
        for (i, k) in keys.iter().enumerate() {
            let to = piece.put(KEYS, k)?;
            piece.point(l, i * LODS.3 + LOD_KEYS, to);
        }
        Ok(())
    }

    /// The sub-parts `subs` (their rows and count) of the model row `me` into `piece`.
    fn put_subs(
        &self,
        piece: &mut Piece<'_>,
        me: At,
        subs: (Vec<u8>, usize),
    ) -> Result<(), Refused> {
        let (mut a2, n2) = subs;
        let mut parts = Vec::with_capacity(n2);
        for i in 0..n2 {
            let row = i * SUBS.3;
            let count = count_at(&a2, row)?;
            parts.push(self.take(
                &a2,
                Pointee {
                    ptr: row + SUB_AT,
                    ty: SUB_PART,
                    bytes: count,
                },
            )?);
            put64(&mut a2, row + SUB_AT, 0)?;
        }
        let s = piece.put(SUBS.2, &a2)?;
        piece.point(me, SUBS.1, s);
        for (i, sub) in parts.iter().enumerate() {
            let to = piece.put(SUB_PART, sub)?;
            piece.point(s, i * SUBS.3 + SUB_AT, to);
        }
        Ok(())
    }
}

/// The word at `at` of `r` as a count.
fn count_at(r: &[u8], at: usize) -> Result<usize, Refused> {
    Ok(u32_at(r, at)? as usize)
}

/// What the donor's rows are named after: the new car's name, its models' names by the donor's,
/// and the grain its light points are rounded to.
struct Naming<'a> {
    name: &'a str,
    names: BTreeMap<u64, u64>,
    grain: u32,
}

/// The lists of a model row: the detail levels and the sub-parts with their counts, the bytes,
/// and the wide and light lists when it has them.
struct ModelLists {
    lods: (Vec<u8>, usize),
    bytes: Vec<u8>,
    subs: (Vec<u8>, usize),
    wide: Option<Vec<u8>>,
    lights: Option<Vec<u8>>,
}

/// An `S21PSIN1` piece being built for the sheet `into`: its bytes by block, its fix-ups and its
/// records.
struct Piece<'a> {
    into: &'a Sheet,
    part: BTreeMap<usize, Vec<u8>>,
    fix: Vec<[usize; 4]>,
    items: Vec<At>,
}

impl<'a> Piece<'a> {
    const fn new(into: &'a Sheet) -> Self {
        Self {
            into,
            part: BTreeMap::new(),
            fix: Vec::new(),
            items: Vec::new(),
        }
    }

    /// `bytes` appended to the block of type `ty`: where they start.
    fn put(&mut self, ty: u32, bytes: &[u8]) -> Result<At, Refused> {
        let b = self.into.of(ty)?;
        let p = self.part.entry(b).or_default();
        let at = p.len();
        p.extend_from_slice(bytes);
        Ok((b, at))
    }

    /// The pointer at `off` of `row` pointed at `to`.
    fn point(&mut self, row: At, off: usize, to: At) {
        self.fix.push([row.0, row.1 + off, to.0, to.1]);
    }

    /// The piece's bytes.
    fn bytes(self) -> Result<Vec<u8>, Refused> {
        let Self {
            into,
            part,
            fix,
            items,
        } = self;
        let mut o = PIECE_MAGIC.to_vec();
        for v in [part.len(), fix.len(), 1, 0] {
            o.extend_from_slice(&le32(v));
        }
        for (b, p) in &part {
            o.extend_from_slice(&le32(*b));
            o.extend_from_slice(&le32(p.len()));
            o.extend_from_slice(p);
        }
        for f in &fix {
            for v in f {
                o.extend_from_slice(&le32(*v));
            }
        }
        o.extend_from_slice(&le32(into.of(RECORDS)?));
        for v in [RECORD_SIZE, RECORD_WORD] {
            o.extend_from_slice(&v.to_le_bytes());
        }
        o.extend_from_slice(&le32(items.len()));
        o.resize(o.len() + KEY * items.len(), 0);
        for (b, at) in items {
            for v in [1, 0, b, at] {
                o.extend_from_slice(&le32(v));
            }
        }
        Ok(o)
    }
}

/// The light points (x, y, z, place on the strip) to 1/`grain`: all add-on cars share the
/// little room s21build has there.
fn rounded(mut b: Vec<u8>, grain: u32) -> Vec<u8> {
    let g = f64::from(grain);
    #[expect(
        clippy::cast_precision_loss,
        reason = "the grains are small powers of two"
    )]
    let gf = grain as f32;
    for c in b.as_chunks_mut::<{ size_of::<f32>() }>().0 {
        // As LCK Car Maker: the product in f32, rounded half to even in f64.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "back to the f32 it came from"
        )]
        let v = (f64::from(f32::from_le_bytes(*c) * gf).round_ties_even() / g) as f32;
        *c = v.to_le_bytes();
    }
    b
}

#[cfg(test)]
mod tests;
