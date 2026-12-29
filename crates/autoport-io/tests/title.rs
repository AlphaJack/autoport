//! A real title read from the disk, when a local copy is there (not in the repository), so a plain
//! `cargo test` reads none.

use std::path::PathBuf;

use autoport_core::files::Files as _;
use autoport_core::read::title::{EXE, Title, find_title_file};
use autoport_io::Disk;
use vicerpf_cars::{convert::pso_resource, psin::Dict, pso, texttable};

/// Where a local copy of a real title goes, from the crate.
const TEST_TITLE: [&str; 4] = ["..", "..", "target", "title"];

/// The real title's folder; `None`, and the test is skipped, when it has no executable.
fn test_title_dir() -> Option<PathBuf> {
    let dir = TEST_TITLE
        .iter()
        .fold(PathBuf::from(env!("CARGO_MANIFEST_DIR")), |d, c| d.join(c));
    if Disk.is_file(&dir.join(EXE)) {
        Some(dir)
    } else {
        eprintln!("skipped: no title in {}", dir.display());
        None
    }
}

/// Data tables are type 11 (`.zmt`); text tables have a type of their own, so any typed entry is
/// looked at.
fn texttable_like(ty: Option<u8>) -> bool {
    ty.is_some_and(|t| t != 0)
}

/// Every PSO or PSIN data table of `packs.rpf`, `levels.rpf` and `data.rpf` that the local copy
/// holds (sparse copies hold some) comes back byte for byte through vicerpf's XML, and every text
/// table through its texts.
#[test]
fn title_tables_round_trip() {
    let Some(dir) = test_title_dir() else { return };
    let mut t = Title::open(&Disk, &dir).unwrap();
    let (mut n, mut texts) = (0, 0);
    for file in ["packs.rpf", "levels.rpf", "data.rpf"] {
        if find_title_file(&Disk, &dir, file).is_none() {
            continue;
        }
        for (a, e) in t.entries(file).unwrap() {
            if !texttable_like(e.ty) {
                continue;
            }
            // not fetched in a sparse copy
            let Ok(d) = t.read_entry(a, &e) else { continue };
            if let Ok(Some(own)) = texttable::entries(&d) {
                assert!(
                    texttable::apply(&d, &own).unwrap() == d,
                    "{}/{:016x}",
                    t.label(a),
                    e.name
                );
                texts += 1;
                continue;
            }
            // XML text and RBF0 tables are type 11 too
            if e.ty != Some(11) || !(d.starts_with(b"PSIN") || pso_resource(&d)) {
                continue;
            }
            let none = |_: u32| None;
            let Some(x) = pso::to_xml(&d, e.virt, &Dict(&none)).unwrap() else {
                continue;
            };
            assert!(
                pso::apply(&d, e.virt, &x).unwrap() == d,
                "{}/{:016x}",
                t.label(a),
                e.name
            );
            n += 1;
        }
    }
    eprintln!("{n} data tables and {texts} text tables round trip");
}
