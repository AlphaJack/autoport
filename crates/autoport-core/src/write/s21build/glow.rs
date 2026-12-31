//! Points of light ([`Glow`]) put in an s21 car's model item.
//!
//! The item is in the car's `S21PSIN1` fragment of the shared models list (s21 part `models`),
//! which [`super::lists::psin_append`] adds to the game's.
//!
//! The item (`_0x35113883`, 0xb0 bytes) is a block part of the fragment: its model's 64-bit name
//! code at +8, its points `_0xD54FAEAC` (an array `{u32 count, u32 capacity, u64 reference}` at
//! +0x70 of 16-byte points x, y, z, w) and its lamp groups `_0x25491BF3` (a hash map `{u32
//! groups, u32 count, u64 reference}` at +0xa0 of 0x110-byte groups: 16 control bytes, below
//! 0x80 where a slot is taken, then 16 slots `{u32 lamp code, u32, u16 first point, u16 how
//! many, u32}`), both references fix-ups of the fragment into its other parts. The added points
//! go after the item's own, and each bar's lamp takes its slot's range among them; no slot is
//! added, so the map stays as it is hashed.
//!
//! Not s21carloader's: after Valet's `f_points` (`src/loader/features.c`; H4zeyaf,
//! <https://github.com/H4zeyaf/Valet>, `d5a3df0`), which does the same to the item in the game's
//! memory, and refuses what it refuses: points that are not one array (count and capacity
//! apart), none, more than [`MOST_POINTS`] with the added, no group or more than
//! [`MOST_GROUPS`], a lamp with no slot, a slot whose own range goes past the item's points.
//! Then nothing is touched. FORMATS.md -> "Valet (`valet.ini`)".

use std::fmt;
use std::ops::Range;

use super::bytes::{Error as Bytes, R, U32, U64, put, rd16, rd32, rd64, rdn, span, u32_of, us};
use super::lists::{FRAGMENT_MAGIC, Reader};
use crate::ir::glow::{Bar, Glow};

/// The model item: its size, and where its model code, points and lamp groups are.
const ITEM: usize = 0xb0;
const ITEM_MODEL: usize = 8;
const POINTS_AT: usize = 0x70;
const POINTS_REF: usize = 0x78;
const GROUPS_AT: usize = 0xa0;
const GROUPS_REF: usize = 0xa8;
/// A point: four `f32`.
const POINT: usize = 16;
/// A lamp group: its control bytes, then its slots.
const GROUP: usize = 0x110;
const SLOTS: usize = 16;
const SLOT: usize = 16;
/// Where a slot's range (`u16` first, `u16` how many) is.
const SLOT_RANGE: usize = 8;
/// A control byte from this up: no lamp in the slot.
const FREE: u8 = 0x80;
/// Most points and groups Valet takes (`f_points`).
pub const MOST_POINTS: usize = 8000;
pub const MOST_GROUPS: usize = 16;
/// A fix-up: its block and offset, the block and offset it points to (`u32` each).
const FIXUP: usize = 4 * U32;

/// Why the points do not go in the car's model item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The fragment does not read.
    Fragment(Bytes),
    /// The item's points are not one array: count and capacity apart, or none.
    Points { count: u32, capacity: u32 },
    /// The item's points with the added are more than Valet takes.
    TooMany(usize),
    /// The item has no lamp group, or more than Valet takes.
    Groups(usize),
    /// A bar's lamp has no slot in the item's groups.
    NoSlot(u32),
    /// A lamp's own range goes past the item's points.
    PastPoints(u32),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fragment(e) => write!(f, "the models fragment: {e}"),
            Self::Points { count, capacity } => write!(
                f,
                "the model item has {count} points in room for {capacity}, not what Valet takes"
            ),
            Self::TooMany(n) => write!(f, "{n} points with the added, over {MOST_POINTS}"),
            Self::Groups(n) => write!(
                f,
                "the model item has {n} lamp groups, not 1 to {MOST_GROUPS}"
            ),
            Self::NoSlot(lamp) => write!(f, "lamp {lamp:08x} has no slot in the model item"),
            Self::PastPoints(lamp) => write!(
                f,
                "lamp {lamp:08x}'s own range goes past the model item's points"
            ),
        }
    }
}

