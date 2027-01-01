//! `sized` and `resource_file` of vicerpf's modpack.rs (`sized` from vicerpf ffb9495, after 0.16.0), and
//! `virt_of` and part of `cut` from vicerpf d7a5132 (0.19.0).

use anyhow::{Context, Result};

use crate::write;

/// A sized resource file (VicePeds' `VRES`): `VRES`, u32 1, u32 virtual block bytes, u32 physical block
/// bytes, then the two blocks. A whole resource does not say where its virtual block ends, so a raw file
/// of one keeps the entry's physical length; this one says it, so both blocks may have another length
/// (a model written anew). Gives the virtual size and the blocks, when the header and the length agree.
pub fn sized(bytes: &[u8]) -> Option<(u64, &[u8])> {
    let word = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as u64;
    if bytes.len() < 16 || &bytes[..4] != b"VRES" || word(4) != 1 {
        return None;
    }
    (16 + word(8) + word(12) == bytes.len() as u64).then(|| (word(8), &bytes[16..]))
}

/// A file that says where a resource's virtual block ends: a sized resource file (VRES) or a loose resource
/// (RSC8, as `cat --loose` writes it). Gives that size and the blocks; any other file comes back as it is.
pub fn resource_file(bytes: Vec<u8>) -> (Option<u64>, Vec<u8>) {
    if let Some((v, body)) = sized(&bytes) {
        return (Some(v), body.to_vec());
    }
    match write::read_loose(&bytes) {
        Ok((v, body)) => (Some(v), body.to_vec()),
        Err(_) => (None, bytes),
    }
}

/// The virtual block's size in `len` bytes given as the whole contents of `e`: the physical block keeps
/// its length, so the rest is virtual. 0 for an entry without one.
pub fn virt_of(e: &vicerpf_core::rpf::Entry, len: usize) -> Result<u64> {
    if e.virt == 0 {
        return Ok(0);
    }
    let phys = e.size.saturating_sub(e.virt);
    (len as u64).checked_sub(phys).filter(|&v| v > 0).with_context(|| format!("the whole file is {len} bytes, too short for this resource: its physical block alone is {phys}"))
}

/// Why the game would crash on `d`, which reads here: a part of it across two of the game's memory blocks.
/// Autoport: only the regions of PSO data (`ext` is the resource type's extension letters after the
/// platform's, as `pf.ext` takes them); the sequences of clips, the textures of a dictionary and the
/// vertices and meshlets of a model are read by vicerpf files not copied here (clip.rs, texture.rs,
/// model.rs), so for those types this says so instead.
pub fn cut(d: &[u8], ext: &str, virt: u64) -> Option<String> {
    let v = virt as usize;
    if ["cd", "ad"].contains(&ext) || virt > 0 && ["td", "vert", "dr", "dd", "ft"].contains(&ext) {
        return Some(format!("its parts are not checked here (a .z{ext} resource): whether one lies across two of the game's memory blocks is not known"));
    }
    crate::pso::resource::cut_region(d, v)
}
