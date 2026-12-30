//! The vehicle register (`lights_and_vehicleinfo`) with s21 cars' records, and the walk list.
//!
//! s21build `reg.rs` (s21carloader 1.3, MIT, Copyright (c) 2026 S21), itself a port of its
//! `unify.py`: added blocks go into the stock blocks of their type, the block table stays in its
//! place, the closing tables go last on a page of their own.
//!
//! A register is a resource of 64 KiB pages: a header (pointers at `ROOT_HEAD_AT`,
//! `SCHEMAS_AT`, `ENUMS_AT`, `BLOCKS_AT`), blocks of one type each, a block table of
//! `{type: u32, size: u32, address: u64}` rows, and closing tables (schemas, enums). Addresses are
//! `BASE` plus the offset; a reference is `offset << 20 | block number` (1-based).

#![expect(
    clippy::many_single_char_names,
    reason = "the names s21build gives, so the port reads side by side with it"
)]

use std::collections::{BTreeMap, BTreeSet};

use super::bytes::{
    ALIGN, Error, R, U32, U64, bytes_at, pad, put, rd16, rd32, rd64, rdn, span, u32_of, us,
};

/// Where the resource's virtual block is mapped: an address is this plus the offset.
const BASE: u64 = 0x5000_0000;
/// Largest block.
const MOST: usize = 0x10_0000;
/// The root block's type.
const ROOT: u32 = 0xd25f_fb01;
/// A block of plain references (the root's record list is one).
const REFS: u32 = 7;
/// A block of arrays (`{count, capacity, reference}`).
const ARRAYS: u32 = 0x5c;
/// Types below this are plain blocks, not in the schemas.
const PLAIN: u32 = 0x100;
/// A field whose name hash is this is skipped (s21build: "0x100").
const SKIPPED_FIELD: u32 = 0x100;

/// Header: the root head pointer, the closing tables' pointers (schemas, enums, a third), the
/// block table pointer, and the schema, enum and block counts (`u16`).
const ROOT_HEAD_AT: usize = 0x08;
const SCHEMAS_AT: usize = 0x28;
const ENUMS_AT: usize = 0x30;
const BLOCKS_AT: usize = 0x38;
const THIRD_AT: usize = 0x40;
const SCHEMA_COUNT_AT: usize = 0x48;
const ENUM_COUNT_AT: usize = 0x4a;
const BLOCK_COUNT_AT: usize = 0x4c;
const HEADER: usize = 0x60;
/// Bytes of the root head moved with it.
const ROOT_HEAD: usize = 0x30;

/// A block table row: type, size (`u32`), address (`u64`).
const ROW: usize = 16;
const ROW_SIZE: usize = U32;
const ROW_ADDRESS: usize = 2 * U32;
/// A schema row: type, ..., fields pointer at 16, struct size at 24, flags at 28 (field count above
/// [`FIELD_COUNT_SHIFT`]).
const SCHEMA_ROW: usize = 32;
const SCHEMA_FIELDS: usize = 16;
const SCHEMA_SIZE: usize = 24;
const SCHEMA_FLAGS: usize = 28;
const FIELD_COUNT_SHIFT: u32 = 16;
/// A field: name hash, offset, kind word, extra (`u32` each).
const FIELD: usize = 4 * U32;
/// The four words' places in a field as [`schemas`] gives it.
const FIELD_HASH: usize = 0;
const FIELD_OFFSET: usize = 1;
const FIELD_KIND: usize = 2;
const FIELD_EXTRA: usize = 3;
/// An enum row: 24 bytes, its pointer at 8.
const ENUM_ROW: usize = 24;
const ENUM_POINTER: usize = 8;
/// The kind word's type code, and the codes the reference walk follows.
const KIND: u32 = 0xff;
const STRUCT: u32 = 5;
const POINTERS: [u32; 4] = [7, 0x42, 0x52, 0x50];
/// An array: count, capacity (`u32`), then its reference at 8; 16 bytes.
const ARRAY_REF: usize = 8;
const ARRAY: usize = 16;

/// The root: the record list's count and capacity (`u32`), then its reference.
const ROOT_COUNT: usize = 0x28;
const ROOT_CAPACITY: usize = 0x2c;
const ROOT_LIST: usize = 0x30;

/// A reference: the block number in the low bits, the offset above [`REF_SHIFT`].
const REF_BLOCK: u64 = 0xf_ffff;
const REF_SHIFT: u32 = 20;

/// Pages: the resource's, and the small one the closing tables start after.
const PAGE: usize = 0x1_0000;
const SMALL_PAGE: usize = 0x1000;
/// Alignment of a block that started off one.
const HALF_ALIGN: usize = 8;
/// A block table found within this many bytes of a hole's start, in steps of [`HALF_ALIGN`].
const TABLE_SLACK: usize = 16;

