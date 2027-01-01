//! A Vehicle Forge package update, decoded from its `manifest.json` (`read/forge/update.rs`): Kagasaki's
//! Lamborghini Revuelto C69, which updates the installed C41 add-on in place. It names the package it
//! updates only by the car's model name and the SHA-256 of that package's files; `load/forge_update.rs`
//! pairs it with that package and reads its models over the package's. `FORMATS.md`, "Vehicle Forge".

use std::path::PathBuf;

use crate::text::SHA_LEN;

/// A SHA-256.
pub type Sha = [u8; SHA_LEN];

/// One file of the package it updates, by its path below the package's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Its path below the package's folder, a component each (`addon`, `<car>.zft`).
    pub at: Vec<String>,
    /// Its SHA-256 in the package it updates.
    pub old: Sha,
    /// Its SHA-256 once updated (the same as `old` for a file it keeps).
    pub new: Sha,
    /// The update's own file that replaces it, below the update's folder, when it changes.
    pub payload: Option<Vec<String>>,
}

/// One whole file of a variant of the package's prepared install, and its XOR patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patched {
    /// Its path below the variant's folder, a component each (`mods`, `platform`, `data`,
    /// `vehiclehandling.zmt`).
    pub at: Vec<String>,
    pub old: Sha,
    pub new: Sha,
    pub new_length: u64,
    /// The patch's length once inflated: the longer of the file's two lengths.
    pub length: u64,
    /// The patch (zlib), below the update's folder.
    pub delta: Vec<String>,
    /// The SHA-256 of the patch as shipped.
    pub delta_sha: Sha,
}

/// One variant of the package's prepared install (`registry/<name>/`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub name: String,
    pub files: Vec<Patched>,
    /// The lamps of the car's catalogue record the update adds (`new_report` over `old_report`).
    pub lamps_added: Vec<String>,
}

/// A package update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeUpdate {
    /// The update's folder (where its `manifest.json` is).
    pub dir: PathBuf,
    /// The car's model name, the package's `name`.
    pub model: String,
    pub assets: Vec<Asset>,
    /// The SHA-256 of the prepared install's audio metadata, kept as it is.
    pub audio: Sha,
    pub variants: Vec<Variant>,
}
