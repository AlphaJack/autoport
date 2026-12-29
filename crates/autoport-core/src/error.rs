//! What the modules' error enums share: a file operation that failed, with the file it was on.

use std::path::{Path, PathBuf};
use std::{fmt, io};

/// A file or folder that could not be read, written or made: shown as `<path>: <cause>`.
#[derive(Debug)]
pub struct FileError {
    pub path: PathBuf,
    pub source: io::Error,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// The error of an operation on `path`, for `map_err`: `fs::read(p).map_err(at(p))`.
pub fn at(path: &Path) -> impl FnOnce(io::Error) -> FileError + '_ {
    move |source| FileError {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Debug)]
pub enum HandlingError {
    NoPatch,
    Json(serde_json::Error),
    Vicerpf(anyhow::Error),
}

impl fmt::Display for HandlingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPatch => f.write_str("the copy has no handling patch"),
            Self::Json(e) => write!(f, "the copy's handling patch: {e}"),
            Self::Vicerpf(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for HandlingError {}