/// `S21REG01`: magic, type count, record count, fix-up count (`u32` at 8, 12, 16); from 24 each
/// type `{type: u32, length: u32, bytes padded to 16}`, then records and fix-ups, `{u32, u32}` each.
const FRAGMENT_MAGIC: &[u8] = b"S21REG01";
const FRAGMENT_TYPES: usize = 8;
const FRAGMENT_RECORDS: usize = 12;
const FRAGMENT_FIXES: usize = 16;
const FRAGMENT_HEAD: usize = 24;
const PAIR: usize = 2 * U32;

/// The walk list's two block types (entries, root) and its root: a reference to the entries, a
/// reference, the count and capacity (`u16`).
const WALK_TYPES: [u32; 2] = [0x100, 0x2bf7_6252];
const WALK_ENTRY: usize = 16;
const WALK_KEY: usize = U64;
const WALK_REF: usize = 8;
const WALK_COUNT: usize = 16;
const WALK_CAPACITY: usize = 18;
/// The walk list's blocks after a merge: entries, root, the new entries.
const WALK_BLOCKS: u16 = 3;

fn check(ok: bool, why: &'static str) -> R<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::Register(why))
    }
}

fn offset(v: u64) -> R<usize> {
    us(v.checked_sub(BASE)
        .ok_or(Error::Register("an address below the base"))?)
}

fn address(o: usize) -> R<u64> {
    Ok(BASE + u64::try_from(o).map_err(|_| Error::Size)?)
}

/// The offset of the address at `at` of `d`.
fn ptr(d: &[u8], at: usize) -> R<usize> {
    let v = rd64(d, at)?;
    offset(v)
}

/// The block number (0-based) and offset of reference `v`.
fn split_ref(v: u64) -> R<(usize, usize)> {
    let block = us(v & REF_BLOCK)?
        .checked_sub(1)
        .ok_or(Error::Register("a null reference"))?;
    Ok((block, us(v >> REF_SHIFT)?))
}

/// A place in a block: the block (0-based) and the offset in it.
#[derive(Clone, Copy)]
struct Ref {
    block: usize,
    at: usize,
}

impl Ref {
    /// The reference to this place.
    fn value(self) -> R<u64> {
        let b = u64::try_from(self.block + 1).map_err(|_| Error::Size)?;
        let o = u64::try_from(self.at).map_err(|_| Error::Size)?;
        Ok(b | o << REF_SHIFT)
    }
}

fn u16_of(v: usize) -> R<u16> {
    u16::try_from(v).map_err(|_| Error::Size)
}

fn put16(d: &mut [u8], at: usize, v: u16) -> R<()> {
    put(d, at, &v.to_le_bytes())
}

fn put32(d: &mut [u8], at: usize, v: u32) -> R<()> {
    put(d, at, &v.to_le_bytes())
}

fn put64(d: &mut [u8], at: usize, v: u64) -> R<()> {
    put(d, at, &v.to_le_bytes())
}

/// A block: type, size, address.
type Row = (u32, usize, u64);

/// Every block, in the table's order (s21build `rows`).
///
/// # Errors
/// The table is cut short.
pub fn rows(d: &[u8]) -> R<Vec<Row>> {
    let t = ptr(d, BLOCKS_AT)?;
    (0..usize::from(rd16(d, BLOCK_COUNT_AT)?))
        .map(|k| {
            let at = t + ROW * k;
            Ok((
                rd32(d, at)?,
                rdn(d, at + ROW_SIZE)?,
                rd64(d, at + ROW_ADDRESS)?,
            ))
        })
        .collect()
}

/// Struct size and fields (`[hash, offset, kind, extra]`) of every schema, by type.
pub type Schemas = BTreeMap<u32, (usize, Vec<[u32; 4]>)>;

/// The register's schemas (s21build `schemas`).
///
/// # Errors
/// The schema table is cut short.
pub fn schemas(d: &[u8]) -> R<Schemas> {
    let t = ptr(d, SCHEMAS_AT)?;
    let mut out = BTreeMap::new();
    for k in 0..usize::from(rd16(d, SCHEMA_COUNT_AT)?) {
        let a = t + SCHEMA_ROW * k;
        let fields_at = ptr(d, a + SCHEMA_FIELDS)?;
        let count = rdn(d, a + SCHEMA_FLAGS)? >> FIELD_COUNT_SHIFT;
        let fields = (0..count)
            .map(|i| {
                let f = fields_at + FIELD * i;
                Ok([
                    rd32(d, f)?,
                    rd32(d, f + U32)?,
                    rd32(d, f + 2 * U32)?,
                    rd32(d, f + FIELD - U32)?,
                ])
            })
            .collect::<R<Vec<_>>>()?;
        let size = rdn(d, a + SCHEMA_SIZE)?;
        out.insert(rd32(d, a)?, (size, fields));
    }
    Ok(out)
}

