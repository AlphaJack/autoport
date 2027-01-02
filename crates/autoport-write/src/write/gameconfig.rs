//! The game's `data/gameconfig` (a PSIN table in `data.rpf`): the vehicle model pool, raised when
//! enabled add-ons need room (350 in 1.0.2.1), and the store of model files (`.zft`), raised with it.
//!
//! Fleet 50 raises it to 400 at a fixed position, a
//! `{key, i32}` row of V's pool-size list (PSIN instance 7); vise-vfs's `.vpatch.json` transcoder
//! refuses the table ("schema size does not match LSCH").
//!
//! The pool sizes are `{u32 name key, i32 size}` rows; `CVehicleModelInfo`'s is the one row whose key
//! is joaat of that name. It is raised in place, by key, so the table keeps its size and layout; so
//! is any other pool by its key, as the convertible roofs' for Valet's `[roof]` (`write/valet.rs`).

use std::fmt;

use vicerpf_core::hash::joaat;

/// The table's archive and name in the game.
pub const ARCHIVE: &str = "data.rpf";
/// The table's name, as hashed for its entry key.
pub const NAME: &str = "data/gameconfig";
/// The pool that holds one entry per vehicle model.
pub const VEHICLE_POOL: &str = "CVehicleModelInfo";
/// The store of the streamer's model files (`.zft`, fragments): 64,600 in 1.0.2.1, of which
/// VISE's test reads 9,112 free; each streamed `.zft` of a pack takes one (the V Cars packs 1, 2
/// and 3 ship 5,796).
pub const FRAGMENT_STORE: &str = "FragmentStore";
/// The room the fragment store is raised to when add-ons load: what the V Cars Pack 3 plugin
/// (`gta5cars-pack3.asi` 1.3) answers the game's size lookup for [`FRAGMENT_STORE`] at least.
pub const FRAGMENT_ROOM: u32 = 96_000;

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
    /// No row of the pool with this name key.
    NoRow(u32),
    /// The key is at a row's alignment more than once.
    Twice(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = |key: u32| {
            if key == joaat(VEHICLE_POOL) {
                VEHICLE_POOL.to_owned()
            } else {
                format!("pool {key:08x}")
            }
        };
        match self {
            Self::NoRow(key) => write!(f, "{NAME}: no {} row", name(*key)),
            Self::Twice(key) => write!(f, "{NAME}: {} found more than once", name(*key)),
        }
    }
}

impl std::error::Error for Error {}

/// Where the size of the pool named by `key` is, and the size.
///
/// # Errors
/// The key is missing, or found more than once at a row's alignment.
pub fn pool(table: &[u8], key: u32) -> Result<(usize, u32), Error> {
    let raw = key.to_le_bytes();
    let mut rows = (0..table.len().saturating_sub(ROW - 1))
        .step_by(FIELD)
        .filter(|&i| table[i..i + FIELD] == raw);
    let at = rows.next().ok_or(Error::NoRow(key))?;
    if rows.next().is_some() {
        return Err(Error::Twice(key));
    }
    let size = u32::from_le_bytes(table[at + FIELD..at + ROW].try_into().unwrap_or_default());
    Ok((at + FIELD, size))
}

/// A pool, by its name key, and the size it is raised to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pool {
    pub key: u32,
    pub size: u32,
}

/// Raises the pool `to` names to its size (never lowers it) and rewrites the checksum. Returns the
/// size it had.
///
/// # Errors
/// As [`pool`].
pub fn raise_pool(table: &mut [u8], to: Pool) -> Result<u32, Error> {
    let Pool { key, size } = to;
    let (at, old) = pool(table, key)?;
    if size > old {
        table[at..at + FIELD].copy_from_slice(&size.to_le_bytes());
        checksum(table);
    }
    Ok(old)
}

/// Where the vehicle model pool's size is, and the size.
///
/// # Errors
/// As [`pool`].
pub fn vehicle_pool(table: &[u8]) -> Result<(usize, u32), Error> {
    pool(table, joaat(VEHICLE_POOL))
}

/// Raises the vehicle model pool to `size`, as [`raise_pool`].
///
/// # Errors
/// As [`pool`].
pub fn raise_vehicle_pool(table: &mut [u8], size: u32) -> Result<u32, Error> {
    raise_pool(
        table,
        Pool {
            key: joaat(VEHICLE_POOL),
            size,
        },
    )
}

