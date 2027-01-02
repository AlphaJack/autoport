//! Real Car Logos' `logos.pak` (`LOGOPAK1`), read into [`LogoPak`].
//!
//! As robin00795/gta6-real-car-logos `src/installer/src/main.rs` writes it (`make`, `open_pack`).
//! `"LOGOPAK1"`, the head's length (`u64`), the head (JSON: `{"patches": [...]}`), then the data
//! the head points into. A patch of entries names an archive (`archive`, the nested archive in it,
//! `nested`) and its `entries` (`name`, `virt`, `at` and `len` in the data, the SHA-256 of the
//! stock entry, `old`, and of the result, `new`); a patch of pictures names a game file (`archive`,
//! `size`), its `places` (`[at, len]`), the first 16 hex digits of the SHA-256 of the game's bytes at
//! each (`olds`), and one entry (`at`, `len`): the new bytes of all places XOR the game's, zlib.
//! `FORMATS.md`, "LOGOPAK1".

use std::path::Path;

use serde_json::Value as Json;

use autoport_ir::ir::DataRef;
use autoport_ir::ir::logos::{Entry, LogoPak, MAGIC, Pictures, Place};
use autoport_ir::names::LogoKey;
use autoport_ir::text::{hex32, hex64};

/// The head's length, after [`MAGIC`].
const LEN: usize = size_of::<u64>();
/// Where the head starts.
pub const HEAD_AT: u64 = (MAGIC.len() + LEN) as u64;
/// The largest head read.
pub const MAX_HEAD: u64 = 16 << 20;
/// The separator of a path's parts.
const SLASH: &str = "/";

/// Why a `logos.pak` does not read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a LOGOPAK1 file")]
    Magic,
    #[error("its head is {0} bytes, more than Autoport reads")]
    Head(u64),
    #[error("its head: {0}")]
    Json(#[source] serde_json::Error),
    /// A patch lacks a key, or has one of another kind.
    #[error("patch {patch}: no {key}")]
    Key { patch: usize, key: LogoKey },
    /// A patch of entries in an archive nested in a nested archive.
    #[error("{0}: an archive nested twice, which Autoport does not read")]
    Nested(String),
}

/// The length of the head, from the file's first bytes (`first`).
///
/// # Errors
/// Not a `LOGOPAK1` file, or a head too long.
pub fn head_len(first: &[u8]) -> Result<u64, Error> {
    let (magic, rest) = first.split_at_checked(MAGIC.len()).ok_or(Error::Magic)?;
    let len = rest.get(..LEN).ok_or(Error::Magic)?;
    if magic != MAGIC {
        return Err(Error::Magic);
    }
    let mut word = [0; LEN];
    word.copy_from_slice(len);
    let n = u64::from_le_bytes(word);
    if n > MAX_HEAD {
        return Err(Error::Head(n));
    }
    Ok(n)
}

/// The patches of the head `head` of the file `pak`.
///
/// # Errors
/// The head is not JSON, or a patch lacks what its kind needs.
pub fn read(head: &[u8], pak: &Path) -> Result<LogoPak, Error> {
    let doc: Json = serde_json::from_slice(head).map_err(Error::Json)?;
    let data = HEAD_AT + head.len() as u64;
    let mut out = LogoPak::default();
    let patches = doc.get(LogoKey::Patches.as_str()).and_then(Json::as_array);
    for (i, p) in patches.into_iter().flatten().enumerate() {
        let at = At { patch: i, p };
        if p.get(LogoKey::Places.as_str()).is_some() {
            out.pictures.push(pictures(at, pak, data)?);
        } else {
            out.entries.extend(entries(at, pak, data)?);
        }
    }
    Ok(out)
}

/// A patch of the head, and its place in it.
#[derive(Clone, Copy)]
struct At<'a> {
    patch: usize,
    p: &'a Json,
}

impl<'a> At<'a> {
    fn missing(self, key: LogoKey) -> Error {
        Error::Key {
            patch: self.patch,
            key,
        }
    }

