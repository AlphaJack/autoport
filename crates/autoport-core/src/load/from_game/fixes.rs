//! Car fixes of `OpenSix` Lite packs (`Format::OpenSixFix`): each section of a fix's list is paired
//! with the same section of the pack it fixes, whose data its DFX2 edits change. That one is set
//! aside; the fix is built over its data (`read::from_game::inputs`) and loads in its place.

use autoport_ir::files::Files;
use autoport_ir::ir::Format;
use autoport_read::model::{Pack, Refusal, Support};
use autoport_read::read::from_game::{Bases, Error, base_of, fixed_stems};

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
            let e = Error::NotFixed(fixed_stems(fs, &key.0));
            log.push(format!("{by}: not built: {e}"));
            packs[p].components[i].support = Support::Refused(e.into());
        }
    }
    (bases, log)
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use std::path::{Path, PathBuf};

    use super::*;
    use autoport_ir::files::Memory;
    use autoport_read::model::Component;
    use autoport_read::read::formats::opensix;
    use autoport_read::read::from_game::inputs;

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
            (edits[0].file.as_str(), edits[0].edits.blocks.is_empty()),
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
