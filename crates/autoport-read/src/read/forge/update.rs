//! A Vehicle Forge package update's `manifest.json` (Kagasaki's Lamborghini Revuelto C69), and its
//! XOR patches of the package's prepared install.
//!
//! The manifest gives `model` (the car's model name), `package_prefix` (the package's folder as the
//! installer finds it in the game's `mods/`), `assets` (each file of the package by its path there:
//! `old` and `new` SHA-256, and `payload`, the update's own file, when it changes), `audio` (the
//! SHA-256 of the prepared audio metadata, kept) and `variants` (per variant of the prepared install:
//! `files`, each patched by `delta`, a zlib XOR patch of `length` bytes checked by `delta_sha`, the
//! result cut to `new_length` and checked by `new`; and the car's catalogue record before and after,
//! `old_report` and `new_report`). Kagasaki's `installer.py` `patch`. `FORMATS.md`, "Vehicle Forge".

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{self, Read as _};
use std::path::Path;

use flate2::read::ZlibDecoder;
use serde_json::{Map, Value as Json};

use crate::hash::sha256;
use crate::ir::forge_update::{Asset, ForgeUpdate, Patched, Sha, Variant};
use crate::names::UpdateKey as Key;
use crate::text::{hex32, len_u64};

/// The update's manifest, beside its `payload/` folder.
pub const FILE: &str = "manifest.json";
/// The longest file a patch may make: the largest of the Revuelto's is 36 MiB.
const MAX_PATCHED: u64 = 1 << 30;
/// The section of `rvr-package.ini` that lists its files.
const FILES: &str = "files";
/// What separates the parts of the manifest's paths.
const SEPARATOR: char = '/';

#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    /// A key it needs is missing or not of its kind.
    Missing(&'static str),
    /// A path outside the package's folder, or with an empty, `.` or `..` part.
    Path(String),
    /// The patch's SHA-256 is not the one the manifest records.
    DeltaHash,
    Inflate(io::Error),
    /// The patch inflates to another length than the manifest's.
    DeltaLength {
        got: u64,
        want: u64,
    },
    /// The file is longer than its patch.
    Longer {
        file: u64,
        patch: u64,
    },
    /// The patched file's SHA-256 is not the manifest's `new`.
    Result,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{FILE}: {e}"),
            Self::Missing(k) => write!(f, "{FILE}: no {k}, or not of its kind"),
            Self::Path(p) => write!(f, "{FILE}: {p}: not a path inside the package"),
            Self::DeltaHash => {
                f.write_str("patch does not match the hash its manifest records (damaged file)")
            }
            Self::Inflate(e) => write!(f, "patch does not inflate: {e}"),
            Self::DeltaLength { got, want } => {
                write!(f, "patch inflates to {got} bytes, its manifest says {want}")
            }
            Self::Longer { file, patch } => {
                write!(
                    f,
                    "file is {file} bytes, longer than its {patch}-byte patch"
                )
            }
            Self::Result => {
                f.write_str("patched file does not match the hash its manifest records")
            }
        }
    }
}

impl std::error::Error for Error {}

/// The object under `k` of `v`.
fn object(v: &Json, k: Key) -> Result<&Map<String, Json>, Error> {
    v[k.as_str()].as_object().ok_or(Error::Missing(k.as_str()))
}

/// The SHA-256 under `k` of `v`, in hex.
fn sha(v: &Json, k: Key) -> Result<Sha, Error> {
    v[k.as_str()]
        .as_str()
        .and_then(hex32)
        .ok_or(Error::Missing(k.as_str()))
}

fn number(v: &Json, k: Key) -> Result<u64, Error> {
    v[k.as_str()].as_u64().ok_or(Error::Missing(k.as_str()))
}

/// The parts of the manifest's path `rel`, none empty, `.` or `..`.
fn parts(rel: &str) -> Result<Vec<String>, Error> {
    let p: Vec<String> = rel.split(SEPARATOR).map(str::to_owned).collect();
    let outside = |s: &String| matches!(s.as_str(), "" | "." | "..") || s.contains('\\');
    if p.iter().any(outside) {
        return Err(Error::Path(rel.to_owned()));
    }
    Ok(p)
}

/// The path under `k` of `v`.
fn path(v: &Json, k: Key) -> Result<Vec<String>, Error> {
    v[k.as_str()]
        .as_str()
        .ok_or(Error::Missing(k.as_str()))
        .and_then(parts)
}

