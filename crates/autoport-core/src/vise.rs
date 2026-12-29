//! What VISE asks of Autoport's package: its id, and the model ids its menu takes.

/// The package's folder name and `vise.mod.json` id.
pub const ID: &str = "autoport";
/// A model's texture list's extension: `<model>.needs`.
pub const NEEDS: &str = "needs";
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