impl std::error::Error for Refused {}

impl From<Bytes> for Refused {
    fn from(e: Bytes) -> Self {
        Self::Fragment(e)
    }
}

/// A fix-up of a fragment: in block `block` at `at` of its part, to block `to_block` at `to`.
#[derive(Debug, Clone, Copy)]
struct Fixup {
    block: usize,
    at: usize,
    to_block: usize,
    to: usize,
}

/// An `S21PSIN1` fragment: its block parts and fix-ups, and the rest (arrays and their items)
/// as it is. The rest points into the parts by offset, so parts may grow at their ends only.
struct Fragment<'a> {
    counts: [usize; 2],
    parts: Vec<(usize, Vec<u8>)>,
    fixups: Vec<Fixup>,
    rest: &'a [u8],
}

fn parse(f: &[u8]) -> R<Fragment<'_>> {
    if !f.starts_with(FRAGMENT_MAGIC) {
        return Err(Bytes::List("not a PSIN fragment"));
    }
    let mut rd = Reader {
        f,
        at: FRAGMENT_MAGIC.len(),
    };
    let [nb, nf, na, nm] = rd.words()?;
    let mut parts = Vec::new();
    for _ in 0..nb {
        let block = rd.u32()?;
        let n = rd.u32()?;
        parts.push((block, rd.take(n)?));
    }
    let mut fixups = Vec::new();
    for _ in 0..nf {
        let [block, at, to_block, to] = rd.words()?;
        fixups.push(Fixup {
            block,
            at,
            to_block,
            to,
        });
    }
    Ok(Fragment {
        counts: [na, nm],
        parts,
        fixups,
        rest: span(f, rd.at..f.len())?,
    })
}

fn encode(fr: &Fragment<'_>) -> R<Vec<u8>> {
    let mut out = FRAGMENT_MAGIC.to_vec();
    let [na, nm] = fr.counts;
    for n in [fr.parts.len(), fr.fixups.len(), na, nm] {
        out.extend(u32_of(n)?.to_le_bytes());
    }
    for (block, bytes) in &fr.parts {
        out.extend(u32_of(*block)?.to_le_bytes());
        out.extend(u32_of(bytes.len())?.to_le_bytes());
        out.extend(bytes);
    }
    out.reserve(fr.fixups.len() * FIXUP);
    for x in &fr.fixups {
        for n in [x.block, x.at, x.to_block, x.to] {
            out.extend(u32_of(n)?.to_le_bytes());
        }
    }
    out.extend(fr.rest);
    Ok(out)
}

/// Where the model item is: its part and offset, and its points' and groups' fix-ups.
#[derive(Debug, Clone, Copy)]
struct Item {
    part: usize,
    at: usize,
    points: usize,
    groups: usize,
}

/// The item of the model `model`: a part's `ITEM` bytes with its code at +8 and both references
/// fixed up.
fn find_item(fr: &Fragment<'_>, model: u64) -> Option<Item> {
    let fixup = |(block, at): (usize, usize)| {
        fr.fixups
            .iter()
            .position(|x| x.block == block && x.at == at)
    };
    fr.parts.iter().enumerate().find_map(|(part, (block, b))| {
        (0..b.len().saturating_sub(ITEM - 1))
            .step_by(U64)
            .find_map(|at| {
                if rd64(b, at + ITEM_MODEL).ok()? != model {
                    return None;
                }
                Some(Item {
                    part,
                    at,
                    points: fixup((*block, at + POINTS_REF))?,
                    groups: fixup((*block, at + GROUPS_REF))?,
                })
            })
    })
}

/// The part a fix-up points into.
fn target(fr: &Fragment<'_>, fixup: usize) -> R<(usize, usize)> {
    let x = fr.fixups.get(fixup).ok_or(Bytes::List("no such fix-up"))?;
    let part = fr
        .parts
        .iter()
        .position(|(b, _)| *b == x.to_block)
        .ok_or(Bytes::List("a fix-up to a block not given"))?;
    Ok((part, x.to))
}

