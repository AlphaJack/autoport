//! The title's `data/gameconfig` (a PSIN table in `data.rpf`): the vehicle model pool, raised when
//! enabled add-ons need room (350 in 1.0.2.1).
//!
//! Fleet 50 raises it to 400 at a fixed position, a
//! `{key, i32}` row of V's pool-size list (PSIN instance 7); vise-vfs's `.vpatch.json` transcoder
//! refuses the table ("schema size does not match LSCH").
//!
//! The pool sizes are `{u32 name key, i32 size}` rows; `CVehicleModelInfo`'s is the one row whose key
//! is joaat of that name. It is raised in place, by key, so the table keeps its size and layout.

use std::fmt;

use vicerpf_core::hash::joaat;

/// The table's archive and name in the title.
pub const ARCHIVE: &str = "data.rpf";
/// The table's name, as hashed for its entry key.
pub const NAME: &str = "data/gameconfig";
/// The pool that holds one entry per vehicle model.
pub const VEHICLE_POOL: &str = "CVehicleModelInfo";

/// Bytes of a row's field: the name key, or the size.
const FIELD: usize = size_of::<u32>();
const ROW: usize = 2 * FIELD;

/// The checksum section's tag; then from the tag: the file's length and the checksum (`u32` BE
/// each), up to its end.
const CHKS: &[u8] = b"CHKS";
const CHKS_LEN: usize = 8;
const CHKS_SUM: usize = CHKS_LEN + FIELD;
const CHKS_END: usize = CHKS_SUM + FIELD;
const SEED: u32 = 0x3FAC_7125;
/// The checksum's shifts per byte (add, then xor) and at the end (add, xor, add).
const BYTE_ADD: u32 = 10;
const BYTE_XOR: u32 = 6;
const END_ADD: u32 = 3;
const END_XOR: u32 = 11;
const END_ADD_LAST: u32 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NoRow,
    /// The key is at a row's alignment more than once.
    Twice,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRow => write!(f, "{NAME}: no {VEHICLE_POOL} row"),
            Self::Twice => write!(f, "{NAME}: {VEHICLE_POOL} found more than once"),
        }
    }
}

impl std::error::Error for Error {}

/// Where the vehicle model pool's size is, and the size.
///
/// # Errors
/// The key is missing, or found more than once at a row's alignment.
pub fn vehicle_pool(table: &[u8]) -> Result<(usize, u32), Error> {
    let key = joaat(VEHICLE_POOL).to_le_bytes();
    let mut rows = (0..table.len().saturating_sub(ROW - 1))
        .step_by(FIELD)
        .filter(|&i| table[i..i + FIELD] == key);
    let at = rows.next().ok_or(Error::NoRow)?;
    if rows.next().is_some() {
        return Err(Error::Twice);
    }
    let size = u32::from_le_bytes(table[at + FIELD..at + ROW].try_into().unwrap_or_default());
    Ok((at + FIELD, size))
}

/// Raises the vehicle model pool to `size` (never lowers it) and rewrites the checksum. Returns the
/// size it had.
///
/// # Errors
/// As [`vehicle_pool`].
pub fn raise_vehicle_pool(table: &mut [u8], size: u32) -> Result<u32, Error> {
    let (at, old) = vehicle_pool(table)?;
    if size > old {
        table[at..at + FIELD].copy_from_slice(&size.to_le_bytes());
        checksum(table);
    }
    Ok(old)
}

/// Rewrites the CHKS section, `{u32 BE file length, u32 BE checksum, "zppp"}`: Jenkins
/// one-at-a-time over signed bytes, seeded `0x3FAC7125`, of the whole file with those two fields
/// zeroed. vicerpf `src/pso.rs` `checksum` (MIT).
pub(crate) fn checksum(d: &mut [u8]) {
    let Some(i) = d.windows(CHKS.len()).rposition(|w| w == CHKS) else {
        return;
    };
    if i + CHKS_END > d.len() {
        return;
    }
    d[i + CHKS_LEN..i + CHKS_END].fill(0);
    let mut h = SEED;
    for &c in d.iter() {
        h = h.wrapping_add(i32::from(c.cast_signed()).cast_unsigned());
        h = h.wrapping_add(h << BYTE_ADD);
        h ^= h >> BYTE_XOR;
    }
    h = h.wrapping_add(h << END_ADD);
    h ^= h >> END_XOR;
    h = h.wrapping_add(h << END_ADD_LAST);
    let len = u32::try_from(d.len()).unwrap_or(u32::MAX);
    d[i + CHKS_LEN..i + CHKS_SUM].copy_from_slice(&len.to_be_bytes());
    d[i + CHKS_SUM..i + CHKS_END].copy_from_slice(&h.to_be_bytes());
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the synthetic table, for the test title"
)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn table(rows: &[(u32, u32)]) -> Vec<u8> {
        let mut d = b"PSIN\0\0\0\0".to_vec();
        for (k, v) in rows {
            d.extend(k.to_le_bytes());
            d.extend(v.to_le_bytes());
        }
        d.extend(b"CHKS\0\0\0\x14\0\0\0\0\0\0\0\0zppp");
        d
    }

    #[test]
    fn raises_by_key() {
        let mut d = table(&[(joaat("Vehicles"), 700), (joaat(VEHICLE_POOL), 350)]);
        assert_eq!(raise_vehicle_pool(&mut d, 400).unwrap(), 350);
        assert_eq!(vehicle_pool(&d).unwrap().1, 400);
        assert_eq!(raise_vehicle_pool(&mut d, 380).unwrap(), 400);
        assert_eq!(vehicle_pool(&d).unwrap().1, 400);
    }

    #[test]
    fn refuses_missing_or_twice() {
        assert!(vehicle_pool(&table(&[(1, 350)])).is_err());
        let k = joaat(VEHICLE_POOL);
        assert!(vehicle_pool(&table(&[(k, 350), (k, 350)])).is_err());
    }

    /// The test title's table (`crate::fixture`), read from its archive: 350 models, the checksum
    /// this module writes is the stored one, and the raised table goes back into the archive's chunks.
    #[test]
    fn title_table() {
        let host = crate::files::Memory::new();
        let dir = crate::fixture::title(&host, "gameconfig");
        let mut title = crate::read::title::Title::with_exe(&host, &dir, crate::fixture::exe());
        let (archive, entry) = title.find(ARCHIVE, crate::hash::name_hash(NAME)).unwrap();
        let stock = title.read_entry(archive, &entry).unwrap();
        assert_eq!(
            vehicle_pool(&stock).unwrap().1,
            crate::fixture::VEHICLE_MODELS
        );
        let mut same = stock.clone();
        checksum(&mut same);
        assert_eq!(same, stock);
        let mut raised = stock.clone();
        raise_vehicle_pool(&mut raised, 400).unwrap();
        let (at, _) = vehicle_pool(&stock).unwrap();
        let chks = stock.len() - 8;
        assert!(
            (0..stock.len())
                .filter(|&i| raised[i] != stock[i])
                .all(|i| (at..at + 4).contains(&i) || (chks..chks + 4).contains(&i))
        );
        // as byte ranges: the changed chunks fit their stock room and read back raised
        let (file, patches) = title.rewrite_entry(archive, &entry, &raised).unwrap();
        assert_eq!(file, ARCHIVE);
        assert_ne!(patches.len(), 0);
    }
}
