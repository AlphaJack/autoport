//! What VISE asks of Autoport's package: its id, its files, and the model ids its menu takes.

use std::path::PathBuf;

pub mod changeset;

/// The package's folder name and `vise.mod.json` id.
pub const ID: &str = "autoport";
/// A model's texture list's extension: `<model>.needs`.
pub const NEEDS: &str = "needs";
/// The extension of a new model's donor, whose texture list it takes: `<model>.like`.
///
/// One line, a stock model's name or `0x` and its 16 hex digit key (VISE 1.2.5, vise-vfs
/// `stream_like.hpp`).
pub const LIKE: &str = "like";
/// The models a `.needs` or `.like` sidecar goes beside.
pub const SIDECAR_MODELS: [&str; 3] = ["zft", "zdr", "zdd"];
/// One file of Autoport's VISE package: where it comes from, and its path inside the package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub src: PathBuf,
    pub rel: String,
}

/// The longest id the menu takes.
pub const MAX_ID: usize = 48;

/// Whether VISE's menu takes `id` as a model id: 1 to 48 bytes of `[a-z0-9_]`.
#[must_use]
pub fn valid(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_'))
}
