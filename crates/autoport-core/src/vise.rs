//! What VISE asks of Autoport's package: its id, its files, and the model ids its menu takes.

use std::path::PathBuf;

pub mod changeset;
pub mod ranges;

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

/// Where rebuilt files for vise-vfs's loose mount go, in a rebuilt folder and in the package.
pub const OVERRIDES: &str = "overrides";
/// The game folder's mount under vise-vfs [`OVERRIDES`] (`g:/common.rpf`).
pub const GAME_MOUNT: &str = "g";
/// Where the rebuilt vehicle catalogue goes in the package (a stock name: vise-vfs replaces it).
/// s21 cars' table is staged at the same path; the catalogue, built over it, takes its place.
pub const CATALOGUE: &str = "stream/_shared/lights_and_vehicleinfo.zmt";

/// The game file a package path stages whole, rebuilt (`overrides/g/common.rpf`: `common.rpf`).
#[must_use]
pub fn whole_file(rel: &str) -> Option<&str> {
    rel.strip_prefix(OVERRIDES)?
        .strip_prefix('/')?
        .strip_prefix(GAME_MOUNT)?
        .strip_prefix('/')
}
/// The package folder of vise-vfs's patches (`.vpatch.json`, `preset.json`), read to a depth of
/// four folders below it.
pub const PATCHES: &str = "patches";

/// The kinds of file [`model_len`] groups by model: models, their textures and sidecars.
const MODEL_KINDS: [&str; 8] = ["zft", "ztd", "zdr", "zdd", "zbft", "dgtex", NEEDS, LIKE];

/// How long the name of the model is that the file `name` is part of: up to its first `.`, less
/// a level of detail (`_hi`, `_mid`, `+hi`). `None` for a file of another kind (a table).
pub(crate) fn model_len(name: &str) -> Option<usize> {
    let (stem, _) = name.split_once('.')?;
    let ext = name.rsplit('.').next()?;
    if !MODEL_KINDS.iter().any(|k| ext.eq_ignore_ascii_case(k)) {
        return None;
    }
    let base = ["_hi", "_mid", "+hi"]
        .iter()
        .find_map(|lod| stem.strip_suffix(lod))
        .unwrap_or(stem);
    (!base.is_empty()).then_some(base.len())
}

/// Letters of a pack's name in its folder's name.
const FOLDER_SLUG: usize = 16;

/// A short folder name per pack (VISE skips files whose path passes 250 bytes): the first letters
/// of the pack's settings key and its hash.
pub(crate) fn short_folder(pack_id: &str) -> String {
    let key = pack_stem(pack_id);
    let key = key.trim_start_matches("pack_");
    let (slug, hash) = key.rsplit_once('_').unwrap_or(("", key));
    let slug: String = slug.chars().take(FOLDER_SLUG).collect();
    format!("{}_{hash}", slug.trim_end_matches('_'))
}

/// Letters of a pack's name in its stem, at most.
const KEY_SLUG: usize = 48;

/// One pack's stem, stable across launches: the name in plain letters, cut short, and part of its
/// hash so two names that clean up alike still differ.
fn pack_stem(pack_id: &str) -> String {
    let mut slug = String::new();
    for c in pack_id.chars().flat_map(char::to_lowercase) {
        let c = if c.is_ascii_alphanumeric() { c } else { '_' };
        if !(c == '_' && (slug.is_empty() || slug.ends_with('_'))) {
            slug.push(c);
        }
        if slug.len() >= KEY_SLUG {
            break;
        }
    }
    let slug = slug.trim_end_matches('_');
    let [b0, b1, b2, b3, ..] = crate::hash::murmur3_x64_128(pack_id.as_bytes())
        .0
        .to_le_bytes();
    let h = u32::from_le_bytes([b0, b1, b2, b3]);
    format!("pack_{slug}_{h:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_stems() {
        let k = pack_stem("BMW M4 (G82) by Kagasaki.zip");
        assert!(k.starts_with("pack_bmw_m4_g82_by_kagasaki_zip_"), "{k}");
        assert!(k.len() <= 128);
        assert_ne!(pack_stem("a b"), pack_stem("a_b"));
        assert_eq!(pack_stem("x"), pack_stem("x"));
    }
}
