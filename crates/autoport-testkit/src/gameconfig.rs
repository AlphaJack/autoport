//! Made-up `PSIN` tables, as `data/gameconfig` is.

/// A table of `rows` (key, value), with an empty checksum section.
#[must_use]
pub fn table(rows: &[(u32, u32)]) -> Vec<u8> {
    let mut d = b"PSIN\0\0\0\0".to_vec();
    for (k, v) in rows {
        d.extend(k.to_le_bytes());
        d.extend(v.to_le_bytes());
    }
    d.extend(b"CHKS\0\0\0\x14\0\0\0\0\0\0\0\0zppp");
    d
}
