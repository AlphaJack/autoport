//! One of the car's three models under the new name, as s21build grafts it: the sections without
//! the `RSC8` head, and how many bytes are virtual. Ported from LCK Car Maker (`Model` in
//! `CarCore.cs`, GPL-3.0).

use super::Refused;
use crate::rsc8::Loose;
use autoport_ir::ir::Renaming;
use autoport_ir::le::{u16_at, u32_at, u64_at};

/// Where the virtual and the physical section are mapped.
const VIRTUAL: u64 = 0x5000_0000;
const PHYSICAL: i64 = 0x6000_0000;
/// The name ends the model carries.
const ENDS: [&str; 2] = ["\0", ".#ft\0"];
/// A name not after a zero byte starts on a 16-byte line, or something points at it.
const LINE: usize = 16;
const WORD: usize = 8;
/// The drawable's pointer; in it the first detail level, the switch distance, the bones.
const DRAWABLE: usize = 0x18;
const DRAWABLE_SPAN: u64 = 0x80;
const FIRST_LEVEL: usize = 0x50;
const DISTANCE: usize = 0x70;
/// The distance the close-up and the middle model hand over at, in the game's cars.
const HI: (&str, f32) = ("_hi", 15.0);
const MID: (&str, f32) = ("_mid", 30.0);
/// Converted models state "never" (9998); a stock distance is under 1000.
const NEVER: (f32, f32) = (9000.0, 10_000.0);
const SANE: f32 = 1000.0;
/// The bones: their pointer in the drawable, their count in the skeleton.
const BONES: usize = 24;
const BONE_COUNT: usize = 108;
/// A section's bone list: one bit a bone.
const MASK: usize = 144;
const BITS: usize = 8;
/// The drawable's detail levels: four pointers; each a list of models (count at +8).
const LEVELS: usize = 80;
const LEVEL_COUNT: usize = 4;
const LEVEL_SPAN: usize = 10;
const LIST_COUNT: usize = 8;
/// A model: its geometry table at +8, its section count at +16, its bone lists at +40; the kind
/// byte at +49 (0x30: lists kept this way).
const MODEL_SPAN: usize = 64;
const TABLE: usize = 8;
const SECTIONS: usize = 16;
const MASKS: usize = 40;
const KIND: usize = 49;
const LISTED: u8 = 0x30;
/// A geometry's vertex buffer at +8; the buffer's data at +24 and declaration at +64; in the
/// declaration the bone index offset at +80, the index width at +228, the count at +312 (>> 10).
const BUFFER: usize = 8;
const DATA: usize = 24;
const DECLARATION: usize = 64;
const DECLARATION_SPAN: usize = 320;
const INDEX_AT: usize = 80;
const INDEX_WIDTH: usize = 228;
const POINTS: usize = 312;
const POINT_SHIFT: u32 = 10;
/// Index widths: one bone a point (1, 2) or four (4, 8); one or two bytes each.
const WIDTHS: [usize; 4] = [1, 2, 4, 8];
const FOUR_BYTES: usize = 4;

#[derive(Debug, Clone)]
pub struct Model {
    /// The virtual then the physical section.
    pub bytes: Vec<u8>,
    pub virt: usize,
}

/// A section of a model's level 0: where the model's geometry table and bone masks are, which
/// section it is, and how many bones the drawable has.
#[derive(Clone, Copy)]
struct Section {
    table: usize,
    mask: usize,
    index: usize,
    bones: usize,
}

impl Model {
    /// The sections of a loose `.zft` (`RSC8` head).
    ///
    /// # Errors
    /// No `RSC8` head, or sizes that are not the file's.
    pub fn loose(file: &[u8]) -> Result<Self, Refused> {
        let l = Loose::read(file).map_err(|e| Refused::Loose(e.into()))?;
        let virt = l.virtual_section.len();
        let mut bytes = l.virtual_section;
        bytes.extend_from_slice(&l.physical);
        if virt == 0 {
            return Err(Refused::NoVirtual);
        }
        Ok(Self { bytes, virt })
    }

