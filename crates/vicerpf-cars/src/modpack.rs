//! `sized` and `resource_file` of vicerpf's modpack.rs (`sized` from vicerpf ffb9495, after 0.16.0).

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
