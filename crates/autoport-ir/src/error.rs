//! What the modules' error enums share: a file operation that failed, with the file it was on.

use std::io;
use std::path::{Path, PathBuf};

/// A file or folder that could not be read, written or made: shown as `<path>: <cause>`.
#[derive(Debug, thiserror::Error)]
#[error("{}: {source}", .path.display())]
pub struct FileError {
    pub path: PathBuf,
    pub source: io::Error,
}

/// The error of an operation on `path`, for `map_err`: `fs::read(p).map_err(at(p))`.
pub fn at(path: &Path) -> impl FnOnce(io::Error) -> FileError + '_ {
    move |source| FileError {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HandlingError {
    #[error("the copy has no handling patch")]
    NoPatch,
    #[error("the copy's handling patch: {0}")]
    Json(#[source] serde_json::Error),
    #[error("{0:#}")]
    Vicerpf(#[source] anyhow::Error),
}
