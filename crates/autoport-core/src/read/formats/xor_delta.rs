//! XOR range deltas: one range of one archive, the pack's bytes = stock XOR delta (RDTK's
//! `.delta`, `.pmdelta`).
//!
//! Where the range is and how to check it: `FORMATS.md`, "XOR delta".

use std::fmt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::model::{DataRef, FileStock, Range};
use crate::names::DeltaKey;
use crate::text;

/// Why a manifest or an installer script does not describe a delta.
#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    NoOffset,
    NoLength,
    /// The delta's length is not the manifest's.
    Length {
        delta: usize,
        manifest: u64,
    },
    /// The manifest lists no size for the archive.
    NoSize {
        archive: String,
    },
    /// The delta's SHA-256 is not the one its manifest records.
    DeltaHash,
    NoStockHash,
    ScriptNoOffset,
    /// No number in the script is the delta's length.
    ScriptNoLength {
        len: u64,
    },
    ScriptNoSize,
    ScriptNoDeltaHash,
    /// The script's other SHA-256 are not one stock and one result.
    ScriptHashes,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{e}"),
            Self::NoOffset => f.write_str("manifest has no offset"),
            Self::NoLength => f.write_str("manifest has no length"),
            Self::Length { delta, manifest } => {
                write!(f, "delta is {delta} bytes, manifest says {manifest}")
            }
            Self::NoSize { archive } => write!(f, "manifest has no size for {archive}"),
            Self::DeltaHash => {
                f.write_str("delta does not match the hash its manifest records (damaged file)")
            }
            Self::NoStockHash => f.write_str("manifest has no SHA-256 of the stock archive"),
            Self::ScriptNoOffset => f.write_str("script gives no $offset"),
            Self::ScriptNoLength { len } => write!(f, "script names no length of {len} bytes"),
            Self::ScriptNoSize => f.write_str("script gives no archive size"),
            Self::ScriptNoDeltaHash => f.write_str("script does not record this delta's SHA-256"),
            Self::ScriptHashes => {
                f.write_str("script does not record exactly one stock and one result SHA-256")
            }
        }
    }
}

impl std::error::Error for Error {}

/// What a pack says about its delta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delta {
    pub range: Range,
    /// The delta's own SHA-256 matched the one the pack records.
    pub verified: bool,
}

/// What ends an archive's name.
const RPF: &str = ".rpf";

fn range(archive: &str, offset: u64, delta: &Path, len: u64) -> Range {
    Range {
        file: archive.to_owned(),
        offset,
        len,
        raw: true,
        old_sha256: None,
        new_sha256: None,
        file_stock: None,
        table: false,
        data: DataRef {
            path: delta.to_path_buf(),
            offset: 0,
            len,
            zlib: false,
            xor: true,
        },
    }
}

/// From a JSON manifest.
///
/// It gives `offset`, `length` (the range), `original` (SHA-256 of the whole stock archive), and
/// `files` (sizes by file name, the archive's among them). `components` may hold the delta's own
/// SHA-256 under its relative path.
///
/// # Errors
/// The manifest does not describe this delta.
pub fn from_manifest(
    manifest: &str,
    delta: &Path,
    delta_bytes: &[u8],
    archive: &str,
) -> Result<Delta, Error> {
    let v: serde_json::Value = serde_json::from_str(manifest).map_err(Error::Json)?;
    let key = |k: DeltaKey| &v[k.as_str()];
    let offset = key(DeltaKey::Offset).as_u64().ok_or(Error::NoOffset)?;
    let len = key(DeltaKey::Length).as_u64().ok_or(Error::NoLength)?;
    if len != delta_bytes.len() as u64 {
        return Err(Error::Length {
            delta: delta_bytes.len(),
            manifest: len,
        });
    }
    let size = key(DeltaKey::Files)
        .as_object()
        .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(archive)))
        .and_then(|(_, s)| s.as_u64())
        .ok_or_else(|| Error::NoSize {
            archive: archive.to_owned(),
        })?;
    let original = key(DeltaKey::Original).as_str().and_then(text::hex32);
    let name = delta
        .file_name()
        .map(|n| n.to_string_lossy().to_ascii_lowercase());
    let own: [u8; 32] = Sha256::digest(delta_bytes).into();
    let listed = key(DeltaKey::Components).as_object().and_then(|m| {
        m.iter()
            .find(|(k, _)| {
                let k = k.replace('\\', "/").to_ascii_lowercase();
                name.as_deref()
                    .is_some_and(|n| k.rsplit('/').next() == Some(n))
            })
            .and_then(|(_, h)| h.as_str().and_then(text::hex32))
    });
    if listed.is_some_and(|h| h != own) {
        return Err(Error::DeltaHash);
    }
    if original.is_none() {
        return Err(Error::NoStockHash);
    }
    let mut r = range(archive, offset, delta, len);
    r.file_stock = Some(FileStock {
        size,
        sha256: original,
    });
    Ok(Delta {
        range: r,
        verified: listed.is_some(),
    })
}

