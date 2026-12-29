//! Autoport: PSIN's fixed-size reads, its 16-byte schema member and its CHKS checksum, which `pso.rs`, `resource.rs`
//! and the test fixtures share (upstream: in `pso.rs`).

use super::Member;
use anyhow::{Context, Result};

pub(super) fn rd<const N: usize>(d: &[u8], o: usize) -> Result<[u8; N]> {
    Ok(d.get(o..o + N).context("PSIN: read past the end")?.try_into().unwrap())
}

/// A schema member of 16 bytes (`LSCH`, and a resource's schemas).
pub(super) fn member(b: &[u8], q: usize) -> Result<Member> {
    Ok(Member {
        name: u32::from_le_bytes(rd(b, q)?),
        off: u32::from_le_bytes(rd(b, q + 4)?),
        ty: *b.get(q + 8).context("PSIN: read past the end")?,
        refi: u16::from_le_bytes(rd(b, q + 10)?),
        extra: u32::from_le_bytes(rd(b, q + 12)?),
    })
}

/// Rewrites the CHKS section: { u32 BE file length, u32 BE checksum, 0x7A707070 }, the checksum being
/// joaat over signed bytes, seeded 0x3FAC7125, of the whole file with those two fields zeroed (the
/// reader 0x14407E700 checks it when asked to, hashing with 0x144DD1900).
pub(crate) fn checksum(d: &mut [u8]) {
    let Some(i) = d.windows(4).rposition(|w| w == b"CHKS") else { return };
    if i + 16 > d.len() {
        return;
    }
    d[i + 8..i + 16].fill(0);
    let mut h: u32 = 0x3FAC_7125;
    for &c in d.iter() {
        h = h.wrapping_add(c as i8 as i32 as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h = h.wrapping_add(h << 15);
    let len = d.len() as u32;
    d[i + 8..i + 12].copy_from_slice(&len.to_be_bytes());
    d[i + 12..i + 16].copy_from_slice(&h.to_be_bytes());
}
