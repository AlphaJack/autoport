//! vise-textures' `.dgtex` (DGTX v2) of a texture of a game pool ([`autoport_ir::ir::ctex`]).
//!
//! A `.dgtex` that replaces the stock texture needs the pool's path and the texture's 16-byte
//! record; the pieces are checked against the pool's chunks: same offsets, same sizes, one after
//! the other from the texture's address. `FORMATS.md`, "`.ctex`".

use autoport_ir::ir::ctex::{
    Error, PAGE, PAGE_BITS, Pool, RECORD, RECORD_PAGE_AT, Texture, base_of,
};
use autoport_ir::le::u32_at;

const U32: usize = size_of::<u32>();
const U64: usize = size_of::<u64>();

/// In a record: the word with the mode bits (above [`MODE_SHIFT`]).
const RECORD_MODE_AT: usize = U32;
const MODE_SHIFT: u32 = 24;
/// Low mode bits that, all zero, make a pool of large tiles.
const LARGE_TILE_MODE: u32 = 4;
const LARGE_TILE: u32 = 64 << 10;

// `.dgtex` (DGTX v2): a 512-byte head, then the data.
const DGTX_MAGIC: &[u8] = b"DGTX";
const DGTX_VERSION: u32 = 2;
const DGTX_REPLACE: u32 = 1;
const DGTX_HEAD: usize = 512;
/// Most pieces a head lists.
const MAX_PIECES: usize = 32;
/// Longest pool path written.
const MAX_POOL_PATH: usize = 300;
/// In the head: version, action, alignment, key (`u64`), record, data length, piece count, the
/// pieces' sizes, the pool path's length (`u16`), the pool path.
const D_VERSION: usize = DGTX_MAGIC.len();
const D_ACTION: usize = D_VERSION + U32;
const D_ALIGN: usize = D_ACTION + U32;
const D_KEY: usize = D_ALIGN + U32;
const D_RECORD: usize = D_KEY + U64;
const D_LEN: usize = D_RECORD + RECORD;
const D_COUNT: usize = D_LEN + U32;
const D_SIZES: usize = D_COUNT + U32;
const D_PATH_LEN: usize = D_SIZES + MAX_PIECES * U32;
const D_PATH: usize = D_PATH_LEN + size_of::<u16>();

/// The `.dgtex` (DGTX v2, action replace) for `tex` in `pool`, found at `pool_rel` (a
/// game-relative path, `\`-separated). `None` when the pool has no texture of that key.
///
/// # Errors
/// The texture's pieces are not that pool's chunks (another game version), or don't fit DGTX v2.
#[must_use]
pub fn to_dgtex(tex: &Texture, pool: &Pool, pool_rel: &str) -> Option<Result<Vec<u8>, Error>> {
    let record = pool.record(tex.key)?;
    Some(dgtex(tex, &record, pool, pool_rel))
}

