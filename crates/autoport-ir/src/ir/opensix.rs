//! An `OpenSix` Lite pack's list, decoded (`read/formats/opensix.rs`).
//!
//! The archive entries it redirects to data appended to a game file, and the entries it adds;
//! `write/rebuild.rs` rebuilds them. Layout: `FORMATS.md`, "`OpenSix` Lite".

use std::path::PathBuf;

/// The pack's list, in its folder.
pub const LIST: &str = "opensix-lite.txt";
/// Bytes of a game file's header kept to check it is the one the pack was made for.
pub const HEADER_LEN: usize = 0x40;

/// One `redirect <archive id> <record at> <row at|-> <record> <kind> <items|->` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// The archive's id (header `+0x10`).
    pub archive: u64,
    pub record_at: u32,
    pub record: Vec<u8>,
    /// Row offset, kind and chunk items; None for an entry stored without chunks.
    pub row: Option<(u32, u8, Vec<u8>)>,
}

/// One `add <archive id> <row kind> <items|-> <column id>=<value> ...` line: a new entry of the
/// archive, its data appended as the redirected ones' is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Add {
    pub archive: u64,
    /// The chunk table's format, 0 for an entry stored without chunks.
    pub kind: u8,
    pub items: Vec<u8>,
    /// Its value of each column it has (`vicerpf_core::rpf::COL_*`), as the table stores it.
    pub values: Vec<(u64, Vec<u8>)>,
}

/// One game file the pack appends to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appended {
    /// The game file, e.g. `levels.rpf`.
    pub file: String,
    /// Its size and first bytes, as the pack was made for.
    pub size: u64,
    pub header: [u8; HEADER_LEN],
    /// Where the appended data starts in it.
    pub at: u64,
    /// The appended data, in parts to read one after the other.
    pub data: Vec<PathBuf>,
}

/// The lines under one `# pack <name>` comment, or the whole list when it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The section's name; for a list without sections, its first comment.
    pub name: Option<String>,
    pub redirects: Vec<Redirect>,
    pub adds: Vec<Add>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lite {
    pub sections: Vec<Section>,
    pub files: Vec<Appended>,
}

impl Lite {
    /// The section named `name`, else the first (a list without sections is one, named by its
    /// first comment).
    #[must_use]
    pub fn section(&self, name: &str) -> Option<&Section> {
        (self.sections.iter())
            .find(|s| s.name.as_deref() == Some(name))
            .or_else(|| self.sections.first())
    }
}
