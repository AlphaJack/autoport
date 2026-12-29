//! Where a fragment's geometry keeps its buffers: the pointer walk `or-io`'s geometry writer takes
//! (`write/geometry/mod.rs`, `locate`), which it does not make public.

use or_io::gta6::headerless::GeometryAt;

/// A pointer word's tag nibble (bits 28 to 31) for each section, and the offset bits.
const VIRTUAL: u64 = 5;
const PHYSICAL: u64 = 6;
const TAG_SHIFT: u32 = 28;
const OFFSET: u64 = 0x0FFF_FFFF;
const WORD: usize = 8;
/// A buffer's count word, which counts 4-byte words.
pub const COUNT: usize = 4;
/// The per-geometry table's pointer in the drawable, its level slots, the counts' offsets, and
/// a geometry's bytes in row 0.
const TABLE: usize = 0xB0;
const LEVEL_SLOTS: usize = 4;
const MODEL_COUNT: usize = 0x08;
const GEOMETRY_COUNT: usize = 0x10;
const ROW0_BYTES: usize = 16;
const DRAWABLE: usize = 0x18;
const LEVELS: usize = 0x50;
const GEOMETRIES: usize = 0x08;
const VERTEX_BUFFER: usize = 0x08;
const MESHLET_RECORD: usize = 0x40;
pub const BUFFER_WORDS: usize = 0x08;
const BUFFER_DATA: usize = 0x18;
/// The meshlet record's counts word.
pub const RECORD_COUNTS: usize = 0x0C;

/// One geometry's places: its meshlet record in the virtual section, and its vertex and index
/// data in the physical section as (start, bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Places {
    pub record: usize,
    /// The index buffer object, whose word at +0x08 counts its data's 4-byte words.
    pub index_buffer: usize,
    pub vertex_data: (usize, usize),
    pub index_data: (usize, usize),
}

fn word(v: &[u8], at: usize) -> Option<u64> {
    let bytes = v.get(at..at + WORD)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

fn to(v: &[u8], at: usize, tag: u64) -> Option<usize> {
    let w = word(v, at)?;
    if w >> u32::BITS != 0 || w >> TAG_SHIFT != tag {
        return None;
    }
    usize::try_from(w & OFFSET).ok()
}

fn data(v: &[u8], buffer: usize) -> Option<(usize, usize)> {
    let count = v.get(buffer + BUFFER_WORDS..buffer + BUFFER_WORDS + COUNT)?;
    let words = usize::try_from(u32::from_le_bytes(count.try_into().ok()?)).ok()?;
    let start = to(v, buffer + BUFFER_DATA, PHYSICAL)?;
    Some((start, COUNT * words))
}

/// Where the fragment's drawable starts in its virtual section `v`.
#[must_use]
pub fn drawable(v: &[u8]) -> Option<usize> {
    to(v, DRAWABLE, VIRTUAL)
}

/// A model of the drawable: its level of detail, and its place in that level's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelOf {
    pub level: usize,
    pub model: usize,
}

/// Where model `of` starts, and how many geometries it has.
#[must_use]
pub fn model(v: &[u8], of: ModelOf) -> Option<(usize, usize)> {
    let root = drawable(v)?;
    let level = to(v, root + LEVELS + WORD * of.level, VIRTUAL)?;
    let models = to(v, level, VIRTUAL)?;
    let at = to(v, models + WORD * of.model, VIRTUAL)?;
    Some((at, usize::from(half(v, at + GEOMETRY_COUNT)?)))
}

/// Where the virtual pointer at `at` points.
#[must_use]
pub fn pointee(v: &[u8], at: usize) -> Option<usize> {
    to(v, at, VIRTUAL)
}