/// Raises the fragment store to [`FRAGMENT_ROOM`] (never lowers it), as [`raise_pool`]; a line
/// for the log.
pub fn raise_fragments(table: &mut [u8]) -> String {
    let to = Pool {
        key: joaat(FRAGMENT_STORE),
        size: FRAGMENT_ROOM,
    };
    match raise_pool(table, to) {
        Ok(old) => format!(
            "{NAME}: {FRAGMENT_STORE} pool {old} -> {}, room for the added models' files",
            old.max(FRAGMENT_ROOM)
        ),
        Err(e) => format!("{FRAGMENT_STORE}: left as it is; {e}"),
    }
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

// The synthetic table, for the test game; other crates' tests take it too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    #![cfg_attr(
        not(test),
        allow(
            dead_code,
            unused_imports,
            reason = "built without its tests for other crates' tests (`test-support`)"
        )
    )]
    #![allow(
        missing_debug_implementations,
        clippy::expect_used,
        clippy::missing_errors_doc,
        clippy::missing_panics_doc,
        clippy::must_use_candidate,
        clippy::panic,
        clippy::too_long_first_doc_paragraph,
        clippy::unwrap_used,
        clippy::wildcard_imports,
        reason = "test helpers: built for other crates' tests too (`test-support`), where clippy does not take them for tests"
    )]

    #[cfg(test)]
    use super::*;
    #[cfg(test)]
    use crate::write::rebuild::Rebuild as _;

    pub fn table(rows: &[(u32, u32)]) -> Vec<u8> {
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
    fn raises_another_pool_by_its_key() {
        let mut d = table(&[(joaat(VEHICLE_POOL), 350), (7, 11)]);
        assert_eq!(raise_pool(&mut d, Pool { key: 7, size: 64 }).unwrap(), 11);
        assert_eq!(pool(&d, 7).unwrap().1, 64);
        assert_eq!(vehicle_pool(&d).unwrap().1, 350);
        assert_eq!(
            raise_pool(&mut d, Pool { key: 8, size: 64 }),
            Err(Error::NoRow(8))
        );
    }

    #[test]
    fn raises_the_fragment_store_never_lowers_it() {
        let mut d = table(&[(joaat(VEHICLE_POOL), 350), (joaat(FRAGMENT_STORE), 64_600)]);
        assert_eq!(
            raise_fragments(&mut d),
            "data/gameconfig: FragmentStore pool 64600 -> 96000, room for the added models' files"
        );
        assert_eq!(pool(&d, joaat(FRAGMENT_STORE)).unwrap().1, FRAGMENT_ROOM);
        let mut big = table(&[(joaat(FRAGMENT_STORE), 200_000)]);
        raise_fragments(&mut big);
        assert_eq!(pool(&big, joaat(FRAGMENT_STORE)).unwrap().1, 200_000);
        let mut none = table(&[(joaat(VEHICLE_POOL), 350)]);
        assert_eq!(
            raise_fragments(&mut none),
            "FragmentStore: left as it is; data/gameconfig: no pool 3066500c row"
        );
    }

    #[test]
    fn refuses_missing_or_twice() {
        assert!(vehicle_pool(&table(&[(1, 350)])).is_err());
        let k = joaat(VEHICLE_POOL);
        assert!(vehicle_pool(&table(&[(k, 350), (k, 350)])).is_err());
    }

    /// The test game's table (`crate::fixture`), read from its archive: 350 models, the checksum
    /// this module writes is the stored one, and the raised table goes back into the archive's chunks.
    #[test]
    fn game_table() {
        let host = crate::files::Memory::new();
        let dir = crate::fixture::game(&host, "gameconfig");
        let mut game = crate::game::Archives::with_exe(&host, &dir, crate::fixture::exe());
        let (archive, entry) = game.find(ARCHIVE, crate::hash::name_hash(NAME)).unwrap();
        let stock = game.read_entry(archive, &entry).unwrap();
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
        let (file, patches) = game.rewrite_entry(archive, &entry, &raised).unwrap();
        assert_eq!(file, ARCHIVE);
        assert_ne!(patches.len(), 0);
    }
}
