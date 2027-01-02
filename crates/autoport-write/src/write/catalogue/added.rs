//! New bytes appended to the table's pools, and the keys of new rows.

use std::collections::{BTreeMap, BTreeSet};

use vicerpf_core::hash::joaat;

use super::words::{Pooled, reference};
use super::{BYTE_VALUES, Error, KEY_TRIES, R, Table, U32};

/// What the 1 MiB limit of a pool counts: the pool grown in place, or only its new bytes (a
/// register fragment's block, which vise-vfs lays beside the stock one when both do not fit).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Pool,
    Added,
}

/// Bytes appended to pools, by pool index, and where they hold references to other new bytes.
pub(super) struct Additions {
    pub(super) by_pool: BTreeMap<usize, Vec<u8>>,
    /// (pool index, offset in its new bytes) of each reference to new bytes.
    pub(super) refs_at: Vec<(usize, usize)>,
    room: Room,
}

/// Vehicle Forge's limit on a pool (`StartupCapacityError`); no stock pool is larger. vise-vfs's
/// limit on a register block (`MOST`) is the same.
const POOL_LIMIT: usize = 1 << 20;

impl Additions {
    pub(super) const fn new(room: Room) -> Self {
        Self {
            by_pool: BTreeMap::new(),
            refs_at: Vec::new(),
            room,
        }
    }

    pub(super) fn add(&mut self, t: &Table<'_>, pool: usize, bytes: &[u8]) -> R<u64> {
        let extra = self.by_pool.entry(pool).or_default();
        let off = t.blocks[pool].size + extra.len();
        let counted = match self.room {
            Room::Pool => off,
            Room::Added => extra.len(),
        };
        if counted + bytes.len() > POOL_LIMIT {
            return Err(Error::PoolLimit(pool + 1));
        }
        extra.extend_from_slice(bytes);
        reference(Pooled {
            pool: pool + 1,
            offset: off,
        })
    }

    /// [`Self::add`] of a row that holds references to new bytes at `refs` (offsets in the row).
    pub(super) fn add_row(
        &mut self,
        t: &Table<'_>,
        pool: usize,
        row: &[u8],
        refs: &[usize],
    ) -> R<u64> {
        let start = self.by_pool.get(&pool).map_or(0, Vec::len);
        let r = self.add(t, pool, row)?;
        self.refs_at
            .extend(refs.iter().map(|at| (pool, start + at)));
        Ok(r)
    }
}

/// How often each of `wanted` occurs anywhere in `hay` as 4 little-endian bytes (those that do).
pub(super) fn counts(hay: &[u8], wanted: &BTreeSet<u32>) -> BTreeMap<u32, usize> {
    // a first-byte filter keeps this one pass cheap without optimisation (tests)
    let mut first = [false; BYTE_VALUES];
    for v in wanted {
        first[usize::from(v.to_le_bytes()[0])] = true;
    }
    let mut found = BTreeMap::new();
    for (at, window) in hay.windows(U32).enumerate() {
        if first[usize::from(hay[at])] {
            let v = u32::from_le_bytes(window.try_into().unwrap_or_default());
            if wanted.contains(&v) {
                *found.entry(v).or_insert(0) += 1;
            }
        }
    }
    found
}

/// Which of `wanted` occur anywhere in `hay` as 4 little-endian bytes.
pub(super) fn present(hay: &[u8], wanted: &BTreeSet<u32>) -> BTreeSet<u32> {
    counts(hay, wanted).into_keys().collect()
}

/// A new 32-bit key for each donor key: Jenkins one-at-a-time of `<name>_<key:08x>`, then of
/// `..._<n>` while it is 0, taken, or anywhere in the stock table (Vehicle Forge `linked_id`).
pub(super) fn new_keys(
    stock: &[u8],
    name: &str,
    keys: &[u32],
    reserved: &BTreeSet<u32>,
) -> R<BTreeMap<u32, u32>> {
    let stem = |k: u32, n: u32| {
        if n == 0 {
            format!("{name}_{k:08x}")
        } else {
            format!("{name}_{k:08x}_{n}")
        }
    };
    let first: BTreeSet<u32> = keys.iter().map(|&k| joaat(&stem(k, 0))).collect();
    let taken_first = present(stock, &first);
    let mut ids = BTreeMap::new();
    for &k in keys {
        if ids.contains_key(&k) {
            return Err(Error::DonorKeyTwice {
                name: name.to_owned(),
                key: k,
            });
        }
        let mut got = None;
        for n in 0..KEY_TRIES {
            let v = joaat(&stem(k, n));
            let in_stock = if n == 0 {
                taken_first.contains(&v)
            } else {
                !present(stock, &BTreeSet::from([v])).is_empty()
            };
            if v != 0 && !reserved.contains(&v) && !ids.values().any(|&x| x == v) && !in_stock {
                got = Some(v);
                break;
            }
        }
        let id = got.ok_or_else(|| Error::NoFreeKey {
            name: name.to_owned(),
            key: k,
        })?;
        ids.insert(k, id);
    }
    Ok(ids)
}