/// The asset `a` at `rel`, a path below `prefix`.
fn asset(prefix: &str, (rel, a): (&String, &Json)) -> Result<Asset, Error> {
    let below = (rel.strip_prefix(prefix))
        .and_then(|r| r.strip_prefix(SEPARATOR))
        .ok_or_else(|| Error::Path(rel.clone()))?;
    let payload = (a.get(Key::Payload.as_str()))
        .map(|_| path(a, Key::Payload))
        .transpose()?;
    Ok(Asset {
        at: parts(below)?,
        old: sha(a, Key::Old)?,
        new: sha(a, Key::New)?,
        payload,
    })
}

fn patched(rel: &str, f: &Json) -> Result<Patched, Error> {
    Ok(Patched {
        at: parts(rel)?,
        old: sha(f, Key::Old)?,
        new: sha(f, Key::New)?,
        new_length: number(f, Key::NewLength)?,
        length: number(f, Key::Length)?,
        delta: path(f, Key::Delta)?,
        delta_sha: sha(f, Key::DeltaSha)?,
    })
}

/// The variant `v` named `name`, of the car `model`.
fn variant(model: &str, (name, v): (&String, &Json)) -> Result<Variant, Error> {
    let files = (object(v, Key::Files)?.iter())
        .map(|(rel, f)| patched(rel, f))
        .collect::<Result<_, _>>()?;
    let lamps = |k: Key| -> BTreeSet<String> {
        v[k.as_str()][Key::Records.as_str()][model][Key::LampPositions.as_str()]
            .as_object()
            .map_or_default(|m| m.keys().cloned().collect())
    };
    let old = lamps(Key::OldReport);
    let lamps_added = (lamps(Key::NewReport).into_iter())
        .filter(|l| !old.contains(l))
        .collect();
    Ok(Variant {
        name: name.clone(),
        files,
        lamps_added,
    })
}

/// The update whose manifest is `text`, in the folder `dir`.
///
/// # Errors
/// The manifest does not read as one.
pub fn read(text: &str, dir: &Path) -> Result<ForgeUpdate, Error> {
    let v: Json = serde_json::from_str(text).map_err(Error::Json)?;
    let model = (v[Key::Model.as_str()].as_str())
        .ok_or(Error::Missing(Key::Model.as_str()))?
        .to_ascii_lowercase();
    let prefix = (v[Key::PackagePrefix.as_str()].as_str())
        .ok_or(Error::Missing(Key::PackagePrefix.as_str()))?;
    let assets = (object(&v, Key::Assets)?.iter())
        .map(|entry| asset(prefix, entry))
        .collect::<Result<_, _>>()?;
    let variants = (object(&v, Key::Variants)?.iter())
        .map(|entry| variant(&model, entry))
        .collect::<Result<_, _>>()?;
    Ok(ForgeUpdate {
        dir: dir.to_path_buf(),
        model,
        assets,
        audio: sha(&v, Key::Audio)?,
        variants,
    })
}

/// The SHA-256 a Vehicle Forge package's `rvr-package.ini` (`ini`) lists for each file of its
/// `addon/`, by file name (its `[files]`).
#[must_use]
pub fn listed(ini: &str) -> BTreeMap<String, Sha> {
    let mut section = "";
    let mut out = BTreeMap::new();
    for l in ini.lines().map(str::trim) {
        if let Some(s) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = s;
        } else if section == FILES
            && let Some((name, sha)) = l.split_once('=')
            && let Some(sha) = hex32(sha)
        {
            out.insert(name.trim().to_owned(), sha);
        }
    }
    out
}

/// A patch as the update ships it (zlib).
#[derive(Debug, Clone, Copy)]
pub struct Zipped<'a>(pub &'a [u8]);

/// `file` patched by `delta` as `p` says: the inflated patch XOR the file (shorter, as zeros past
/// its end), cut to `new_length`, checked against `new`.
///
/// # Errors
/// The patch or its result does not match the manifest.
pub fn patch(file: &[u8], delta: Zipped<'_>, p: &Patched) -> Result<Vec<u8>, Error> {
    if sha256(delta.0) != p.delta_sha {
        return Err(Error::DeltaHash);
    }
    let want = p.length.min(MAX_PATCHED);
    let mut out = Vec::new();
    ZlibDecoder::new(delta.0)
        .take(want.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(Error::Inflate)?;
    let got = len_u64(out.len());
    if got != p.length {
        return Err(Error::DeltaLength {
            got,
            want: p.length,
        });
    }
    if file.len() > out.len() {
        return Err(Error::Longer {
            file: len_u64(file.len()),
            patch: got,
        });
    }
    for (o, b) in out.iter_mut().zip(file) {
        *o ^= b;
    }
    if let Ok(n) = usize::try_from(p.new_length) {
        out.truncate(n);
    }
    if sha256(&out) != p.new {
        return Err(Error::Result);
    }
    Ok(out)
}

// Other modules' tests write an update and its package with it; other crates' tests take it too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests;
