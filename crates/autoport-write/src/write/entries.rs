//! One file per game entry among the package's streamed files.
//!
//! vise-vfs takes a file of a `stream/` folder as the game entry its name stands for: `0x` and 16
//! hex digits is the entry's number, any other name the entry whose number is the name hash of its
//! stem (lowercase, up to the last `.`). Of two files of one entry and type it keeps the first by
//! path and skips the other ("stem collision", `stream_index.hpp`), whatever the order of the packs.
//! Packs ship whole copies of the same tables (the Golf R Mk7.5 its `common_vehicle.zmt`, the M2's
//! recipe the same entry, built as `0xd5ad9b21ad36303a.zmt`), and Autoport's own shared tables
//! (`_shared`, `_tables`) replace entries packs ship too. [`one_each`] keeps the first file of
//! each entry, Autoport's own before the packs', the packs' in priority order, and leaves the
//! rest out with a line each. Vehicle catalogues are left to the package, which takes the records
//! each adds and keeps one whole (`package.rs`).
//!
//! The game registers the tables of `vehicle_metadata.rpf` by name, and vise-vfs finds no slot for
//! a file named by their number ("no stock asset of this type has this number"); the same was seen
//! for the compact class sheet. A file named by the number of a table whose name Autoport knows is
//! staged by that name.

use std::collections::{BTreeMap, BTreeSet};

use crate::write::catalogue;
use autoport_ir::hash::name_hash;
use autoport_ir::text::HEX;
use autoport_ir::vise::Staged;
use autoport_ir::vise::{LIKE, NEEDS};

/// The tables whose names Autoport knows: a file named by one's number is staged by its name.
const NAMED: [&str; 4] = [
    catalogue::NAME,
    "vehiclecontent",
    "common_vehicle",
    "vehicles_cars_compact",
];
/// The type of the tables in [`NAMED`].
const TABLE: &str = "zmt";
/// The package folder vise-vfs streams files from.
const STREAM: &str = "stream";
/// A folder of new entries: vise-vfs adds its files, so they keep their names.
const ADDON: &str = "addon";
/// Types vise-vfs does not stream: notes it ignores, and the sidecars it reads beside a model.
const NOT_STREAMED: [&str; 5] = ["txt", "md", "ini", NEEDS, LIKE];
/// Hex digits of an entry's number in a file name (`0x` before them).
const NUMBER_DIGITS: usize = 16;

/// The entry vise-vfs takes the file at `rel` (a path in the package) as: its number and type,
/// lowercase. `None` for a file it does not stream.
#[must_use]
pub fn entry_of(rel: &str) -> Option<(u64, String)> {
    let (top, rest) = rel.split_once('/')?;
    if !top.eq_ignore_ascii_case(STREAM) {
        return None;
    }
    let leaf = rest.rsplit('/').next().unwrap_or(rest).to_ascii_lowercase();
    let (stem, ext) = leaf.rsplit_once('.')?;
    if stem.is_empty() || ext.is_empty() || NOT_STREAMED.contains(&ext) {
        return None;
    }
    Some((
        number(stem).unwrap_or_else(|| name_hash(stem)),
        ext.to_owned(),
    ))
}

/// The number a stem `0x<16 hex digits>` (lowercase) stands for; `None` for 0, which stands for
/// none.
fn number(stem: &str) -> Option<u64> {
    let digits = stem
        .strip_prefix("0x")
        .filter(|d| d.len() == NUMBER_DIGITS && d.bytes().all(|b| b.is_ascii_hexdigit()))?;
    u64::from_str_radix(digits, HEX).ok().filter(|&n| n != 0)
}

/// `rel` with its file name, `0x<number>.zmt` of a table in [`NAMED`], as that table's name; `None`
/// for any other file, or one in an `addon/` folder.
fn by_name(rel: &str) -> Option<String> {
    let (dir, leaf) = rel.rsplit_once('/')?;
    let parent = dir.rsplit('/').next().unwrap_or(dir);
    if parent.eq_ignore_ascii_case(ADDON) || entry_of(rel).is_none() {
        return None;
    }
    let (stem, ext) = leaf.rsplit_once('.')?;
    if !ext.eq_ignore_ascii_case(TABLE) {
        return None;
    }
    let key = number(&stem.to_ascii_lowercase())?;
    let name = NAMED.iter().find(|n| name_hash(n) == key)?;
    Some(format!("{dir}/{name}.{TABLE}"))
}

/// What [`one_each`] keeps, and lines for the log.
#[derive(Debug, Default)]
pub struct OneEach {
    pub files: Vec<Staged>,
    pub log: Vec<String>,
}

