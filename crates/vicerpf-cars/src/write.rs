//! Loose resources and memory blocks: the parts of vicerpf-core 0.16.0's `write.rs` that the files
//! here use (the vendored crates/vicerpf-core is 0.2.1, which has none of them). Unchanged.

use anyhow::{ensure, Result};

fn rd32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Sets the size words of a resource location (`COL_LOC_RSC`, its first 8 bytes) for new contents of
/// `size` bytes, and returns the virtual block's size. u32[0] & 0x7FFFFFF0 = virtual block bytes,
/// u32[1] & ~0xF = physical block bytes. Bit 31 and the low bits take one value per resource type (36
/// types, 1,153,560 resources; u32[1] & 0xF eight values) and stay, as the type does. The contents do
/// not say where the virtual block ends, so a resource with a physical block takes contents of its old
/// length only, unless `virt` says it: then what follows the virtual block is the physical block, of
/// any length, and both sizes are written (a sized resource file, VicePeds' `VRES`). One without a
/// physical block (text tables) takes any length as its virtual block.
pub fn resource_words(rsc: &mut [u8], size: u64, virt: Option<u64>) -> Result<u64> {
    ensure!(rsc.len() >= 8, "a resource location of {} bytes", rsc.len());
    let (w0, w1) = (rd32(rsc, 0), rd32(rsc, 4));
    let phys = (w1 & 0xFFFF_FFF0) as u64;
    let old = (w0 & 0x7FFF_FFF0) as u64 + phys;
    let v = match virt {
        Some(v) => {
            ensure!(v <= size, "a virtual block of {v} bytes in contents of {size}");
            v
        }
        None => {
            ensure!(phys == 0 || size == old, "a resource with a physical block takes contents of its old length ({old} bytes), not {size}: where its virtual block would end is not known");
            size - phys
        }
    };
    let p = size - v;
    ensure!(v % 16 == 0 && v > 0 && v <= 0x7FFF_FFF0, "a resource's virtual block is a multiple of 16 bytes, from 16 to 0x7FFFFFF0, not {v}");
    ensure!(p % 16 == 0 && p <= 0xFFFF_FFF0, "a resource's physical block is a multiple of 16 bytes, up to 0xFFFFFFF0, not {p}");
    rsc[..4].copy_from_slice(&((w0 & 0x8000_000F) | v as u32).to_le_bytes());
    rsc[4..8].copy_from_slice(&((w1 & 0xF) | p as u32).to_le_bytes());
    Ok(v)
}

/// The 16-byte header of a loose streamed resource, from the first 8 bytes of its resource location (see
/// docs/FORMAT.md, "Loose resources"): `RSC8`, a version byte ((u32[0] & 0xF) << 4 | u32[1] & 0xF),
/// 0x1F, two zero bytes, then u32[0] and u32[1]. The game's archives build the same header (0x1428CED60).
pub fn loose_header(rsc: &[u8]) -> [u8; 16] {
    let (w0, w1) = (rd32(rsc, 0), rd32(rsc, 4));
    let mut h = [0u8; 16];
    h[..4].copy_from_slice(b"RSC8");
    h[4] = ((w0 & 0xF) << 4 | (w1 & 0xF)) as u8;
    h[5] = 0x1F;
    h[8..12].copy_from_slice(&w0.to_le_bytes());
    h[12..].copy_from_slice(&w1.to_le_bytes());
    h
}

/// A loose streamed resource: `bytes` (the decoded entry, its virtual block first) under the header of
/// the resource location `rsc` with its size words set for them (`resource_words`).
pub fn loose_resource(rsc: &[u8], bytes: &[u8], virt: Option<u64>) -> Result<Vec<u8>> {
    let mut r = rsc.to_vec();
    resource_words(&mut r, bytes.len() as u64, virt)?;
    Ok([&loose_header(&r)[..], bytes].concat())
}

/// A loose streamed resource read as the game reads it (0x1428C6A60, then 0x142A899F0): the header's
/// magic and a version byte other than 0, then the contents, whose length the size words give. Returns
/// the virtual block's size and the contents.
pub fn read_loose(file: &[u8]) -> Result<(u64, &[u8])> {
    ensure!(file.len() >= 16 && &file[..4] == b"RSC8" && file[4] != 0, "not a loose resource: no RSC8 header");
    let (virt, phys) = ((rd32(file, 8) & 0x7FFF_FFF0) as u64, (rd32(file, 12) & 0xFFFF_FFF0) as u64);
    let body = &file[16..];
    ensure!(body.len() as u64 == virt + phys, "a loose resource whose header says {} bytes, not the {} that follow it", virt + phys, body.len());
    Ok((virt, body))
}

/// Where the memory of a resource block of `len` bytes ends its whole 64 KiB part and the rest begins, when it
/// has both: the two get memory of their own, not one after the other, so nothing may lie across.
fn split(len: usize) -> Option<usize> {
    (len & !0xFFFF != 0 && len & 0xFFFF != 0).then_some(len & !0xFFFF)
}

/// The size to give a virtual block that grew to `len`, `pieces` (start, end) being what was put in after its old
/// end: `len` at a multiple of 16, or padded to a whole 64 KiB, which is one memory block, when it would else take
/// one more than the original (the page map has a slot for each of its blocks) or a piece would lie across two. What
/// was there before never does: its own split stays, or the new one comes after its end. Call it once, at the end
/// of an edit, with all its pieces: only the end is padded, so none of them moves, and what a call for each piece
/// would pad adds up. `orig` is the size before the edit.
pub fn grown(orig: usize, len: usize, pieces: &[(usize, usize)]) -> usize {
    let len = len.next_multiple_of(16);
    let cut = split(len).is_some_and(|s| pieces.iter().any(|p| p.0 < s && s < p.1));
    if cut || split(len).is_some() && split(orig).is_none() {
        return len.next_multiple_of(0x1_0000);
    }
    len
}

/// The first of `parts` (offset in the resource, bytes) that lies across two memory blocks of a resource of
/// `virt` bytes of virtual block and `phys` of physical, and the offset it is cut at. The game reads and writes
/// past the first block's end there: an archetype list cut so stopped it at a write to memory that was not its
/// own (2026-12-21). No part of the game's own PSO resources is.
pub fn cut_part(virt: usize, phys: usize, parts: impl IntoIterator<Item = (usize, usize)>) -> Option<(usize, usize)> {
    let cuts = [split(virt), (virt > 0 && phys > 0).then_some(virt), split(phys).map(|s| virt + s)];
    parts.into_iter().enumerate().find_map(|(i, (at, len))| cuts.iter().flatten().find(|&&c| at < c && c < at + len).map(|&c| (i, c)))
}
