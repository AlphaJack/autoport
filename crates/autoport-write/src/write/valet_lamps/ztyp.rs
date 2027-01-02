//! A car's preset file: the game's presets file with one archetype listed, copied from a preset
//! under the car's own name, whose light extension has the car's groups. New rows and groups go at
//! the end of their pools, which move to the end of the file (VISE `map_types.py` `_grow_block`):
//! references into a pool name it by number, so the old ones stay right.

use super::layout::{
    ARCHETYPES, GROUP, GROUP_KEY, GROUP_ROWS, GUID, ID, INSTANCES, LIGHT, NAME, NAME64, Source,
    archetype, group, light_extension, put, root, set,
};
use super::pso::{
    self, ARRAY_CAPACITY, ARRAY_REF, DIR_ENTRY, DIR_POINTER, DIR_SIZE, KEPT_PAGES_AT,
    LIST_CAPACITY, LIST_COUNT, Pooled, Pso,
};
use super::{Error, R};
use vicerpf_core::hash::joaat;

use autoport_ir::hash::name_hash;
use autoport_ir::ir::lamps::Lamp;

/// Where a structure starts: a multiple of this.
const ALIGN: usize = 16;
/// The game's memory blocks of a resource: a file of whole ones has no part across two.
const BLOCK: usize = 0x1_0000;
/// What the archetype's ids are made from, with its name after it.
const ID_OF: &str = "autoport-addon:";

/// A group of the car's preset: its key, the preset group it is copied from, and the lamp whose
/// values its rows take.
#[derive(Debug, Clone, Copy)]
pub(super) struct Group {
    pub(super) key: u32,
    pub(super) source: Source,
    pub(super) lamp: Lamp,
}

/// The car's preset: its name, the preset it is copied from, its groups, and the haze scale.
#[derive(Debug)]
pub(super) struct Preset<'a> {
    pub(super) name: &'a str,
    pub(super) template: u64,
    pub(super) groups: &'a [Group],
    pub(super) haze: f32,
}

/// The last pool of `tag`: its index.
fn last_pool(p: &Pso<'_>, tag: u32, what: &'static str) -> R<usize> {
    p.pools
        .iter()
        .rposition(|pool| pool.tag == tag)
        .ok_or(Error::NoPool(what))
}

/// An array: how many rows, and where the first is.
#[derive(Debug, Clone, Copy)]
struct Array {
    count: usize,
    first: Pooled,
}

/// Puts `array` (`{count, count, ref}`) at `at`.
fn put_array(b: &mut [u8], at: usize, array: Array) -> R<()> {
    let n = u32::try_from(array.count).map_err(|_| Error::TooLarge)?;
    put(b, at, n.to_le_bytes())?;
    put(b, at + ARRAY_CAPACITY, n.to_le_bytes())?;
    let reference = pso::reference(array.first)?;
    put(b, at + ARRAY_REF, reference.to_le_bytes())?;
    Ok(())
}

/// Moves pool `index` of `p` to the end of `out` with `extra` after its own bytes.
fn grow(out: &mut Vec<u8>, p: &Pso<'_>, index: usize, extra: &[u8]) -> R<()> {
    let pool = p.pools[index];
    out.resize(out.len().next_multiple_of(ALIGN), 0);
    let at = out.len();
    out.extend_from_within(pool.at..pool.at + pool.size);
    out.extend_from_slice(extra);
    let entry = p.directory + DIR_ENTRY * index;
    let size = u32::try_from(pool.size + extra.len()).map_err(|_| Error::TooLarge)?;
    put(out, entry + DIR_SIZE, size.to_le_bytes())?;
    let pointer = pso::pointer(at)?;
    put(out, entry + DIR_POINTER, pointer.to_le_bytes())?;
    Ok(())
}

/// The new light rows and group records of `preset`, the rows to go after those of pool
/// `rows_pool` (by index).
fn added(p: &Pso<'_>, preset: &Preset<'_>, rows_pool: usize) -> R<(Vec<u8>, Vec<u8>)> {
    let base = p.pools[rows_pool].size;
    let (mut rows, mut groups) = (Vec::new(), Vec::new());
    for g in preset.groups {
        let (record, from) = group(p, g.source)?;
        let first = Pooled {
            index: rows_pool,
            offset: base + rows.len(),
        };
        for &r in &from {
            let mut row = p.b.0[r..r + LIGHT.size].to_vec();
            set(&mut row, &g.lamp, preset.haze)?;
            rows.extend(row);
        }
        let mut rec = p.b.0[record..record + GROUP.size].to_vec();
        put(&mut rec, GROUP_KEY, g.key.to_le_bytes())?;
        let array = Array {
            count: from.len(),
            first,
        };
        put_array(&mut rec, GROUP_ROWS, array)?;
        groups.extend(rec);
    }
    Ok((rows, groups))
}

/// The car's preset file of `preset`, made from the game's presets file `p`, decoded.
pub(super) fn write(p: &Pso<'_>, preset: &Preset<'_>) -> R<Vec<u8>> {
    let (r, at) = archetype(p, preset.template)?;
    let lights = light_extension(p, at, preset.template)?;
    let rows_pool = last_pool(p, LIGHT.tag, LIGHT.what)?;
    let groups_pool = last_pool(p, GROUP.tag, GROUP.what)?;
    let (rows, groups) = added(p, preset, rows_pool)?;
    let mut out = p.b.0.to_vec();
    let array = Array {
        count: preset.groups.len(),
        first: Pooled {
            index: groups_pool,
            offset: p.pools[groups_pool].size,
        },
    };
    put_array(&mut out, lights + INSTANCES, array)?;
    let id = name_hash(&format!("{ID_OF}{}", preset.name));
    put(&mut out, at + NAME64, name_hash(preset.name).to_le_bytes())?;
    put(&mut out, at + NAME, joaat(preset.name).to_le_bytes())?;
    put(&mut out, at + GUID, id.to_le_bytes())?;
    put(&mut out, at + ID, id.to_le_bytes())?;
    // the root's list: this archetype alone (VISE `map_types.py` `make`)
    let list = root(p)? + ARCHETYPES;
    let first = p.b.u64(list)?;
    let (_, slot) = p.at(first, pso::T_REF, size_of::<u64>())?;
    put(&mut out, slot, r.to_le_bytes())?;
    put(&mut out, list + LIST_COUNT, 1u16.to_le_bytes())?;
    put(&mut out, list + LIST_CAPACITY, 1u16.to_le_bytes())?;
    // the game keeps all of it: the moved pools are past the size it would keep
    put(&mut out, KEPT_PAGES_AT, 0u16.to_le_bytes())?;
    grow(&mut out, p, rows_pool, &rows)?;
    grow(&mut out, p, groups_pool, &groups)?;
    out.resize(out.len().next_multiple_of(BLOCK), 0);
    Ok(out)
}
