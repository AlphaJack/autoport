//! ViceHook's mod package: its manifest, `vicemod.json`.
//!
//! A zip with `vicemod.json` on top and up to three folders, `asi/` (plugins), `scripts/<id>/` (a
//! Lua mod) and `data/` (ViceHook `docs/PACKAGE.md`, read by its `installer/install.ps1`,
//! `Read-Package`).
//!
//! `data/` is a vicerpf mod folder (`data/vicerpf-mod.json`), or loose files at their game paths,
//! `data/<mount>/<path>`, with `data/stream/<name>` for streamed files by name. Layout:
//! `FORMATS.md`, "ViceHook package".

use std::fmt;

use crate::names::ViceModKey;

/// Why a `vicemod.json` does not read.
#[derive(Debug)]
pub enum Error {
    /// It is not JSON.
    Json(serde_json::Error),
    /// It lacks one of the keys the installer requires, or its value is empty.
    Missing(ViceModKey),
    /// Its `id` has characters the installer refuses (letters, digits, `-` and `_` only).
    Id(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "{e}"),
            Self::Missing(k) => write!(f, "vicemod.json has no {}", k.as_str()),
            Self::Id(id) => write!(
                f,
                "vicemod.json: id {id} has characters other than letters, digits, - and _"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// `vicemod.json`: what the installer requires of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
}

/// Reads a `vicemod.json`.
///
/// # Errors
/// Not JSON, `id`, `name` or `version` missing or empty, or an `id` the installer refuses
/// (`install.ps1`: `^[A-Za-z0-9_-]+$`).
pub fn manifest(text: &str) -> Result<Manifest, Error> {
    let j: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(Error::Json)?;
    let s = |k: ViceModKey| {
        j.get(k.as_str())
            .and_then(serde_json::Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .ok_or(Error::Missing(k))
    };
    let id = s(ViceModKey::Id)?;
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
    {
        return Err(Error::Id(id));
    }
    Ok(Manifest {
        id,
        name: s(ViceModKey::Name)?,
        version: s(ViceModKey::Version)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_installer_requires() {
        let m = manifest(
            r#"{"id":"phone-app_1","name":"Phone app","version":"1.0.0","author":"you",
                "game_build":"1.0.2.1","needs":{"vicehook":"0.10.0"}}"#,
        )
        .unwrap();
        assert_eq!(
            (m.id.as_str(), m.name.as_str(), m.version.as_str()),
            ("phone-app_1", "Phone app", "1.0.0")
        );
        assert!(matches!(
            manifest(r#"{"id":"a","name":"b"}"#),
            Err(Error::Missing(ViceModKey::Version))
        ));
        assert!(matches!(
            manifest(r#"{"id":"","name":"b","version":"1"}"#),
            Err(Error::Missing(ViceModKey::Id))
        ));
        assert!(matches!(
            manifest(r#"{"id":"a b","name":"b","version":"1"}"#),
            Err(Error::Id(_))
        ));
        assert!(matches!(manifest("{"), Err(Error::Json(_))));
    }
}