/// The blocks, the root block's offset and its record list (s21build `rdp`).
struct Register {
    rows: Vec<Row>,
    root: usize,
    list: Vec<u64>,
}

fn register(d: &[u8]) -> R<Register> {
    let rows = rows(d)?;
    let root_row = rows
        .iter()
        .find(|r| r.0 == ROOT)
        .ok_or(Error::Register("no root block"))?;
    let root = offset(root_row.2)?;
    let n = rdn(d, root + ROOT_COUNT)?;
    let list_ref = rd64(d, root + ROOT_LIST)?;
    let (block, at) = split_ref(list_ref)?;
    let row = rows
        .get(block)
        .ok_or(Error::Register("a reference to no block"))?;
    let at = offset(row.2)? + at;
    let list = (0..n).map(|i| rd64(d, at + U64 * i)).collect::<R<_>>()?;
    Ok(Register { rows, root, list })
}

/// How many records a register has (s21build `count`).
///
/// # Errors
/// Not a register.
pub fn count(d: &[u8]) -> R<usize> {
    Ok(register(d)?.list.len())
}

/// A car's `S21REG01` fragment: its blocks by type, its records (block, offset) and the places of
/// references between its blocks (block, offset).
struct Fragment {
    types: Vec<(u32, Vec<u8>)>,
    records: Vec<(u32, u32)>,
    fixes: Vec<(u32, u32)>,
}

/// The `(u32, u32)` pairs that make up `f`.
fn pairs(f: &[u8]) -> R<Vec<(u32, u32)>> {
    f.as_chunks::<PAIR>()
        .0
        .iter()
        .map(|p| {
            let first = rd32(p, 0)?;
            Ok((first, rd32(p, U32)?))
        })
        .collect()
}

fn fragment(f: &[u8]) -> R<Fragment> {
    check(
        f.len() >= FRAGMENT_HEAD && f.starts_with(FRAGMENT_MAGIC),
        "not a register fragment",
    )?;
    let nt = rdn(f, FRAGMENT_TYPES)?;
    let nr = rdn(f, FRAGMENT_RECORDS)?;
    let nf = rdn(f, FRAGMENT_FIXES)?;
    let mut at = FRAGMENT_HEAD;
    let mut types = Vec::new();
    for _ in 0..nt {
        let t = rd32(f, at)?;
        let n = rdn(f, at + U32)?;
        at += PAIR;
        types.push((t, span(f, at..at + n)?.to_vec()));
        at += n.next_multiple_of(ALIGN);
    }
    check(
        at + PAIR * (nr + nf) == f.len(),
        "a fragment of the wrong length",
    )?;
    let fixes_at = at + PAIR * nr;
    let records = span(f, at..fixes_at)?;
    let records = pairs(records)?;
    let fixes = span(f, fixes_at..f.len())?;
    let fixes = pairs(fixes)?;
    Ok(Fragment {
        types,
        records,
        fixes,
    })
}

/// One `S21REG01` fragment with the blocks, records and fix-ups of each of `fragments` in turn.
///
/// vise-vfs takes one register fragment from a package. A later fragment's block numbers, and the
/// references at its fix-ups, move past the blocks before it.
///
/// # Errors
/// One of `fragments` is not a fragment, or the whole is too large.
pub fn combine(fragments: &[Vec<u8>]) -> R<Vec<u8>> {
    let mut all = Fragment {
        types: Vec::new(),
        records: Vec::new(),
        fixes: Vec::new(),
    };
    for f in fragments {
        let mut fr = fragment(f)?;
        let shift = u32_of(all.types.len())?;
        let mut data: Vec<Vec<u8>> = fr.types.iter().map(|x| x.1.clone()).collect();
        relocate(&mut data, &fr.fixes, all.types.len())?;
        for (t, d) in fr.types.iter_mut().zip(data) {
            t.1 = d;
        }
        let moved = |(block, at): (u32, u32)| (block + shift, at);
        all.records.extend(fr.records.into_iter().map(moved));
        all.fixes.extend(fr.fixes.into_iter().map(moved));
        all.types.extend(fr.types);
    }
    let mut out = FRAGMENT_MAGIC.to_vec();
    for n in [all.types.len(), all.records.len(), all.fixes.len()] {
        out.extend(u32_of(n)?.to_le_bytes());
    }
    out.resize(FRAGMENT_HEAD, 0);
    for (t, d) in &all.types {
        out.extend(t.to_le_bytes());
        out.extend(u32_of(d.len())?.to_le_bytes());
        out.extend(d);
        // padded by its own length, not to the fragment's alignment
        out.resize(out.len() + d.len().next_multiple_of(ALIGN) - d.len(), 0);
    }
    for (block, at) in all.records.iter().chain(&all.fixes) {
        out.extend(block.to_le_bytes());
        out.extend(at.to_le_bytes());
    }
    Ok(out)
}

