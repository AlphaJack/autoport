//! The byte ranges vise-vfs serves from a package's `ranges/ranges.json` (`vise.byte_ranges.v1`;
//! `plugins/vise-vfs/README.md`, "Byte ranges"): where they are, and what vise-vfs takes.
//!
//! `write/ranges.rs` writes Autoport's own; `read/formats/byte_ranges.rs` reads another package's.

use std::path::Path;

use crate::text::{MIB_SHIFT, dot_or_empty};

/// The package folder vise-vfs reads ranges from.
pub const DIR: &str = "ranges";
/// Its manifest.
pub const MANIFEST: &str = "ranges.json";
pub const SCHEMA: &str = "vise.byte_ranges.v1";
/// vise-vfs's largest data file of one range.
pub const MAX_DATA: usize = 64 << MIB_SHIFT;
/// vise-vfs's budget of range data, all packages together: ranges past it are skipped.
pub const BUDGET: u64 = 512 << MIB_SHIFT;
/// vise-vfs's longest game file path.
pub const MAX_PATH: usize = 250;
/// A texture pool's extension: vise-textures owns its reads, and vise-vfs rejects a manifest naming
/// one.
const POOL: &str = "ttpf";

/// Why vise-vfs serves no ranges of a game file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// A texture pool (`.ttpf`), whose reads vise-textures serves.
    Pool,
    /// A game file path vise-vfs rejects.
    Path,
}

/// Whether vise-vfs serves ranges of game file `file`: not a texture pool, a relative path of at
/// most [`MAX_PATH`] bytes with no drive, empty, `.` or `..` part.
///
/// # Errors
/// Why not.
pub fn check(file: &str) -> Result<(), Refused> {
    if Path::new(file)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(POOL))
    {
        return Err(Refused::Pool);
    }
    let rejected =
        file.len() > MAX_PATH || file.contains(':') || file.split(['/', '\\']).any(dot_or_empty);
    if rejected {
        return Err(Refused::Path);
    }
    Ok(())
}
