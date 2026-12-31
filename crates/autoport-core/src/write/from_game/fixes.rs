//! Car fixes of `OpenSix` Lite packs (`Format::OpenSixFix`): each section of a fix's list is paired
//! with the same section of the pack it fixes, whose data its DFX2 edits change. That one is set
//! aside; the fix is built over its data and loads in its place.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Error;
use crate::files::Files;
use crate::model::{Component, Format, Pack, Refusal, Support};
use crate::read::formats::dfx2;
use crate::read::formats::opensix::{self, Appended, Lite, Section};
use crate::write::rebuild::FileEdits;

/// The pack a fix is built over: the folder of its list, and the folder holding the archive it
/// came from (where its data may be).
pub(super) struct Base {
    dir: PathBuf,
    outer: Option<PathBuf>,
}

/// The pack each fix is built over, by the fix's folder and section.
pub(super) type Bases = BTreeMap<(PathBuf, String), Base>;

/// What a section changes: its redirects' archives and records, and how many entries it adds. A
/// fix's section and the pack's it fixes change the same, at other places of the data.
fn changes(s: &Section) -> (BTreeSet<(u64, u32)>, usize) {
    let redirects = s
        .redirects
        .iter()
        .map(|r| (r.archive, r.record_at))
        .collect();
    (redirects, s.adds.len())
}

/// The waiting `OpenSix` Lite component of `packs` that fix `fix` (its folder and section) is for:
/// the same section's changes, with data for every game file it has edits of.
fn base_of(fs: &dyn Files, packs: &[Pack], fix: &Component) -> Option<((usize, usize), Base)> {
    let lite = opensix::read_list(fs, &fix.path).ok()?;
    let want = changes(lite.section(&fix.label)?);
    let stems: Vec<String> = dfx2::files(fs, &fix.path).into_keys().collect();
    for (p, pack) in packs.iter().enumerate() {
        for (i, c) in pack.components.iter().enumerate() {
            let waits = matches!(c.support, Support::Planned(_));
            if c.format != Format::OpenSixLite || c.label != fix.label || !waits {
                continue;
            }
            let Ok(base) = opensix::read(fs, &c.path, c.outer.as_deref()) else {
                continue;
            };
            let has = |stem: &String| {
                (base.files.iter()).any(|f| f.file.strip_suffix(".rpf") == Some(stem.as_str()))
            };
            let same = base.section(&c.label).is_some_and(|s| changes(s) == want);
            if stems.iter().all(has) && same {
                let at = Base {
                    dir: c.path.clone(),
                    outer: c.outer.clone(),
                };
                return Some(((p, i), at));
            }
        }
    }
    None
}

/// Pairs each waiting fix of `packs` with the pack it fixes, which is set aside. A fix with none is
/// refused. Lines for the log.
pub(super) fn pair(fs: &dyn Files, packs: &mut [Pack]) -> (Bases, Vec<String>) {
    let mut bases = Bases::new();
    let mut log = Vec::new();
    let fixes: Vec<(usize, usize)> = (packs.iter().enumerate())
        .flat_map(|(p, pack)| {
            (pack.components.iter().enumerate())
                .filter(|(_, c)| {
                    c.format == Format::OpenSixFix && matches!(c.support, Support::Planned(_))
                })
                .map(move |(i, _)| (p, i))
        })
        .collect();
    for (p, i) in fixes {
        let fix = &packs[p].components[i];
        let by = format!("{} / {}", packs[p].id, fix.label);
        let key = (fix.path.clone(), fix.label.clone());
        if let Some(((bp, bi), base)) = base_of(fs, packs, fix) {
            let id = packs[bp].id.clone();
            let set_aside = &mut packs[bp].components[bi];
            set_aside.support = Support::Refused(Refusal::Fixed(by.clone()));
            log.push(format!(
                "{id} / {}: set aside: its car fix {by} loads in its place",
                set_aside.label
            ));
            bases.insert(key, base);
        } else {
            let stems = dfx2::files(fs, &key.0).into_keys().collect();
            let e = Error::NotFixed(stems);
            log.push(format!("{by}: not built: {e}"));
            packs[p].components[i].support = Support::Refused(e.into());
        }
    }
    (bases, log)
}