/// The field holding a record's 32-bit name (LCK Car Maker `CarCore.cs` `Reg.NameField`).
const NAME_FIELD: u32 = 0xe6e1_7f14;

/// The 32-bit names of the records a car's fragment `f` adds, by the register's `schemas` (records
/// of a type with no name field, and zero names, are left out).
///
/// # Errors
/// `f` is not a fragment.
pub fn record_names(schemas: &Schemas, f: &[u8]) -> R<Vec<u32>> {
    let fr = fragment(f)?;
    let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
    for &(ti, at) in &fr.records {
        let Some((t, blob)) = fr.types.get(us(ti)?) else {
            return Err(Error::Register("a record of no block"));
        };
        let Some(field) = schemas
            .get(t)
            .and_then(|(_, fields)| fields.iter().find(|x| x[FIELD_HASH] == NAME_FIELD))
        else {
            continue;
        };
        let at = us(at)? + us(field[FIELD_OFFSET])?;
        let name = rd32(blob, at)?;
        if name != 0 && seen.insert(name) {
            out.push(name);
        }
    }
    Ok(out)
}

/// Moves a fragment's references (`fixes`: block, offset) to its blocks' places from `base`.
fn relocate(data: &mut [Vec<u8>], fixes: &[(u32, u32)], base: usize) -> R<()> {
    let blocks = data.len();
    for &(bt, bo) in fixes {
        let bt = us(bt)?;
        let bo = us(bo)?;
        let block = data
            .get_mut(bt)
            .ok_or(Error::Register("a fix-up outside the fragment"))?;
        let v = rd64(block, bo)?;
        let to = us(v & REF_BLOCK)?;
        check(
            (1..=blocks).contains(&to),
            "a reference outside the fragment",
        )?;
        let at = us(v >> REF_SHIFT)?;
        let moved = Ref {
            block: to - 1 + base,
            at,
        }
        .value()?;
        put64(block, bo, moved)?;
    }
    Ok(())
}

/// `reg` with every fragment's records added after its own (s21build `merge`).
///
/// # Errors
/// `reg` is not a register as the game's, or a fragment does not fit it.
pub fn merge(reg: &[u8], fragments: &[Vec<u8>]) -> R<Vec<u8>> {
    let b = register(reg)?;
    let s = schemas(reg)?;
    let nb = b.rows.len();
    let mut rows = b.rows.clone();
    let mut out = reg.to_vec();
    check(
        out.len().is_multiple_of(PAGE),
        "a register whose size is not a multiple of 64 KB",
    )?;
    let mut list = b.list.clone();
    let mut added: Vec<(u32, Vec<u8>)> = Vec::new();
    for f in fragments {
        let fr = fragment(f)?;
        let base = nb + added.len();
        if let Some((t, _)) = fr
            .types
            .iter()
            .find(|(t, _)| !s.contains_key(t) && *t >= PLAIN)
        {
            return Err(Error::UnknownType(*t));
        }
        let mut data: Vec<Vec<u8>> = fr.types.iter().map(|x| x.1.clone()).collect();
        relocate(&mut data, &fr.fixes, base)?;
        for &(ti, at) in &fr.records {
            let block = us(ti)? + base;
            let at = us(at)?;
            list.push(Ref { block, at }.value()?);
        }
        added.extend(fr.types.iter().map(|(t, _)| *t).zip(data));
    }
    let l: Vec<u8> = list.iter().flat_map(|v| v.to_le_bytes()).collect();
    check(l.len() < MOST, "too many records")?;
    added.push((REFS, l));
    for (t, d) in &added {
        pad(&mut out, ALIGN);
        rows.push((*t, d.len(), address(out.len())?));
        out.extend(d);
    }
    pad(&mut out, ALIGN);
    let tab = out.len();
    for (t, n, q) in &rows {
        out.extend(t.to_le_bytes());
        out.extend(u32_of(*n)?.to_le_bytes());
        out.extend(q.to_le_bytes());
    }
    pad(&mut out, PAGE);
    let blocks_at = address(tab)?;
    put64(&mut out, BLOCKS_AT, blocks_at)?;
    let block_count = u16_of(rows.len())?;
    put16(&mut out, BLOCK_COUNT_AT, block_count)?;
    let n = u32_of(list.len())?;
    put32(&mut out, b.root + ROOT_COUNT, n)?;
    put32(&mut out, b.root + ROOT_CAPACITY, n)?;
    put64(
        &mut out,
        b.root + ROOT_LIST,
        Ref {
            block: nb + added.len() - 1,
            at: 0,
        }
        .value()?,
    )?;
    unify(&out, reg.len(), &[], &[REFS])
}