/// The places of geometry `at` of the fragment whose virtual section is `v`.
#[must_use]
pub fn places(v: &[u8], at: GeometryAt) -> Option<Places> {
    let drawable = to(v, DRAWABLE, VIRTUAL)?;
    let level = to(v, drawable + LEVELS + WORD * at.level, VIRTUAL)?;
    let models = to(v, level, VIRTUAL)?;
    let model = to(v, models + WORD * at.model, VIRTUAL)?;
    let geometries = to(v, model + GEOMETRIES, VIRTUAL)?;
    let geometry = to(v, geometries + WORD * at.geometry, VIRTUAL)?;
    let vertex_buffer = to(v, geometry + VERTEX_BUFFER, VIRTUAL)?;
    let record = to(v, geometry + MESHLET_RECORD, VIRTUAL)?;
    let index_buffer = to(v, record, VIRTUAL)?;
    let vertex_data = data(v, vertex_buffer)?;
    let index_data = data(v, index_buffer)?;
    Some(Places {
        record,
        index_buffer,
        vertex_data,
        index_data,
    })
}

/// Where geometry `at`'s four row 0 words lie; `None` where the drawable has no table.
///
/// The words are the texel densities of texture coordinates 28 to 31, as `f32`: row 0's array
/// plus 16 bytes for each geometry before it in level order.
#[must_use]
pub fn row0(v: &[u8], at: GeometryAt) -> Option<usize> {
    let drawable = to(v, DRAWABLE, VIRTUAL)?;
    let table = to(v, drawable + TABLE, VIRTUAL)?;
    let mut place = None;
    let mut before = 0;
    for level in 0..LEVEL_SLOTS {
        let Some(l) = to(v, drawable + LEVELS + WORD * level, VIRTUAL) else {
            continue;
        };
        let count = usize::from(half(v, l + MODEL_COUNT)?);
        if count == 0 {
            continue;
        }
        let list = to(v, l, VIRTUAL)?;
        for m in 0..count {
            let model = to(v, list + WORD * m, VIRTUAL)?;
            let n = usize::from(half(v, model + GEOMETRY_COUNT)?);
            if (level, m) == (at.level, at.model) && at.geometry < n {
                place = Some(before + at.geometry);
            }
            before += n;
        }
    }
    let row = to(v, table, VIRTUAL)?;
    Some(row + ROW0_BYTES * place?)
}

fn half(v: &[u8], at: usize) -> Option<u16> {
    let bytes = v.get(at..at + 2)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(v: &mut [u8], at: usize, w: u64) {
        v[at..at + WORD].copy_from_slice(&w.to_le_bytes());
    }

    #[test]
    fn walks_to_a_geometry() {
        let mut v = vec![0u8; 0x400];
        let ptr = |at: usize| 0x5000_0000 | at as u64;
        put(&mut v, DRAWABLE, ptr(0x100));
        put(&mut v, 0x100 + LEVELS, ptr(0x180));
        put(&mut v, 0x180, ptr(0x190));
        put(&mut v, 0x190, ptr(0x1A0));
        put(&mut v, 0x1A0 + GEOMETRIES, ptr(0x1C0));
        put(&mut v, 0x1C0, ptr(0x200));
        put(&mut v, 0x200 + VERTEX_BUFFER, ptr(0x280));
        put(&mut v, 0x200 + MESHLET_RECORD, ptr(0x300));
        put(&mut v, 0x300, ptr(0x340));
        put(&mut v, 0x280 + BUFFER_WORDS, 10);
        put(&mut v, 0x280 + BUFFER_DATA, 0x6000_0040);
        put(&mut v, 0x340 + BUFFER_WORDS, 3);
        put(&mut v, 0x340 + BUFFER_DATA, 0x6000_0100);
        let at = GeometryAt {
            level: 0,
            model: 0,
            geometry: 0,
        };
        assert_eq!(
            places(&v, at),
            Some(Places {
                record: 0x300,
                index_buffer: 0x340,
                vertex_data: (0x40, 40),
                index_data: (0x100, 12)
            })
        );
    }
}