    /// Whether a pointer in the virtual section points at `at`.
    fn pointed(&self, at: usize) -> bool {
        let to = VIRTUAL + at as u64;
        self.bytes[..self.virt]
            .as_chunks::<WORD>()
            .0
            .iter()
            .any(|w| u64::from_le_bytes(*w) == to)
    }

    /// The model renamed from the donor's name to the new car's (no longer), the distance and
    /// bone lists set.
    ///
    /// # Errors
    /// The model does not carry the name, or is not laid out as expected.
    pub fn renamed(&self, car: Renaming<'_>, suffix: &str) -> Result<Vec<u8>, Refused> {
        let Renaming {
            donor: from,
            name: to,
        } = car;
        let mut d = self.bytes.clone();
        let mut hits = 0;
        for end in ENDS {
            let a = format!("{from}{suffix}{end}").into_bytes();
            let b = format!("{to}{suffix}{end}").into_bytes();
            let mut i = 1;
            while i + a.len() <= self.virt {
                let loose = d[i - 1] != 0;
                if d[i] != a[0] || (loose && !i.is_multiple_of(LINE)) || d[i..i + a.len()] != a[..]
                {
                    i += 1;
                    continue;
                }
                if loose && !self.pointed(i) {
                    i += 1;
                    continue;
                }
                d[i..i + a.len()].fill(0);
                d[i..i + b.len()].copy_from_slice(&b);
                hits += 1;
                i += a.len();
            }
        }
        if hits < ENDS.len() {
            return Err(Refused::ModelName(format!("{from}{suffix}")));
        }
        self.distance(&mut d, suffix)?;
        self.listed(&mut d);
        Ok(d)
    }

    /// The distance the next model takes over at, where the model states "never".
    fn distance(&self, d: &mut [u8], suffix: &str) -> Result<(), Refused> {
        let far = match suffix {
            s if s == HI.0 => HI.1,
            s if s == MID.0 => MID.1,
            _ => return Ok(()),
        };
        let unlaid = || Refused::ModelUnlaid;
        let q = u64_at(d, DRAWABLE)?;
        let draw = q
            .checked_sub(VIRTUAL)
            .filter(|o| o + DRAWABLE_SPAN <= self.virt as u64)
            .map(usize::try_from)
            .and_then(Result::ok)
            .ok_or_else(unlaid)?;
        if u64_at(d, draw + FIRST_LEVEL)? == 0 {
            return Err(Refused::NoDetail);
        }
        let now = f32::from_bits(u32_at(d, draw + DISTANCE)?);
        if now > NEVER.0 && now < NEVER.1 {
            d[draw + DISTANCE..draw + DISTANCE + size_of::<f32>()]
                .copy_from_slice(&far.to_le_bytes());
        } else if !(now > 0.0 && now < SANE) {
            return Err(Refused::Distance);
        }
        Ok(())
    }

    /// Where the virtual pointer at `o` points, if inside the virtual section.
    fn ptr(&self, d: &[u8], o: usize) -> Option<usize> {
        if o + WORD > self.virt {
            return None;
        }
        u64_at(d, o)
            .ok()?
            .checked_sub(VIRTUAL)
            .map(usize::try_from)
            .and_then(Result::ok)
            .filter(|v| *v < self.virt)
    }