/// Whether `v` is a reference into a block after the first `nb` of `r`.
fn added_ref(r: &[Row], nb: usize, v: u64) -> bool {
    let Ok(i) = us(v & REF_BLOCK) else {
        return false;
    };
    nb < i && i <= r.len() && (v >> REF_SHIFT) < r[i - 1].1.max(1) as u64
}

/// The places of references to added blocks in a struct of type `h` at `o` (s21build `walk`).
fn walk(
    h: u32,
    o: usize,
    s: &Schemas,
    ok: &dyn Fn(usize) -> bool,
    l: &mut BTreeSet<usize>,
) -> R<()> {
    let (_, fields) = s.get(&h).ok_or(Error::UnknownType(h))?;
    for f in fields {
        if f[FIELD_HASH] == SKIPPED_FIELD {
            continue;
        }
        let at = o + us(f[FIELD_OFFSET])?;
        match f[FIELD_KIND] & KIND {
            STRUCT => walk(f[FIELD_EXTRA], at, s, ok, l)?,
            ARRAYS if ok(at + ARRAY_REF) => {
                l.insert(at + ARRAY_REF);
            }
            k if POINTERS.contains(&k) && ok(at) => {
                l.insert(at);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Where the references to blocks added after the first `nb` lie, as offsets (s21build `refs`).
fn refs(z: &[u8], r: &[Row], s: &Schemas, nb: usize) -> R<BTreeSet<usize>> {
    let ok = |o: usize| rd64(z, o).is_ok_and(|v| added_ref(r, nb, v));
    let mut l = BTreeSet::new();
    for &(t, k, q) in r {
        let a = offset(q)?;
        if let Some((size, _)) = s.get(&t) {
            for i in 0..k.checked_div(*size).unwrap_or(0) {
                walk(t, a + i * size, s, &ok, &mut l)?;
            }
        } else if t == REFS {
            l.extend(
                (0..k.saturating_sub(U64 - 1))
                    .step_by(U64)
                    .map(|i| a + i)
                    .filter(|o| ok(*o)),
            );
        } else if t == ARRAYS {
            l.extend(
                (0..k.saturating_sub(ARRAY - 1))
                    .step_by(ARRAY)
                    .map(|i| a + i + ARRAY_REF)
                    .filter(|o| ok(*o)),
            );
        }
    }
    Ok(l)
}

/// What [`unify`] lays out, in its order: a stock block, the block table, the root head.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Item {
    Block(usize),
    Table,
    Meta,
}

/// A place of the stock register: start, end, what.
type Placed = (usize, usize, Item);

/// The stock blocks' contents and types with the added blocks put into them (or after them), and
/// where each added block went: (block, offset in it).
struct Blocks {
    content: Vec<Vec<u8>>,
    types: Vec<u32>,
    place: BTreeMap<usize, (usize, usize)>,
}

fn blocks(out: &[u8], r: &[Row], s: &Schemas, nb: usize, whole: &[u32]) -> R<Blocks> {
    let mut content: Vec<Vec<u8>> = r[..nb]
        .iter()
        .map(|&(_, k, q)| {
            let a = offset(q)?;
            Ok(span(out, a..a + k)?.to_vec())
        })
        .collect::<R<_>>()?;
    let mut types: Vec<u32> = r[..nb].iter().map(|x| x.0).collect();
    for t in whole {
        check(
            types.iter().filter(|x| *x == t).count() == 1,
            "a type replaced whole is not one block",
        )?;
        if let Some(j) = types.iter().position(|x| x == t) {
            content[j].clear();
        }
    }
    let mut place = BTreeMap::new();
    for (i, &(t, k, q)) in r.iter().enumerate().skip(nb) {
        let a = offset(q)?;
        let data = span(out, a..a + k)?;
        let home = (0..nb)
            .rev()
            .find(|&j| types[j] == t && content[j].len() + ALIGN + k <= MOST);
        if let Some(j) = home {
            let c = &mut content[j];
            if let Some((size, _)) = s.get(&t) {
                check(
                    c.len().checked_rem(*size).unwrap_or(0) == 0,
                    "a block not of whole structs",
                )?;
            } else {
                pad(c, ALIGN);
            }
            place.insert(i, (j, c.len()));
            c.extend(data);
        } else {
            types.push(t);
            content.push(data.to_vec());
            place.insert(i, (content.len() - 1, 0));
        }
    }
    Ok(Blocks {
        content,
        types,
        place,
    })
}

/// Where a stock register's closing tables start and where its root head is.
#[derive(Clone, Copy)]
struct Marks {
    cut: usize,
    head: usize,
}

/// The non-zero data in the stock register's holes (between blocks, before the closing tables):
/// the old block table and the root head, as places. Gives the places and the old table's offset.
fn holes(
    out: &[u8],
    r: &[Row],
    nb: usize,
    covered: &[Placed],
    marks: Marks,
) -> R<(Vec<Placed>, usize)> {
    let Marks { cut, head: m } = marks;
    let mut holes = Vec::new();
    let mut at = HEADER;
    for &(a, b, _) in covered {
        if a > at {
            holes.push((at, a));
        }
        at = at.max(b);
    }
    if cut > at {
        holes.push((at, cut));
    }
    let mut items = Vec::new();
    let mut old_table = None;
    let (first_type, first_size) = (r[0].0, r[0].1);
    for &(a, b) in &holes {
        let hole = span(out, a..b)?;
        if hole.iter().all(|&c| c == 0) {
            continue;
        }
        let mut x = hole.to_vec();
        let lim = TABLE_SLACK.min((b - a).saturating_sub(TABLE_SLACK - 1));
        let hit = (0..lim).step_by(HALF_ALIGN).any(|g| {
            rd32(out, a + g).is_ok_and(|t| t == first_type)
                && rd32(out, a + g + U32).is_ok_and(|n| us(n).is_ok_and(|n| n == first_size))
        });
        if hit {
            let g = (0..TABLE_SLACK)
                .step_by(HALF_ALIGN)
                .find(|&g| rd32(out, a + g).is_ok_and(|t| t == first_type))
                .unwrap_or(0);
            old_table = Some(a + g);
            items.push((a + g, a + g + ROW * nb, Item::Table));
            x = span(out, a + g + ROW * nb..b)?.to_vec();
            x.extend(span(out, a..a + g)?);
        }
        if x.iter().any(|&c| c != 0) {
            check(m >= a && m < b, "unknown data in a hole")?;
            items.push((m, b.min(m + ROOT_HEAD), Item::Meta));
            check(
                span(out, a..m)?.iter().all(|&c| c == 0)
                    || old_table.is_some_and(|t| a <= t && t < m),
                "data before the root's head",
            )?;
        }
    }
    let old_table = old_table.ok_or(Error::Register("no block table found"))?;
    Ok((items, old_table))
}

/// Puts `data` at the end of `z` at a multiple of `align`, not across a page when `big`.
fn place_at(z: &mut Vec<u8>, data: &[u8], align: usize, big: bool) -> usize {
    pad(z, align);
    if big && !data.is_empty() && z.len() / PAGE != (z.len() + data.len() - 1) / PAGE {
        pad(z, PAGE);
    }
    let a = z.len();
    z.extend(data);
    a
}

/// Lays out a register with blocks added as the game's (s21build `unify`).
///
/// `out`: a stock register of `size` bytes, blocks added behind it and the whole block table last.
/// Lays it out as the game's: added blocks in the stock blocks of their type, the table in its
/// place, the closing tables after. `extra`: more places of references to added blocks; `whole`:
/// types whose added block replaces the stock one.
///
/// # Errors
/// `out` is not laid out as the builder expects.
#[expect(
    clippy::too_many_lines,
    reason = "one port of one function, step by step as s21build's"
)]
pub fn unify(out: &[u8], size: usize, extra: &[usize], whole: &[u32]) -> R<Vec<u8>> {
    let r = rows(out)?;
    let s = schemas(out)?;
    check(
        ptr(out, BLOCKS_AT)? >= size && size.is_multiple_of(ALIGN),
        "not a register with blocks added",
    )?;
    let starts: Vec<usize> = r.iter().map(|x| offset(x.2)).collect::<R<_>>()?;
    let nb = starts.iter().position(|&a| a >= size).unwrap_or(r.len());
    check(
        starts[nb..].iter().all(|&a| a >= size)
            && r[..nb].iter().zip(&starts).all(|(x, &a)| a + x.1 <= size),
        "blocks out of order",
    )?;
    let mut l = refs(out, &r, &s, nb)?;
    l.extend(extra.iter().copied());
    let Blocks {
        content,
        types,
        place,
    } = blocks(out, &r, &s, nb, whole)?;
    let heads: Vec<usize> = [SCHEMAS_AT, ENUMS_AT, THIRD_AT]
        .into_iter()
        .filter(|&o| rd64(out, o).is_ok_and(|v| (BASE..address(size).unwrap_or(BASE)).contains(&v)))
        .collect();
    let cut = heads
        .iter()
        .map(|&o| rd64(out, o).and_then(offset))
        .collect::<R<Vec<_>>>()?
        .into_iter()
        .min()
        .ok_or(Error::Register("no closing tables"))?;
    let mut covered: Vec<Placed> = r[..nb]
        .iter()
        .zip(&starts)
        .enumerate()
        .filter(|(_, (x, _))| x.1 > 0)
        .map(|(j, (x, &a))| (a, a + x.1, Item::Block(j)))
        .collect();
    covered.sort_unstable();
    let m = ptr(out, ROOT_HEAD_AT)?;
    let (found, _) = holes(out, &r, nb, &covered, Marks { cut, head: m })?;
    let mut items = covered.clone();
    items.extend(found);
    items.sort_unstable();
    if !items.iter().any(|i| i.2 == Item::Meta) {
        check(
            m == 0 || covered.iter().any(|&(a, b, _)| a <= m && m < b),
            "the root head outside the blocks",
        )?;
    }
    let mut z: Vec<u8> = span(out, 0..HEADER)?.to_vec();
    let mut pos: BTreeMap<usize, usize> = BTreeMap::new();
    let (mut tab, mut root) = (None, None);
    let big = !size.is_multiple_of(PAGE);
    for &(a, b, w) in &items {
        match w {
            Item::Block(j) => {
                let align = if a.is_multiple_of(ALIGN) {
                    ALIGN
                } else {
                    HALF_ALIGN
                };
                pos.insert(j, place_at(&mut z, &content[j], align, big));
            }
            Item::Table => {
                tab = Some(place_at(&mut z, &vec![0u8; ROW * types.len()], ALIGN, big));
            }
            Item::Meta => root = Some(place_at(&mut z, span(out, a..b)?, ALIGN, big)),
        }
    }
    for (j, c) in content.iter().enumerate() {
        pos.entry(j)
            .or_insert_with(|| place_at(&mut z, c, ALIGN, big));
    }
    let tab = tab.ok_or(Error::Register("no block table found"))?;
    let root = if let Some(root) = root {
        root
    } else {
        let &(_, _, w) = covered
            .iter()
            .find(|&&(a, b, _)| a <= m && m < b)
            .ok_or(Error::Register("no root head"))?;
        let Item::Block(j) = w else {
            return Err(Error::Register("no root head"));
        };
        pos[&j] + m - starts[j]
    };
    for (j, t) in types.iter().enumerate() {
        put32(&mut z, tab + ROW * j, *t)?;
        let n = u32_of(content[j].len())?;
        put32(&mut z, tab + ROW * j + ROW_SIZE, n)?;
        let at = address(pos[&j])?;
        put64(&mut z, tab + ROW * j + ROW_ADDRESS, at)?;
    }
    for &o in &l {
        let i = r
            .iter()
            .zip(&starts)
            .position(|(x, &a)| a <= o && o < a + x.1)
            .ok_or(Error::Register("a reference outside the blocks"))?;
        let (j, base) = place.get(&i).copied().unwrap_or((i, 0));
        let v = rd64(out, o)?;
        let (to, at) = split_ref(v)?;
        let &(jj, off) = place
            .get(&to)
            .ok_or(Error::Register("a reference to a block not added"))?;
        put64(
            &mut z,
            pos[&j] + base + o - starts[i],
            Ref {
                block: jj,
                at: at + off,
            }
            .value()?,
        )?;
    }
    let ends = Closing {
        size,
        cut,
        heads: &heads,
        tab,
        root,
        blocks: types.len(),
    };
    close(out, z, &ends)
}

/// Where the closing tables go: the stock register's `size` and `cut`, the `heads` pointing at
/// them, and the new block table, root head and block count.
struct Closing<'a> {
    size: usize,
    cut: usize,
    heads: &'a [usize],
    tab: usize,
    root: usize,
    blocks: usize,
}

