//! What Real Car Logos' installer builds from a `logos.pak` (`ir::logos`), made for VISE.
//!
//! From the player's game, as robin00795/gta6-real-car-logos `src/installer/src/main.rs`
//! `build_one` does: each changed entry as a file vise-vfs streams in place of the game's or a
//! table's, a text table's changes as labels, the pictures as byte ranges of their pools.
//!
//! The installer makes `CARPATCH` files of the same bytes for its own loader (`carswap.dll`): the
//! changed entries written into their archive, the pictures over the game's bytes.
//! `FORMATS.md`, "LOGOPAK1".

use std::path::Path;

use bytes::Bytes;
use vicerpf_cars::texttable;

use crate::write::apply;
use crate::write::carcopy::{self, Game};
use autoport_ir::files::Files;
use autoport_ir::hash::{name_hash, sha256};
use autoport_ir::ir::logos::{Entry, MARK_LEN, Pictures, Sha};
use autoport_ir::ir::{DataRef, FileStock, Range};
use autoport_ir::names::{FINAL, JSON, LANG};

/// What separates a nested archive's path from the entry's name in a vicerpf mod's path.
const INNER: &str = ".rpf/";
/// The text table the labels of each language go in (`carcopy/labels.rs`).
const TEXT_TABLE: &str = "global";
/// The extension of a table.
const TABLE_EXT: &str = "zmt";
/// A new label's key in a vicerpf mod's text table: `0x` and 8 hex digits.
const KEY_DIGITS: usize = 8;

/// Why a changed entry or a patch of pictures is left out.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Game(#[from] carcopy::Error),
    #[error("{0}")]
    Data(#[from] apply::Error),
    /// Neither the game's entry nor its loose file is the one the diff was made from.
    #[error(
        "not the game's entry the diff was made from (another game version, or changed by another mod)"
    )]
    NotStock,
    /// The diff does not read, or does not give the bytes the pak names.
    #[error("the diff {0}")]
    Diff(&'static str),
    /// A text table other than `global`, whose labels are not staged.
    #[error("only the `global` text tables are staged")]
    NotGlobal,
    /// A text table whose texts do not read.
    #[error("its texts do not read: {0:#}")]
    Texts(anyhow::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    /// The pictures' data is not the places' length.
    #[error("its data is {data} bytes, its places {places}")]
    Pictures { data: usize, places: u64 },
}

/// A changed entry, made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Made {
    /// A file vise-vfs streams in place of the game's entry: its name, and its bytes (a loose
    /// file).
    Stream { name: String, bytes: Vec<u8> },
    /// A vicerpf mod's file, put in the game's tables with the car copies' changes: a shared
    /// table the entry is (`.../vehicle_metadata.rpf/lights_and_vehicleinfo.zmt`) as a loose file,
    /// or a language's labels changed, as its text table's JSON
    /// (`data.rpf/data/lang/<language>_final.rpf/global.json`). By its path in the mod.
    Table { path: String, bytes: Vec<u8> },
}

/// A diff of `logos.pak` (inflated), apart from the bytes it is applied to.
#[derive(Debug, Clone, Copy)]
pub struct Diff<'a>(pub &'a [u8]);

/// The diff applied to `old` (the installer's `patch`): copies of `old` and the diff's own
/// bytes, each number a LEB128.
///
/// # Errors
/// The diff is cut short, or points outside `old`.
pub fn patch(old: &[u8], diff: Diff<'_>) -> Result<Vec<u8>, Error> {
    let d = diff.0;
    let mut at = 0;
    let size = leb(d, &mut at).ok_or(Error::Diff("is cut short"))?;
    let count = leb(d, &mut at).ok_or(Error::Diff("is cut short"))?;
    let end = (at.checked_add(count))
        .filter(|e| *e <= d.len())
        .ok_or(Error::Diff("is cut short"))?;
    let (ops, mut own) = (&d[at..end], &d[end..]);
    let (mut p, mut follow) = (0, 0usize);
    let mut out = Vec::with_capacity(size.min(d.len().saturating_mul(OUT_PER_DIFF)));
    loop {
        let n = leb(ops, &mut p).ok_or(Error::Diff("is cut short"))?;
        let lit = own.get(..n).ok_or(Error::Diff("is cut short"))?;
        out.extend_from_slice(lit);
        own = &own[n..];
        if p >= ops.len() {
            break;
        }
        let z = leb(ops, &mut p).ok_or(Error::Diff("is cut short"))?;
        let len = leb(ops, &mut p).ok_or(Error::Diff("is cut short"))?;
        let from = follow
            .checked_add(n)
            .and_then(|f| f.checked_add_signed(unzigzag(z)))
            .ok_or(Error::Diff("points outside the entry"))?;
        let copied = from
            .checked_add(len)
            .and_then(|e| old.get(from..e))
            .ok_or(Error::Diff("points outside the entry"))?;
        out.extend_from_slice(copied);
        follow = from + len;
    }
    if out.len() != size || !own.is_empty() {
        return Err(Error::Diff("does not add up"));
    }
    Ok(out)
}