    /// Every section lists the bones it moves with; converted models keep the donor's lists.
    /// Adds the bones each section's points hang on, takes none away; returns how many it added.
    fn listed(&self, d: &mut [u8]) -> usize {
        let mut added = 0;
        let Some(draw) = self.ptr(d, DRAWABLE) else {
            return 0;
        };
        let Some(bones) = self
            .ptr(d, draw + BONES)
            .filter(|b| b + BONE_COUNT + size_of::<u16>() <= self.virt)
        else {
            return 0;
        };
        let count = usize::from(u16_at(d, bones + BONE_COUNT).unwrap_or(0));
        if count == 0 || count > MASK * BITS {
            return 0;
        }
        for l in 0..LEVEL_COUNT {
            let Some(level) = self
                .ptr(d, draw + LEVELS + WORD * l)
                .filter(|v| v + LEVEL_SPAN <= self.virt)
            else {
                continue;
            };
            let Some(models) = self.ptr(d, level) else {
                continue;
            };
            let n = usize::from(u16_at(d, level + LIST_COUNT).unwrap_or(0));
            for i in 0..n {
                let Some(m) = self
                    .ptr(d, models + WORD * i)
                    .filter(|m| m + MODEL_SPAN <= self.virt)
                else {
                    continue;
                };
                if d[m + KIND] & LISTED != LISTED {
                    continue;
                }
                let (Some(table), Some(mask)) = (self.ptr(d, m + TABLE), self.ptr(d, m + MASKS))
                else {
                    continue;
                };
                let sections = usize::from(u16_at(d, m + SECTIONS).unwrap_or(0));
                if mask + MASK * sections > self.virt {
                    continue;
                }
                for s in 0..sections {
                    added += self.section(
                        d,
                        Section {
                            table,
                            mask,
                            index: s,
                            bones: count,
                        },
                    );
                }
            }
        }
        added
    }

    /// The bones section `at`'s points hang on, added to its list.
    fn section(&self, d: &mut [u8], at: Section) -> usize {
        let Section {
            table,
            mask,
            index: s,
            bones: count,
        } = at;
        let decl = self
            .ptr(d, table + WORD * s)
            .and_then(|geo| self.ptr(d, geo + BUFFER))
            .and_then(|buf| self.ptr(d, buf + DECLARATION).map(|decl| (buf, decl)))
            .filter(|(_, decl)| decl + DECLARATION_SPAN <= self.virt);
        let Some((buf, decl)) = decl else { return 0 };
        let width = usize::from(d[decl + INDEX_WIDTH]);
        if !WIDTHS.contains(&width) {
            return 0;
        }
        let (Ok(points), Ok(data), Ok(index)) = (
            u64_at(d, decl + POINTS),
            u64_at(d, buf + DATA),
            u32_at(d, decl + INDEX_AT),
        ) else {
            return 0;
        };
        let virt = i64::try_from(self.virt).unwrap_or(i64::MAX);
        #[expect(
            clippy::cast_possible_wrap,
            reason = "LCK Car Maker's signed sum, checked below"
        )]
        let at = (data as i64)
            .wrapping_sub(PHYSICAL)
            .wrapping_add(virt)
            .wrapping_add(i64::from(index));
        let points = points >> POINT_SHIFT;
        let end = points
            .checked_mul(width as u64)
            .and_then(|n| u64::try_from(at).ok().map(|a| a.checked_add(n)));
        let (Ok(at), Some(Some(end))) = (usize::try_from(at), end) else {
            return 0;
        };
        if at < self.virt || end > d.len() as u64 {
            return 0;
        }
        let end = usize::try_from(end).unwrap_or(usize::MAX);
        let size = if width == 1 || width == FOUR_BYTES {
            1
        } else {
            size_of::<u16>()
        };
        let mut used = vec![false; count];
        for k in (at..end).step_by(size) {
            let b = if size == 1 {
                usize::from(d[k])
            } else {
                usize::from(u16_at(d, k).unwrap_or(u16::MAX))
            };
            match used.get_mut(b) {
                Some(u) => *u = true,
                None => return 0,
            }
        }
        let mut added = 0;
        for (b, _) in used.iter().enumerate().filter(|(_, u)| **u) {
            let byte = mask + MASK * s + b / BITS;
            let bit = 1 << (b % BITS);
            if d[byte] & bit == 0 {
                d[byte] |= bit;
                added += 1;
            }
        }
        added
    }
}