/// The closing tables of `out` (from `cut`) after `z`, from the next page but one at the earliest,
/// their pointers moved, and the header's (end of s21build `unify`).
fn close(out: &[u8], mut z: Vec<u8>, ends: &Closing<'_>) -> R<Vec<u8>> {
    let &Closing {
        size,
        cut,
        heads,
        tab,
        root,
        blocks,
    } = ends;
    let whole_pages = size.is_multiple_of(PAGE);
    let mut b = z.len().next_multiple_of(SMALL_PAGE);
    if whole_pages {
        b += SMALL_PAGE;
    }
    b += (cut + ALIGN - b % ALIGN) % ALIGN;
    let stock = span(out, 0..size)?;
    let end = stock.iter().rposition(|&c| c != 0).map_or(0, |p| p + 1);
    let end = (end.next_multiple_of(ALIGN) + ALIGN).min(size);
    z.resize(b, 0);
    z.extend(span(out, cut..end)?);
    let moved = |v: u64| -> R<u64> { address(offset(v)? - cut + b) };
    for &o in heads {
        let v = rd64(out, o)?;
        let v = moved(v)?;
        put64(&mut z, o, v)?;
    }
    let blocks_at = address(tab)?;
    put64(&mut z, BLOCKS_AT, blocks_at)?;
    let block_count = u16_of(blocks)?;
    put16(&mut z, BLOCK_COUNT_AT, block_count)?;
    let root_at = address(root)?;
    put64(&mut z, ROOT_HEAD_AT, root_at)?;
    for (head, count, step, at) in [
        (SCHEMAS_AT, SCHEMA_COUNT_AT, SCHEMA_ROW, SCHEMA_FIELDS),
        (ENUMS_AT, ENUM_COUNT_AT, ENUM_ROW, ENUM_POINTER),
    ] {
        let q = rd64(&z, head)?;
        if !(BASE..address(z.len())?).contains(&q) {
            continue;
        }
        for k in 0..usize::from(rd16(&z, count)?) {
            let o = offset(q)? + step * k + at;
            let v = rd64(&z, o)?;
            if (BASE..address(size)?).contains(&v) {
                let at = offset(v)?;
                check(at >= cut, "a table pointing before the tables")?;
                let v = moved(v)?;
                put64(&mut z, o, v)?;
            }
        }
    }
    pad(&mut z, if whole_pages { PAGE } else { ALIGN });
    let rr = rows(&z)?;
    let fits = rr
        .iter()
        .all(|&(_, k, q)| offset(q).is_ok_and(|a| a + k <= b));
    check(fits && rr.len() == blocks, "the layout check failed")?;
    Ok(z)
}