/// How much larger than its diff an entry is at most reserved for.
const OUT_PER_DIFF: usize = 64;
/// The bits of a LEB128 byte that hold the number, and the one that says more follow.
const LEB_BITS: u32 = 7;
const LEB_MORE: u8 = 0x80;

/// The LEB128 number at `*at` of `b`, `*at` moved past it.
fn leb(b: &[u8], at: &mut usize) -> Option<usize> {
    let mut v: u64 = 0;
    let mut shift = 0;
    loop {
        let x = *b.get(*at)?;
        *at += 1;
        v |= u64::from(x & !LEB_MORE).checked_shl(shift)?;
        if x & LEB_MORE == 0 {
            return usize::try_from(v).ok();
        }
        shift += LEB_BITS;
        if shift >= u64::BITS {
            return None;
        }
    }
}

/// A zigzag number (`(d << 1) ^ (d >> 63)`) back to its sign.
fn unzigzag(z: usize) -> isize {
    let half = isize::try_from(z >> 1).unwrap_or(isize::MAX);
    if z & 1 == 0 { half } else { -half - 1 }
}

/// The entry `e` made from the game's (`game`), its diff read from the pak (`fs`).
///
/// # Errors
/// The game's entry is not the one the diff was made from, the diff fails, or the game or the
/// pak does not read.
pub fn entry(fs: &dyn Files, game: &mut Game, e: &Entry) -> Result<Made, Error> {
    let diff = apply::load(fs, &e.diff)?;
    if let Some((language, table)) = text_table(&e.path) {
        return labels(game, e, &diff, (language, table));
    }
    let (decoded, loose) = game.stock_forms(&e.path)?;
    let new = if sha256(&decoded) == e.old {
        let new = checked(&decoded, &diff, &e.new)?;
        game.as_loose(&e.path, new, e.virt.unwrap_or(0))?
    } else if sha256(&loose) == e.old {
        checked(&loose, &diff, &e.new)?
    } else {
        return Err(Error::NotStock);
    };
    if is_table(&e.path) {
        return Ok(Made::Table {
            path: e.path.clone(),
            bytes: new,
        });
    }
    Ok(Made::Stream {
        name: stream_name(&e.path),
        bytes: new,
    })
}

/// Whether the entry at `path` is a table the game's cars share, changed with the car copies':
/// a `.zmt` whose name has no folder (`lights_and_vehicleinfo.zmt`, `common_vehicle.zmt`,
/// `vehicles_cars_sport.zmt`); a car's own sheet (`<car>/vehicleinfostr.zmt`) is streamed.
#[must_use]
pub fn is_table(path: &str) -> bool {
    let name = path.rsplit_once(INNER).map_or(path, |(_, n)| n);
    !name.contains('/')
        && Path::new(name)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case(TABLE_EXT))
}

/// `diff` applied to `old`, checked against the SHA-256 `new`.
fn checked(old: &[u8], diff: &Bytes, new: &Sha) -> Result<Vec<u8>, Error> {
    let made = patch(old, Diff(diff))?;
    if sha256(&made) != *new {
        return Err(Error::Diff("gives other bytes than the pak names"));
    }
    Ok(made)
}