/// What an `OpenSix` Lite component is rebuilt from: its list, the data appended to each game
/// file, and the edits of that data. A fix's data is the pack's it fixes (`bases`), with its edits.
pub(super) fn inputs(
    fs: &dyn Files,
    c: &Component,
    bases: &Bases,
) -> Result<(Lite, Vec<Appended>, Vec<FileEdits>), Error> {
    if c.format != Format::OpenSixFix {
        let mut lite = opensix::read(fs, &c.path, c.outer.as_deref()).map_err(Error::OpenSix)?;
        let files = std::mem::take(&mut lite.files);
        return Ok((lite, files, Vec::new()));
    }
    let key = (c.path.clone(), c.label.clone());
    let base = bases.get(&key).ok_or_else(|| Error::NotFixed(Vec::new()))?;
    let lite = opensix::read_list(fs, &c.path).map_err(Error::OpenSix)?;
    let data = opensix::read(fs, &base.dir, base.outer.as_deref()).map_err(Error::OpenSix)?;
    Ok((lite, data.files, edits(fs, &c.path)?))
}

/// The edits in `dir`, by the game file whose appended data they change.
fn edits(fs: &dyn Files, dir: &Path) -> Result<Vec<FileEdits>, Error> {
    let mut out = Vec::new();
    for (stem, parts) in dfx2::files(fs, dir) {
        let edits = dfx2::read(fs, &parts).map_err(Error::Dfx2)?;
        out.push(FileEdits {
            file: format!("{stem}.rpf"),
            parts,
            edits,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;
    use crate::files::Memory;

    /// A list of one section, `one`, redirecting the record at `record_at` of archive `AB`.
    fn list(record_at: &str, record: u8) -> String {
        let record = format!("{record:02x}").repeat(20);
        format!("# pack one\nredirect 00000000000000AB {record_at} - {record} 03 -\n")
    }

    /// Edits of no block.
    fn no_edits() -> Vec<u8> {
        let d = b"DFX2\0\0\0\0";
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(d).unwrap();
        let mut out = 8u32.to_le_bytes().to_vec();
        out.extend(z.finish().unwrap());
        out
    }

    /// A fix goes with the pack of the same entries that has the data its edits change, which is
    /// set aside; a fix of other entries has none and is refused.
    #[test]
    fn a_fix_is_paired_with_the_pack_it_fixes() {
        let host = Memory::new();
        let (base, fix) = (Path::new("base"), Path::new("fix"));
        host.put(&base.join(opensix::LIST), list("10", 1));
        let mut meta = vec![0u8; 0xA8];
        meta[..8].copy_from_slice(b"O6LITE1\0");
        meta[8..16].copy_from_slice(&0x5000u64.to_le_bytes());
        meta[0x18..0x20].copy_from_slice(&0x4000u64.to_le_bytes());
        host.put(&base.join("levels.o6meta"), meta);
        host.put(&base.join("levels.o6tail"), [0u8; 16]);
        host.put(&fix.join(opensix::LIST), list("10", 2));
        host.put(&fix.join("edits-1.bin"), no_edits());
        let comp = |format, dir: &Path| {
            let mut c = Component::new(format, dir.to_path_buf(), "one");
            c.support = Support::Planned("built at start");
            c
        };
        let pack = |id: &str, c| Pack {
            id: id.into(),
            root: PathBuf::from(id),
            components: vec![c],
            skipped: Vec::new(),
            errors: Vec::new(),
        };
        let packs = || {
            vec![
                pack("base", comp(Format::OpenSixLite, base)),
                pack("fix", comp(Format::OpenSixFix, fix)),
            ]
        };
        let mut found = packs();
        let (bases, log) = pair(&host, &mut found);
        assert_eq!(
            found[0].components[0].support,
            Support::Refused(Refusal::Fixed("fix / one".into()))
        );
        assert_eq!(
            log,
            ["base / one: set aside: its car fix fix / one loads in its place"]
        );
        let (lite, files, edits) = inputs(&host, &found[1].components[0], &bases).unwrap();
        assert_eq!(lite.sections[0].redirects[0].record, [2; 20]);
        assert_eq!(files[0].data, [base.join("levels.o6tail")]);
        assert_eq!(
            (edits[0].file.as_str(), edits[0].edits.is_empty()),
            ("levels.rpf", true)
        );
        host.put(&fix.join(opensix::LIST), list("24", 2));
        let mut other = packs();
        let (bases, _) = pair(&host, &mut other);
        assert!(bases.is_empty());
        assert_eq!(
            other[0].components[0].support,
            Support::Planned("built at start")
        );
        let Support::Refused(why) = &other[1].components[0].support else {
            panic!("the fix is not refused")
        };
        assert!(why.to_string().contains("(levels.o6tail)"), "{why}");
    }
}