/// A walk entry's key, as its bytes.
fn walk_key(x: &[u8; WALK_ENTRY]) -> [u8; WALK_KEY] {
    let mut k = [0; WALK_KEY];
    k.copy_from_slice(&x[..WALK_KEY]);
    k
}

/// The walk list (a sorted map of 16-byte entries, a `u64` key first) with `entries` added
/// (s21build `walk_merge`).
///
/// # Errors
/// Not the walk list, or an entry is not 16 bytes.
pub fn walk_merge(d: &[u8], entries: &[Vec<u8>]) -> R<Vec<u8>> {
    let b = rows(d)?;
    check(b.iter().map(|x| x.0).eq(WALK_TYPES), "not the walk list")?;
    let root = offset(b[1].2)?;
    let one = rd64(d, root)?;
    let n = usize::from(rd16(d, root + WALK_COUNT)?);
    let c = usize::from(rd16(d, root + WALK_CAPACITY)?);
    check(
        one == 1 && n == c && n * WALK_ENTRY == b[0].1,
        "the walk list's root",
    )?;
    let at0 = offset(b[0].2)?;
    let mut e: Vec<[u8; WALK_ENTRY]> = (0..n)
        .map(|i| bytes_at(d, at0 + WALK_ENTRY * i))
        .collect::<R<_>>()?;
    let mut keys: BTreeSet<[u8; WALK_KEY]> = e.iter().map(walk_key).collect();
    for x in entries {
        let x = <[u8; WALK_ENTRY]>::try_from(x.as_slice())
            .map_err(|_| Error::List("a walk entry is not 16 bytes"))?;
        if keys.insert(walk_key(&x)) {
            e.push(x);
        }
    }
    e.sort_by_key(|x| rd64(x, 0).unwrap_or_default());
    let m = e.len();
    if m == n {
        return Ok(d.to_vec());
    }
    let mut out = d.to_vec();
    pad(&mut out, ALIGN);
    let at = out.len();
    out.extend(e.iter().flatten());
    let tab = out.len();
    for (t, s, o) in b
        .iter()
        .copied()
        .chain([(WALK_TYPES[0], WALK_ENTRY * m, address(at)?)])
    {
        out.extend(t.to_le_bytes());
        out.extend(u32_of(s)?.to_le_bytes());
        out.extend(o.to_le_bytes());
    }
    let blocks_at = address(tab)?;
    put64(&mut out, BLOCKS_AT, blocks_at)?;
    put16(&mut out, BLOCK_COUNT_AT, WALK_BLOCKS)?;
    put64(&mut out, root, 1)?;
    put64(&mut out, root + WALK_REF, u64::from(WALK_BLOCKS))?;
    let m = u16_of(m)?;
    put16(&mut out, root + WALK_COUNT, m)?;
    put16(&mut out, root + WALK_CAPACITY, m)?;
    unify(&out, d.len(), &[root + WALK_REF], &[WALK_TYPES[0]])
}

#[cfg(test)]
#[path = "register_tests.rs"]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the made-up register, for the s21 cars' tests"
)]
pub(crate) mod tests;