/// The name vise-vfs streams the entry at `path` by: its name, or `0x` and its key (`mm3` of the
/// name) for a name with a folder (`carbonizzare/vehicleinfostr.zmt`), which vise-vfs takes only
/// by number.
fn stream_name(path: &str) -> String {
    let name = path.rsplit_once(INNER).map_or(path, |(_, n)| n);
    match name.rsplit_once('.') {
        Some((stem, ext)) if stem.contains('/') => format!("0x{:016x}.{ext}", name_hash(stem)),
        _ => name.to_owned(),
    }
}

/// Whether the entry at `path` is made into a vicerpf mod's file ([`Made::Table`]): a shared table
/// or a text table.
#[must_use]
pub fn in_tables(path: &str) -> bool {
    text_table(path).is_some() || is_table(path)
}

/// The language and table of a text table's path (`data.rpf/data/lang/american_final.rpf/global`).
fn text_table(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix(LANG)?;
    let (archive, table) = rest.split_once('/')?;
    let language = archive.strip_suffix(FINAL)?;
    (!table.contains('.')).then_some((language, table))
}

/// The labels the text table `e` of `language` changes in the game's, as a vicerpf mod's table.
fn labels(game: &mut Game, e: &Entry, diff: &Bytes, of: (&str, &str)) -> Result<Made, Error> {
    let (language, table) = of;
    if table != TEXT_TABLE {
        return Err(Error::NotGlobal);
    }
    let stock = game.language_table(language)?.ok_or(Error::NotStock)?;
    if sha256(&stock) != e.old {
        return Err(Error::NotStock);
    }
    let new = checked(&stock, diff, &e.new)?;
    let texts = |b: &[u8]| -> Result<Vec<(u32, String)>, Error> {
        Ok(texttable::entries(b)
            .map_err(Error::Texts)?
            .unwrap_or_default())
    };
    let before = texts(&stock)?;
    let mut changed = serde_json::Map::new();
    for (key, text) in texts(&new)? {
        if !before.iter().any(|(k, t)| *k == key && *t == text) {
            changed.insert(format!("0x{key:0width$x}", width = KEY_DIGITS), text.into());
        }
    }
    Ok(Made::Table {
        path: format!("{LANG}{language}{FINAL}/{TEXT_TABLE}{JSON}"),
        bytes: serde_json::to_vec_pretty(&changed)?,
    })
}

/// The pictures `p`, made over the game file `file`: their new bytes one after the other, and a
/// range of each whose game bytes are the ones the pak names, their data in `data` (the new
/// bytes' file); the count of those left out.
///
/// # Errors
/// The pak's data or the game file does not read, or the data is not the places' length.
pub fn pictures(
    fs: &dyn Files,
    file: &Path,
    p: &Pictures,
    data: &Path,
) -> Result<(Vec<u8>, Vec<Range>, usize), Error> {
    let mixed = apply::load(fs, &p.data)?;
    let total: u64 = p.places.iter().map(|x| x.len).sum();
    if mixed.len() as u64 != total {
        return Err(Error::Pictures {
            data: mixed.len(),
            places: total,
        });
    }
    let (mut bytes, mut ranges, mut left, mut used) = (Vec::new(), Vec::new(), 0, 0usize);
    for place in &p.places {
        let len = usize::try_from(place.len).unwrap_or(usize::MAX);
        let mine = mixed
            .get(used..used.saturating_add(len))
            .unwrap_or_default();
        used = used.saturating_add(len);
        let now = fs.read_at(file, place.at, len).unwrap_or_default();
        if now.len() != len || sha256(&now)[..MARK_LEN] != place.mark {
            left += 1;
            continue;
        }
        let new: Vec<u8> = now.iter().zip(mine).map(|(a, b)| a ^ b).collect();
        ranges.push(Range {
            file: p.file.clone(),
            offset: place.at,
            len: place.len,
            raw: true,
            old_sha256: Some(sha256(&now)),
            new_sha256: Some(sha256(&new)),
            file_stock: Some(FileStock {
                size: p.size,
                sha256: None,
            }),
            data: DataRef {
                path: data.to_path_buf(),
                offset: bytes.len() as u64,
                len: place.len,
                zlib: false,
                xor: false,
            },
            table: false,
        });
        bytes.extend(new);
    }
    Ok((bytes, ranges, left))
}

#[cfg(test)]
mod tests;
