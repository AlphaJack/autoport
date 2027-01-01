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

use super::bytes::{
    Error as Bytes, R, U32, U64, put, rdn, span, u16_at, u32_at, u32_of, u64_at, us,
};
use crate::ir::glow::{Bar, Glow};
use crate::ir::s21::Append;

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

/// A word past the fragment's end, as the fragment's reader says it.
impl From<crate::le::Short> for Refused {
    fn from(e: crate::le::Short) -> Self {
        Self::Fragment(e.into())
    }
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
fn find_item(fr: &Append, model: u64) -> Option<Item> {
    let fixup = |(block, at): (u32, usize)| {
        (fr.fixes.iter()).position(|x| x.from.block == block && us(x.from.at).ok() == Some(at))
    };
    fr.parts.iter().enumerate().find_map(|(part, p)| {
        let (block, b) = (&p.block, &p.bytes);
        (0..b.len().saturating_sub(ITEM - 1))
            .step_by(U64)
            .find_map(|at| {
                if u64_at(b, at + ITEM_MODEL).ok()? != model {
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
fn target(fr: &Append, fixup: usize) -> R<(usize, usize)> {
    let x = fr.fixes.get(fixup).ok_or(Bytes::List("no such fix-up"))?;
    let part = (fr.parts.iter())
        .position(|p| p.block == x.to.block)
        .ok_or(Bytes::List("a fix-up to a block not given"))?;
    Ok((part, us(x.to.at)?))
}

/// Each bar's lamp's slot in `groups` (the item's lamp groups) set to its range after the
/// item's `count` points.
fn set_bars(groups: &mut [u8], bars: &[Bar], count: usize) -> Result<(), Refused> {
    for bar in bars {
        let slot = (0..groups.len() / GROUP)
            .flat_map(|g| (0..SLOTS).map(move |s| (g * GROUP, s)))
            .find(|&(g, s)| {
                groups[g + s] < FREE
                    && u32_at(groups, g + SLOTS + s * SLOT).is_ok_and(|c| c == bar.lamp)
            })
            .map(|(g, s)| g + SLOTS + s * SLOT + SLOT_RANGE)
            .ok_or(Refused::NoSlot(bar.lamp))?;
        let first = u16_at(groups, slot)?;
        let n = u16_at(groups, slot + size_of::<u16>())?;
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

/// `fragment` (an `S21PSIN1` append to the models list) with `glow` in its model item;
/// `None` when it has no item of `glow`'s model.
///
/// # Errors
/// The item's references do not read, or Valet would refuse the item or a bar (see the module).
pub fn apply(fragment: &Append, glow: &Glow) -> Result<Option<Append>, Refused> {
    let Some(item) = find_item(fragment, glow.model) else {
        return Ok(None);
    };
    let mut fr = fragment.clone();
    let it = &fr.parts[item.part].bytes;
    let count = u32_at(it, item.at + POINTS_AT)?;
    let capacity = u32_at(it, item.at + POINTS_AT + U32)?;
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
    let mut table = span(&fr.parts[groups_part].bytes, table)?.to_vec();
    set_bars(&mut table, &glow.bars, count)?;
    put(&mut fr.parts[groups_part].bytes, groups_at, &table)?;
    let added: Vec<u8> = glow
        .points
        .iter()
        .flatten()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let (points_part, points_at) = target(&fr, item.points)?;
    let own = points_at..points_at + count * POINT;
    let part = &mut fr.parts[points_part].bytes;
    let to = add_points(part, own, &added)?;
    fr.fixes[item.points].to.at = u32_of(to)?;
    let total = u32_of(total)?.to_le_bytes();
    let it = &mut fr.parts[item.part].bytes;
    put(it, item.at + POINTS_AT, &total)?;
    put(it, item.at + POINTS_AT + U32, &total)?;
    Ok(Some(fr))
}

#[cfg(test)]
#[path = "glow_tests.rs"]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the made-up models fragment, for the shared tables' tests"
)]
pub(crate) mod tests;
