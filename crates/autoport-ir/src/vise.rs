//! What VISE asks of Autoport's package: its id, its files, and the model ids its menu takes.

use std::path::PathBuf;

pub mod changeset;
pub mod ranges;

/// The shared package's folder name and `vise.mod.json` id: what can only exist once among the
/// packs' packages ([`package_ids`]).
pub const ID: &str = "autoport";
/// What starts the id (and folder name) of a pack's package: `autoport-<slug>` ([`package_ids`]).
pub const PACK_PREFIX: &str = "autoport-";
/// VISE's longest package id (`vise.mod.v1`: `[A-Za-z0-9][A-Za-z0-9._-]{0,63}`).
pub const MAX_PACKAGE_ID: usize = 64;
/// Hex digits of a pack id's hash that tell apart packs whose names clean up alike.
const ID_HASH: usize = 8;
/// The end of a package id when nothing of the pack's name is left.
const NO_SLUG: &str = "pack";

/// The archive extensions a pack's name is taken without.
const ARCHIVE_EXTENSIONS: [&str; 3] = ["zip", "7z", "rar"];

/// A pack's name without its archive extension (any case), and whether it had one.
#[must_use]
pub fn without_extension(id: &str) -> (&str, bool) {
    id.rsplit_once('.')
        .filter(|(stem, ext)| {
            !stem.is_empty()
                && !stem.ends_with('/')
                && ARCHIVE_EXTENSIONS
                    .iter()
                    .any(|a| ext.eq_ignore_ascii_case(a))
        })
        .map_or((id, false), |(stem, _)| (stem, true))
}

/// A pack's name as the end of its package id: without its archive extension, lowercase, each run
/// of characters other than `a`-`z` and `0`-`9` one `-`, none at either end, and without a leading
/// `autoport-`, so a pack's package dropped in as a pack keeps its id; [`NO_SLUG`] when nothing is
/// left.
fn slug(pack_id: &str) -> String {
    let (name, _) = without_extension(pack_id);
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let mut s = out.trim_end_matches('-');
    while let Some(rest) = s.strip_prefix(PACK_PREFIX) {
        s = rest;
    }
    if s.is_empty() || s == ID {
        NO_SLUG.to_owned()
    } else {
        s.to_owned()
    }
}

/// `slug` cut to `len` bytes (it is ASCII), without a `-` at its end.
fn cut(slug: &str, len: usize) -> &str {
    slug.get(..len.min(slug.len()))
        .unwrap_or(slug)
        .trim_end_matches('-')
}

/// The package id, and folder name, of each of `packs` (pack ids).
///
/// `autoport-<slug>`, within VISE's [`MAX_PACKAGE_ID`] bytes: the slug is the pack's name without
/// its archive extension, lowercase, each run of characters other than `a`-`z` and `0`-`9` one `-`,
/// without a leading `autoport-`. The same pack gets the same id at every start; packs whose names
/// clean up alike each get `-` and 8 hex digits of the hash of their id.
#[must_use]
pub fn package_ids(packs: &[&str]) -> Vec<String> {
    let room = MAX_PACKAGE_ID - PACK_PREFIX.len();
    let slugs: Vec<String> = packs
        .iter()
        .map(|p| cut(&slug(p), room).to_owned())
        .collect();
    let mut seen: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for s in &slugs {
        *seen.entry(s.as_str()).or_default() += 1;
    }
    packs
        .iter()
        .zip(&slugs)
        .map(|(pack, s)| {
            if seen.get(s.as_str()).copied().unwrap_or(0) > 1 {
                let h = crate::hash::murmur3_x64_128(pack.as_bytes()).0;
                let hex = format!("{h:016x}");
                let short = cut(s, room - 1 - ID_HASH);
                format!("{PACK_PREFIX}{short}-{}", &hex[..ID_HASH])
            } else {
                format!("{PACK_PREFIX}{s}")
            }
        })
        .collect()
}

/// Whether `name` is the folder of a package Autoport writes: [`ID`], or [`PACK_PREFIX`] and more.
#[must_use]
pub fn is_package(name: &str) -> bool {
    name == ID
        || name
            .strip_prefix(PACK_PREFIX)
            .is_some_and(|s| !s.is_empty())
}
/// A model's texture list's extension: `<model>.needs`.
pub const NEEDS: &str = "needs";
/// The extension of a new model's donor, whose texture list it takes: `<model>.like`.
///
/// One line, a stock model's name or `0x` and its 16 hex digit key (vise-vfs
/// `stream_like.hpp`).
pub const LIKE: &str = "like";
/// The models a `.needs` or `.like` sidecar goes beside.
pub const SIDECAR_MODELS: [&str; 3] = ["zft", "zdr", "zdd"];
/// One file of Autoport's VISE packages: where it comes from, its path inside the package, and the
/// pack whose package it goes in (`None`: the shared package, [`ID`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Staged {
    pub src: PathBuf,
    pub rel: String,
    pub pack: Option<String>,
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
/// Where the rebuilt vehicle catalogue goes in the package (a stock name: vise-vfs replaces it).
/// s21 cars' table is staged at the same path; the catalogue, built over it, takes its place.
pub const CATALOGUE: &str = "stream/_shared/lights_and_vehicleinfo.zmt";

/// The package folder of vise-vfs's patches (`.vpatch.json`, `preset.json`), read to a depth of
/// four folders below it.
pub const PATCHES: &str = "patches";

/// The kinds of file [`model_len`] groups by model: models, their textures and sidecars.
const MODEL_KINDS: [&str; 8] = ["zft", "ztd", "zdr", "zdd", "zbft", "dgtex", NEEDS, LIKE];

/// How long the name of the model is that the file `name` is part of: up to its first `.`, less
/// a level of detail (`_hi`, `_mid`, `+hi`). `None` for a file of another kind (a table).
#[doc(hidden)]
#[must_use]
pub fn model_len(name: &str) -> Option<usize> {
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
#[doc(hidden)]
#[must_use]
pub fn short_folder(pack_id: &str) -> String {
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

    #[test]
    fn package_ids_are_vise_ids_one_a_pack() {
        let ids = package_ids(&[
            "BMW M4 (G82) by Kagasaki.zip",
            "golf.7z",
            "golf",
            "autoport-golf-r.zip",
            "___",
            &"x".repeat(100),
        ]);
        assert_eq!(ids[0], "autoport-bmw-m4-g82-by-kagasaki");
        assert!(
            ids[1].starts_with("autoport-golf-")
                && ids[1].len() == "autoport-golf-".len() + ID_HASH
        );
        assert!(ids[2].starts_with("autoport-golf-") && ids[1] != ids[2]);
        assert_eq!(ids[3], "autoport-golf-r");
        assert_eq!(ids[4], "autoport-pack");
        assert_eq!(ids[5].len(), MAX_PACKAGE_ID);
        for id in &ids {
            assert!(is_package(id), "{id}");
            assert!(id.len() <= MAX_PACKAGE_ID);
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            );
            assert!(!id.ends_with('-'));
        }
        assert_eq!(
            package_ids(&["golf.7z", "golf"]),
            package_ids(&["golf.7z", "golf"])
        );
        assert!(is_package(ID) && !is_package("autoport-") && !is_package("autoportx"));
    }
}
