//! The cache folder: archives unpacked and files rebuilt from the title live under it.
//!
//! A type of its own, so a function that takes it and another folder can't have the two swapped.

use std::ops::Deref;
use std::path::Path;

/// The cache folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cache<'a>(pub &'a Path);

impl Deref for Cache<'_> {
    type Target = Path;

    fn deref(&self) -> &Path {
        self.0
    }
}