/// Each bar's lamp's slot in `groups` (the item's lamp groups) set to its range after the
/// item's `count` points.
fn set_bars(groups: &mut [u8], bars: &[Bar], count: usize) -> Result<(), Refused> {
    for bar in bars {
        let slot = (0..groups.len() / GROUP)
            .flat_map(|g| (0..SLOTS).map(move |s| (g * GROUP, s)))
            .find(|&(g, s)| {
                groups[g + s] < FREE
                    && rd32(groups, g + SLOTS + s * SLOT).is_ok_and(|c| c == bar.lamp)
            })
            .map(|(g, s)| g + SLOTS + s * SLOT + SLOT_RANGE)
            .ok_or(Refused::NoSlot(bar.lamp))?;
        let first = rd16(groups, slot)?;
        let n = rd16(groups, slot + size_of::<u16>())?;
        if usize::from(first) + usize::from(n) > count {
            return Err(Refused::PastPoints(bar.lamp));
        }
        let first = u16::try_from(count + usize::from(bar.first)).map_err(|_| Bytes::Size)?;
        put(groups, slot, &first.to_le_bytes())?;
        put(groups, slot + size_of::<u16>(), &bar.count.to_le_bytes())?;
    }
    Ok(())
}

/// The item's points (the bytes `own` of `part`), followed by `added`: grown in place when they
/// end the part, else copied to its end at the same alignment. Where they start now.
fn add_points(part: &mut Vec<u8>, own: Range<usize>, added: &[u8]) -> R<usize> {
    let to = own.start;
    if own.end == part.len() {
        part.extend(added);
        return Ok(to);
    }
    let own = span(part, own)?.to_vec();
    let at = part.len() + (to % POINT + POINT - part.len() % POINT) % POINT;
    part.resize(at, 0);
    part.extend(own);
    part.extend(added);
    Ok(at)
}

/// `fragment` (an `S21PSIN1` fragment of the models list) with `glow` in its model item;
/// `None` when it has no item of `glow`'s model.
///
/// # Errors
/// The fragment does not read, or Valet would refuse the item or a bar (see the module).
pub fn apply(fragment: &[u8], glow: &Glow) -> Result<Option<Vec<u8>>, Refused> {
    let mut fr = parse(fragment)?;
    let Some(item) = find_item(&fr, glow.model) else {
        return Ok(None);
    };
    let it = &fr.parts[item.part].1;
    let count = rd32(it, item.at + POINTS_AT)?;
    let capacity = rd32(it, item.at + POINTS_AT + U32)?;
    if count != capacity || count == 0 {
        return Err(Refused::Points { count, capacity });
    }
    let count = us(count)?;
    let total = count + glow.points.len();
    if total > MOST_POINTS {
        return Err(Refused::TooMany(total));
    }
    let groups = rdn(it, item.at + GROUPS_AT)?;
    if groups == 0 || groups > MOST_GROUPS {
        return Err(Refused::Groups(groups));
    }
    let (groups_part, groups_at) = target(&fr, item.groups)?;
    let table = groups_at..groups_at + groups * GROUP;
    let mut table = span(&fr.parts[groups_part].1, table)?.to_vec();
    set_bars(&mut table, &glow.bars, count)?;
    put(&mut fr.parts[groups_part].1, groups_at, &table)?;
    let added: Vec<u8> = glow
        .points
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let (points_part, points_at) = target(&fr, item.points)?;
    let own = points_at..points_at + count * POINT;
    let part = &mut fr.parts[points_part].1;
    fr.fixups[item.points].to = add_points(part, own, &added)?;
    let total = u32_of(total)?.to_le_bytes();
    let it = &mut fr.parts[item.part].1;
    put(it, item.at + POINTS_AT, &total)?;
    put(it, item.at + POINTS_AT + U32, &total)?;
    Ok(Some(encode(&fr)?))
}

#[cfg(test)]
#[path = "glow_tests.rs"]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the made-up models fragment, for the shared tables' tests"
)]
pub(crate) mod tests;