fn dgtex(
    tex: &Texture,
    record: &[u8; RECORD],
    pool: &Pool,
    pool_rel: &str,
) -> Result<Vec<u8>, Error> {
    let wrong = || Error::Pieces {
        key: tex.key,
        pool: pool_rel.to_owned(),
    };
    let mut pieces = tex.pieces.clone();
    pieces.sort_by_key(|p| p.place);
    let mut va = base_of(record).ok_or_else(wrong)?;
    let mut place = 0u64;
    let mut sizes = Vec::new();
    for p in &pieces {
        let c = pool
            .chunks
            .iter()
            .find(|c| c.off == p.offset)
            .ok_or_else(wrong)?;
        if c.va != va || c.size != u64::from(p.size) || u64::from(p.place) != place {
            return Err(wrong());
        }
        va += c.size;
        place += c.size;
        sizes.push(p.size);
    }
    if place != tex.data.len() as u64 || sizes.is_empty() || sizes.len() > MAX_PIECES {
        return Err(wrong());
    }
    if sizes.iter().any(|s| s % PAGE != 0) {
        return Err(Error::Pages { key: tex.key });
    }
    if !pool_rel.is_ascii() || pool_rel.len() > MAX_POOL_PATH {
        return Err(Error::PoolPath(pool_rel.to_owned()));
    }
    let b = u32_at(record, RECORD_MODE_AT).unwrap_or(0);
    // vise's ttpf.py: mode 0 pools use 64 KiB tiles, others 4 KiB
    let align = if (b >> MODE_SHIFT).trailing_zeros() >= LARGE_TILE_MODE {
        LARGE_TILE
    } else {
        PAGE
    };
    let mut rec = *record;
    let word = u32_at(&rec, RECORD_PAGE_AT).unwrap_or(0) & !PAGE_BITS;
    rec[RECORD_PAGE_AT..RECORD_PAGE_AT + U32].copy_from_slice(&word.to_le_bytes());
    let mut head = vec![0u8; DGTX_HEAD];
    head[..D_VERSION].copy_from_slice(DGTX_MAGIC);
    head[D_VERSION..D_ACTION].copy_from_slice(&DGTX_VERSION.to_le_bytes());
    head[D_ACTION..D_ALIGN].copy_from_slice(&DGTX_REPLACE.to_le_bytes());
    head[D_ALIGN..D_KEY].copy_from_slice(&align.to_le_bytes());
    head[D_KEY..D_RECORD].copy_from_slice(&tex.key.to_le_bytes());
    head[D_RECORD..D_LEN].copy_from_slice(&rec);
    let len = u32::try_from(tex.data.len()).map_err(|_| wrong())?;
    head[D_LEN..D_COUNT].copy_from_slice(&len.to_le_bytes());
    head[D_COUNT..D_SIZES].copy_from_slice(&u32::try_from(sizes.len()).unwrap_or(0).to_le_bytes());
    for (i, s) in sizes.iter().enumerate() {
        let at = D_SIZES + U32 * i;
        head[at..at + U32].copy_from_slice(&s.to_le_bytes());
    }
    let rel = pool_rel.as_bytes();
    head[D_PATH_LEN..D_PATH].copy_from_slice(&u16::try_from(rel.len()).unwrap_or(0).to_le_bytes());
    head[D_PATH..D_PATH + rel.len()].copy_from_slice(rel);
    let mut data = tex.data.clone();
    // the pieces in place order are the data in order (checked above)
    head.append(&mut data);
    Ok(head)
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::le::u64_at;
    use autoport_testkit::textures::{ctex, pool};

    use autoport_read::read::formats::ctex::{read, read_pool};

    #[test]
    fn converts() {
        let data: Vec<u8> = (0..3 * 4096u32)
            .map(|i| u8::try_from(i % 251).unwrap())
            .collect();
        let file = ctex(0x20, &[(0x1800, 8192, 4096), (0x1000, 4096, 0)], &data);
        let t = read(&file).unwrap();
        let p = read_pool(&mut &pool()[..]).unwrap();
        let rel = r"data\ttdb\vehicles\ttdb_vehicles_loose_0_1.ttpf";
        let d = to_dgtex(&t[0], &p, rel).unwrap().unwrap();
        assert_eq!(&d[..4], b"DGTX");
        assert_eq!(u32_at(&d, 8), Ok(1));
        assert_eq!(u32_at(&d, 12), Ok(65536));
        assert_eq!(u64_at(&d, 16), Ok(0x20));
        assert_eq!(u32_at(&d, 32), Ok(0xabc0_0000), "address bits cleared");
        assert_eq!((u32_at(&d, 40), u32_at(&d, 44)), (Ok(3 * 4096), Ok(2)));
        assert_eq!((u32_at(&d, 48), u32_at(&d, 52)), (Ok(4096), Ok(8192)));
        assert_eq!(&d[178..178 + rel.len()], rel.as_bytes());
        assert_eq!(&d[512..], &data[..]);
        // a piece elsewhere: another game version
        let moved = read(&ctex(
            0x20,
            &[(0x1000, 4096, 0), (0x2000, 8192, 4096)],
            &data,
        ))
        .unwrap();
        assert!(to_dgtex(&moved[0], &p, rel).unwrap().is_err());
    }
}