/// From an installer's assignments (`$offset=73553417936L`, `$stock='...'`).
///
/// They give `offset`; a number equal to the delta's length; a bigger one, the archive's size; and
/// three SHA-256: the delta's own, then the stock range's, then the result's. Anything else is not
/// understood.
///
/// # Errors
/// The script does not describe this delta that way.
pub fn from_script(
    script: &str,
    delta: &Path,
    delta_bytes: &[u8],
    archive: &str,
) -> Result<Delta, Error> {
    let len = delta_bytes.len() as u64;
    let mut offset = None;
    let mut numbers = Vec::new();
    let mut hashes = Vec::new();
    for line in script.lines() {
        let Some((name, value)) = line
            .trim()
            .strip_prefix('$')
            .and_then(|l| l.split_once('='))
        else {
            continue;
        };
        if !name.chars().all(text::is_name_char) {
            continue;
        }
        let value = value.trim().trim_end_matches(';').trim();
        if let Some(h) = text::hex32(value.trim_matches(|c| c == '\'' || c == '"')) {
            hashes.push(h);
        } else if let Ok(n) = value.trim_end_matches(['L', 'l']).parse::<u64>() {
            if name.eq_ignore_ascii_case("offset") {
                offset = Some(n);
            } else {
                numbers.push(n);
            }
        }
    }
    let offset = offset.ok_or(Error::ScriptNoOffset)?;
    if !numbers.contains(&len) {
        return Err(Error::ScriptNoLength { len });
    }
    let size = numbers
        .iter()
        .copied()
        .filter(|&n| n > offset.saturating_add(len))
        .max()
        .ok_or(Error::ScriptNoSize)?;
    let own: [u8; 32] = Sha256::digest(delta_bytes).into();
    let at = hashes
        .iter()
        .position(|h| *h == own)
        .ok_or(Error::ScriptNoDeltaHash)?;
    hashes.remove(at);
    let [old, new] = hashes[..] else {
        return Err(Error::ScriptHashes);
    };
    let mut r = range(archive, offset, delta, len);
    r.old_sha256 = Some(old);
    r.new_sha256 = Some(new);
    r.file_stock = Some(FileStock { size, sha256: None });
    Ok(Delta {
        range: r,
        verified: true,
    })
}

/// The archive a script works on: the `.rpf` it names most.
#[must_use]
pub fn archive_of(script: &str) -> Option<String> {
    let lower = script.to_ascii_lowercase();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (at, _) in lower.match_indices(RPF) {
        let start = lower[..at].rfind(text::ends_name).map_or(0, |i| i + 1);
        if start < at {
            *counts
                .entry(lower[start..at + RPF.len()].to_owned())
                .or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(name, _)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(b: &[u8]) -> String {
        crate::write::apply::hex(&Sha256::digest(b))
    }

    #[test]
    fn script_assignments() {
        let delta = [1u8, 2, 3, 4];
        let (old, new) = ([9u8, 9, 9, 9], [8u8, 11, 10, 13]);
        let script = format!(
            "\u{feff}# car\n$offset=4096L\n$length=1000000L\n$count=4\n$stock='{}'\n$tuned='{}'\n$patchHash='{}'\nCopy levels.rpf; levels.rpf; 'packs.rpf'\n",
            h(&old),
            h(&new),
            h(&delta)
        );
        assert_eq!(archive_of(&script).as_deref(), Some("levels.rpf"));
        let d = from_script(&script, Path::new("x.delta"), &delta, "levels.rpf").unwrap();
        assert_eq!((d.range.offset, d.range.len), (4096, 4));
        assert_eq!(d.range.old_sha256, Some(Sha256::digest(old).into()));
        assert_eq!(d.range.new_sha256, Some(Sha256::digest(new).into()));
        assert_eq!(d.range.file_stock.map(|f| f.size), Some(1_000_000));
        assert!(from_script(&script, Path::new("x.delta"), &[0, 0, 0, 0], "levels.rpf").is_err());
    }

    #[test]
    fn manifest() {
        let delta = [5u8; 16];
        let json = format!(
            r#"{{"offset": 64, "length": 16, "original": "{}", "files": {{"packs.rpf": 4096}},
                "components": {{"Perfil\\Cat.pmdelta": "{}"}}}}"#,
            h(b"stock"),
            h(&delta)
        );
        let d = from_manifest(
            &json,
            &Path::new("p").join("Cat.pmdelta"),
            &delta,
            "packs.rpf",
        )
        .unwrap();
        assert!(d.verified);
        assert_eq!(d.range.file_stock.map(|f| f.size), Some(4096));
        assert!(
            from_manifest(
                &json,
                &Path::new("p").join("Cat.pmdelta"),
                &[6u8; 16],
                "packs.rpf"
            )
            .is_err()
        );
    }
}
