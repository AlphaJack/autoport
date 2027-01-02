//! Name hashes: the low 64 bits of `MurmurHash3_x64_128`, seed 0, over the lowercase name; and
//! Jenkins one-at-a-time of a name as it is, for PSO schema names.
//!
//! And the SHA-256 of bytes, as packs record what they change; and FNV-1a 64, which s21carloader
//! checks stock bytes with.

use sha2::{Digest, Sha256};

// MurmurHash3's constants.
/// `fmix64`'s shift and multipliers.
const FMIX_SHIFT: u32 = 33;
const FMIX_M1: u64 = 0xff51_afd7_ed55_8ccd;
const FMIX_M2: u64 = 0xc4ce_b9fe_1a85_ec53;
/// The block multipliers.
const C1: u64 = 0x87c3_7b91_1142_53d5;
const C2: u64 = 0x4cf5_ad43_2745_937f;
/// The rotations of `k1` and `k2`, and of `h1` and `h2`.
const K1_ROTATE: u32 = 31;
const K2_ROTATE: u32 = 33;
const H1_ROTATE: u32 = 27;
const H2_ROTATE: u32 = 31;
/// What `h1` and `h2` are multiplied by and then added to, per block.
const H_MUL: u64 = 5;
const H1_ADD: u64 = 0x52dc_e729;
const H2_ADD: u64 = 0x3849_5ab5;
/// Bytes of a lane (`k1` or `k2`) and of a block (both).
const LANE: usize = size_of::<u64>();
const BLOCK: usize = 2 * LANE;
const BYTE_BITS: usize = 8;

const fn fmix(mut k: u64) -> u64 {
    k ^= k >> FMIX_SHIFT;
    k = k.wrapping_mul(FMIX_M1);
    k ^= k >> FMIX_SHIFT;
    k = k.wrapping_mul(FMIX_M2);
    k ^ (k >> FMIX_SHIFT)
}

/// `MurmurHash3_x64_128` with seed 0; returns `(h1, h2)`.
#[must_use]
pub fn murmur3_x64_128(data: &[u8]) -> (u64, u64) {
    let (mut h1, mut h2) = (0u64, 0u64);
    let blocks = data.len() / BLOCK;
    for i in 0..blocks {
        let b = &data[i * BLOCK..i * BLOCK + BLOCK];
        let mut k1 = u64::from_le_bytes(b[..LANE].try_into().unwrap_or_default());
        let mut k2 = u64::from_le_bytes(b[LANE..].try_into().unwrap_or_default());
        k1 = k1.wrapping_mul(C1).rotate_left(K1_ROTATE).wrapping_mul(C2);
        h1 ^= k1;
        h1 = h1
            .rotate_left(H1_ROTATE)
            .wrapping_add(h2)
            .wrapping_mul(H_MUL)
            .wrapping_add(H1_ADD);
        k2 = k2.wrapping_mul(C2).rotate_left(K2_ROTATE).wrapping_mul(C1);
        h2 ^= k2;
        h2 = h2
            .rotate_left(H2_ROTATE)
            .wrapping_add(h1)
            .wrapping_mul(H_MUL)
            .wrapping_add(H2_ADD);
    }
    let tail = &data[blocks * BLOCK..];
    let (mut k1, mut k2) = (0u64, 0u64);
    for (i, &byte) in tail.iter().enumerate() {
        if i < LANE {
            k1 |= u64::from(byte) << (BYTE_BITS * i);
        } else {
            k2 |= u64::from(byte) << (BYTE_BITS * (i - LANE));
        }
    }
    if tail.len() > LANE {
        h2 ^= k2.wrapping_mul(C2).rotate_left(K2_ROTATE).wrapping_mul(C1);
    }
    if !tail.is_empty() {
        h1 ^= k1.wrapping_mul(C1).rotate_left(K1_ROTATE).wrapping_mul(C2);
    }
    let len = data.len() as u64;
    h1 ^= len;
    h2 ^= len;
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    h1 = fmix(h1);
    h2 = fmix(h2);
    h1 = h1.wrapping_add(h2);
    h2 = h2.wrapping_add(h1);
    (h1, h2)
}

/// The SHA-256 of `b`.
#[must_use]
pub fn sha256(b: &[u8]) -> [u8; 32] {
    Sha256::digest(b).into()
}

/// FNV-1a 64 offset basis and prime (s21build `main.rs` `fnv`).
const FNV_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x100_0000_01b3;

/// FNV-1a 64 of `b`, which `S21DIFF1` and `S21PTCH1` check stock bytes with.
#[must_use]
pub fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(FNV_BASIS, |h, x| {
        (h ^ u64::from(*x)).wrapping_mul(FNV_PRIME)
    })
}

/// The game's 64-bit key of a name.
#[must_use]
pub fn name_hash(name: &str) -> u64 {
    murmur3_x64_128(name.to_lowercase().as_bytes()).0
}

/// Jenkins one-at-a-time's shifts: per byte, then at the end.
const OAAT_BYTE: (u32, u32) = (10, 6);
const OAAT_END: (u32, u32, u32) = (3, 11, 15);

/// Jenkins one-at-a-time of `name` as it is: PSO schema names (fields, enum entries) keep their
/// case (`vicerpf_core::hash::joaat` lowercases).
#[must_use]
pub fn joaat_exact(name: &str) -> u32 {
    let mut h: u32 = 0;
    for c in name.bytes() {
        h = h.wrapping_add(u32::from(c));
        h = h.wrapping_add(h << OAAT_BYTE.0);
        h ^= h >> OAAT_BYTE.1;
    }
    h = h.wrapping_add(h << OAAT_END.0);
    h ^= h >> OAAT_END.1;
    h.wrapping_add(h << OAAT_END.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_names() {
        for (name, want) in [
            ("bcps", 0x0dec_acb3_57e7_1352u64),
            ("bcps_hi", 0x558d_1cbc_5710_b95a),
            ("bcps_mid", 0xbeed_2ceb_554f_ecd8),
            ("vitello", 0xb6d4_dcd1_e5ac_cbe0),
            ("vitello_hi", 0xcc78_2a60_9698_6729),
            ("vitello_mid", 0x8a95_2142_3a19_b516),
            // s21carloader's README lists these Menyoo codes.
            ("golfgti", 0xfdd5_73ab_679c_0cc6),
            ("deltas4", 0x1f9a_1171_5763_c3ba),
            ("205evo2", 0xc096_617f_4aa2_7449),
        ] {
            assert_eq!(name_hash(name), want, "{name}");
        }
        assert_eq!(name_hash("VITELLO"), name_hash("vitello"));
    }

    #[test]
    fn fnv_of_nothing_is_its_basis() {
        assert_eq!(fnv(b""), FNV_BASIS);
    }

    #[test]
    fn exact_keeps_the_case() {
        for name in ["donor1/vehicleinfostr", "x"] {
            assert_eq!(joaat_exact(name), vicerpf_core::hash::joaat(name));
        }
        assert_ne!(joaat_exact("Donor1"), vicerpf_core::hash::joaat("Donor1"));
    }
}