    fn text(self, key: LogoKey) -> Result<&'a str, Error> {
        self.p
            .get(key.as_str())
            .and_then(Json::as_str)
            .ok_or_else(|| self.missing(key))
    }

    fn number(self, key: LogoKey) -> Result<u64, Error> {
        self.p
            .get(key.as_str())
            .and_then(Json::as_u64)
            .ok_or_else(|| self.missing(key))
    }

    fn list(self, key: LogoKey) -> Result<&'a Vec<Json>, Error> {
        self.p
            .get(key.as_str())
            .and_then(Json::as_array)
            .ok_or_else(|| self.missing(key))
    }

    /// The same, for the entry `e` of the patch.
    fn of(self, e: &Json) -> At<'_> {
        At {
            patch: self.patch,
            p: e,
        }
    }
}

/// The data at `at` + `len` of entry `e`, after the head (`data`), zlib.
fn packed(e: At<'_>, pak: &Path, data: u64, xor: bool) -> Result<DataRef, Error> {
    Ok(DataRef {
        path: pak.to_path_buf(),
        offset: data.saturating_add(e.number(LogoKey::At)?),
        len: e.number(LogoKey::Len)?,
        zlib: true,
        xor,
    })
}

/// A patch of entries: each entry by its path as a vicerpf mod names it.
fn entries(at: At<'_>, pak: &Path, data: u64) -> Result<Vec<Entry>, Error> {
    let archive = at.text(LogoKey::Archive)?;
    let out_name = at.text(LogoKey::Out)?;
    let nested: Vec<&str> =
        at.p.get(LogoKey::Nested.as_str())
            .and_then(Json::as_array)
            .into_iter()
            .flatten()
            .filter_map(Json::as_str)
            .collect();
    if nested.len() > 1 {
        return Err(Error::Nested(nested.join(SLASH)));
    }
    let base: String = std::iter::once(archive)
        .chain(nested)
        .collect::<Vec<_>>()
        .join(SLASH);
    let mut out = Vec::new();
    for e in at.list(LogoKey::Entries)? {
        let e = at.of(e);
        let sha = |key| {
            e.text(key)
                .ok()
                .and_then(hex32)
                .ok_or_else(|| e.missing(key))
        };
        out.push(Entry {
            path: format!("{base}{SLASH}{}", e.text(LogoKey::Name)?),
            diff: packed(e, pak, data, false)?,
            old: sha(LogoKey::Old)?,
            new: sha(LogoKey::New)?,
            virt: e.p.get(LogoKey::Virt.as_str()).and_then(Json::as_u64),
            patch: out_name.to_owned(),
        });
    }
    Ok(out)
}

/// A patch of pictures.
fn pictures(at: At<'_>, pak: &Path, data: u64) -> Result<Pictures, Error> {
    let places = at.list(LogoKey::Places)?;
    let marks = at.list(LogoKey::Olds)?;
    if places.len() != marks.len() {
        return Err(at.missing(LogoKey::Olds));
    }
    let mut out = Vec::new();
    for (p, m) in places.iter().zip(marks) {
        let pair: Vec<u64> = (p.as_array().into_iter().flatten())
            .filter_map(Json::as_u64)
            .collect();
        let mark = (m.as_str()).and_then(|m| hex64(m).map(u64::to_be_bytes));
        match (pair.as_slice(), mark) {
            ([offset, len], Some(mark)) => out.push(Place {
                at: *offset,
                len: *len,
                mark,
            }),
            _ => return Err(at.missing(LogoKey::Places)),
        }
    }
    let first = at
        .list(LogoKey::Entries)?
        .first()
        .ok_or_else(|| at.missing(LogoKey::Entries))?;
    Ok(Pictures {
        file: at.text(LogoKey::Archive)?.to_owned(),
        size: at.number(LogoKey::Size)?,
        places: out,
        data: packed(at.of(first), pak, data, true)?,
        patch: at.text(LogoKey::Out)?.to_owned(),
    })
}

#[cfg(test)]
mod tests;