/// `files` (the packs' in priority order) with one file per entry vise-vfs streams.
///
/// Those at the places `own` (Autoport's shared tables) come first, then the first; each other is
/// left out, with a line. Vehicle catalogues all stay, for the package to take their rows. A file
/// named by the number of a table whose name Autoport knows is staged by that name.
#[must_use]
pub fn one_each(files: Vec<Staged>, own: &BTreeSet<&str>) -> OneEach {
    let register = name_hash(catalogue::NAME);
    let rels: BTreeSet<String> = files.iter().map(|f| f.rel.to_ascii_lowercase()).collect();
    let one = |rel: &str| entry_of(rel).filter(|(key, _)| *key != register);
    let mut kept: BTreeMap<(u64, String), String> = BTreeMap::new();
    for f in files.iter().filter(|f| own.contains(f.rel.as_str())) {
        if let Some(entry) = one(&f.rel) {
            kept.entry(entry).or_insert_with(|| f.rel.clone());
        }
    }
    let mut out = OneEach::default();
    for mut f in files {
        if let Some(entry) = one(&f.rel) {
            let first = kept.entry(entry).or_insert_with(|| f.rel.clone());
            if *first != f.rel {
                out.log.push(format!(
                    "{}: left out; vise-vfs takes it as the same game entry as {first}, which loads",
                    f.rel
                ));
                continue;
            }
        }
        // not over a file of that name beside it
        if let Some(rel) = by_name(&f.rel).filter(|r| !rels.contains(&r.to_ascii_lowercase())) {
            out.log.push(format!(
                "{}: staged as {rel}; the game finds that table by its name",
                f.rel
            ));
            f.rel = rel;
        }
        out.files.push(f);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn staged(rel: &str) -> Staged {
        Staged {
            src: rel.into(),
            rel: rel.to_owned(),
            pack: None,
        }
    }

    #[test]
    fn a_file_stands_for_an_entry_by_its_number_or_name() {
        let register = 0x6c51_5f36_5f7b_df08;
        assert_eq!(
            entry_of("stream/a/lights_and_vehicleinfo.zmt"),
            Some((register, "zmt".to_owned()))
        );
        assert_eq!(
            entry_of("stream/b/0x6C515F365F7BDF08.ZMT"),
            Some((register, "zmt".to_owned()))
        );
        assert_eq!(
            entry_of("stream/a/x.y.zft"),
            Some((name_hash("x.y"), "zft".to_owned()))
        );
        for rel in [
            "textures/a/x.dgtex",
            "stream/a/x.zft.needs",
            "stream/a/x.zft.like",
            "stream/a/readme.txt",
            "stream/a/noext",
            "tables/tables.json",
        ] {
            assert_eq!(entry_of(rel), None, "{rel}");
        }
        assert_eq!(number("0x0000000000000000"), None);
        assert_eq!(number("0x+123456789abcdef"), None);
        assert_eq!(number("0x123"), None);
    }

    /// The Golf R's `common_vehicle.zmt` and the M2's `0xd5ad9b21ad36303a.zmt`: the first pack's
    /// loads; Autoport's own shared table before both. Their catalogues stay for the package.
    #[test]
    fn the_first_file_of_an_entry_loads() {
        let files = vec![
            staged("stream/golf/golf-r/common_vehicle.zmt"),
            staged("stream/golf/golf-r/vehicles_cars_compact.zmt"),
            staged("stream/golf/golf-r/akane.zft"),
            staged("stream/m2/0xd5ad9b21ad36303a.zmt"),
            staged("stream/m2/0xd5ad9b21ad36303a.zmt.needs"),
            staged("stream/_shared/0x92769c3150ab96c9.zmt"),
            staged("stream/golf/golf-r/lights_and_vehicleinfo.zmt"),
            staged("stream/m2/0x6c515f365f7bdf08.zmt"),
        ];
        let own = BTreeSet::from(["stream/_shared/0x92769c3150ab96c9.zmt"]);
        let got = one_each(files, &own);
        let rels: Vec<&str> = got.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(
            rels,
            [
                "stream/golf/golf-r/common_vehicle.zmt",
                "stream/golf/golf-r/akane.zft",
                "stream/m2/0xd5ad9b21ad36303a.zmt.needs",
                "stream/_shared/vehicles_cars_compact.zmt",
                "stream/golf/golf-r/lights_and_vehicleinfo.zmt",
                "stream/m2/lights_and_vehicleinfo.zmt",
            ]
        );
        assert_eq!(
            got.log,
            [
                "stream/golf/golf-r/vehicles_cars_compact.zmt: left out; vise-vfs takes it as the same game entry as stream/_shared/0x92769c3150ab96c9.zmt, which loads",
                "stream/m2/0xd5ad9b21ad36303a.zmt: left out; vise-vfs takes it as the same game entry as stream/golf/golf-r/common_vehicle.zmt, which loads",
                "stream/_shared/0x92769c3150ab96c9.zmt: staged as stream/_shared/vehicles_cars_compact.zmt; the game finds that table by its name",
                "stream/m2/0x6c515f365f7bdf08.zmt: staged as stream/m2/lights_and_vehicleinfo.zmt; the game finds that table by its name",
            ]
        );
    }

    /// The M2's tables alone, built by number: staged by the names the game finds them by.
    #[test]
    fn a_known_table_named_by_its_number_is_staged_by_its_name() {
        let files = vec![
            staged("stream/m2/0x6c515f365f7bdf08.zmt"),
            staged("stream/m2/0xd5ad9b21ad36303a.zmt"),
            staged("stream/m2/0x0123456789abcdef.zmt"),
            staged("stream/m2/addon/0xd5ad9b21ad36303a.zmt"),
        ];
        let got = one_each(files, &BTreeSet::new());
        let rels: Vec<&str> = got.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(
            rels,
            [
                "stream/m2/lights_and_vehicleinfo.zmt",
                "stream/m2/common_vehicle.zmt",
                "stream/m2/0x0123456789abcdef.zmt",
            ]
        );
        assert_eq!(got.log.len(), 3);
        assert!(got.log[2].starts_with("stream/m2/addon/0xd5ad9b21ad36303a.zmt: left out;"));
    }
}
