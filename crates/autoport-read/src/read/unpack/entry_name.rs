//! The names of an archive's entries, which are untrusted: only plain relative paths are written.

use std::path::{Component as PathPart, Path, PathBuf};

use super::Error;

/// Only plain names: no root, no `..`, no drive.
pub(super) fn safe_relative(p: &Path) -> bool {
    p.components().all(|c| matches!(c, PathPart::Normal(_))) && p.components().next().is_some()
}

/// A checked relative path of an entry named `name`.
pub(super) fn checked(name: &str, rel: PathBuf) -> Result<PathBuf, Error> {
    if !safe_relative(&rel) || name.split(['/', '\\']).any(|p| p == "..") {
        return Err(Error::UnsafeName(name.to_owned()));
    }
    Ok(rel)
}
