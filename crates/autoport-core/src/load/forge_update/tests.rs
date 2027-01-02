use std::path::{Path, PathBuf};

use autoport_testkit::forge_update::{Sample, rel, sample};

use super::*;
use autoport_ir::files::Memory;
use autoport_read::read::scan::scan;

/// A model's bytes: a resource header and its name.
fn model(name: &str) -> Vec<u8> {
    [b"RSC8".as_slice(), name.as_bytes()].concat()
}

fn put(host: &Memory, dir: &Path, files: &[(PathBuf, Vec<u8>)]) {
    for (at, b) in files {
        host.put(&dir.join(at), b.clone());
    }
}

/// The packs `base` (when given) and `update` of `s`, scanned.
fn scanned(host: &Memory, s: &Sample, base: Option<&str>) -> Vec<Pack> {
    let mut out = Vec::new();
    if let Some(id) = base {
        put(host, Path::new(id), &s.base);
        out.push(scan(host, id, Path::new(id)));
    }
    put(host, Path::new("c69"), &s.update);
    out.push(scan(host, "c69", Path::new("c69")));
    out
}

/// The update's car, the last pack's.
fn update_of(packs: &[Pack]) -> &Component {
    let pack = packs.last().unwrap();
    let [c] = pack.components.as_slice() else {
        panic!("{:?}", pack.components)
    };
    c
}

#[test]
fn an_update_goes_over_its_package() {
    let host = Memory::new();
    let s = sample("rcar", model).unwrap();
    let mut packs = scanned(&host, &s, Some("c41"));
    assert!(update_of(&packs).update.is_some());
    assert!(packs[0].components[0].update.is_none());
    pair(&host, &mut packs);
    let by = Support::Refused(Refusal::Updates("c41 / rcar".into()));
    assert_eq!(update_of(&packs).support, by);
    let base = &packs[0].components[0];
    assert!(
        matches!(base.support, Support::Planned(_)),
        "{:?}",
        base.support
    );
    assert_eq!(
        base.updated.as_deref(),
        Some(rel("c69/payload/addon").as_path())
    );
    assert!(
        base.notes
            .iter()
            .any(|n| n.starts_with("updated by c69 / rcar")),
        "{:?}",
        base.notes
    );
}

#[test]
fn an_update_alone_needs_its_package() {
    let host = Memory::new();
    let car = KNOWN[0].0;
    let mut packs = scanned(&host, &sample(car, model).unwrap(), None);
    pair(&host, &mut packs);
    let Support::Refused(Refusal::NoUpdateBase(needs)) = &update_of(&packs).support else {
        panic!("{:?}", update_of(&packs).support)
    };
    assert!(needs.contains("C41"), "{needs}");
    let shown = Refusal::NoUpdateBase(needs.clone()).to_string();
    assert!(shown.contains("in cars/"), "{shown}");
}

/// A package with one file that is not the update's, a damaged patch or another variant is not
/// the one it updates.
#[test]
fn an_update_checks_its_package() {
    let changes: [fn(&mut Sample); 3] = [
        |s| {
            s.base
                .iter_mut()
                .find(|(p, _)| p.ends_with("rvr-source.txt"))
                .unwrap()
                .1
                .push(b'!');
        },
        |s| {
            s.update
                .iter_mut()
                .find(|(p, _)| p.starts_with("patch"))
                .unwrap()
                .1
                .push(0);
        },
        |s| {
            for (p, _) in &mut s.base {
                if let Ok(rest) = p.strip_prefix(rel("registry/only")) {
                    let rest = rest.to_path_buf();
                    *p = Path::new("registry").join("other").join(rest);
                }
            }
        },
    ];
    for change in changes {
        let host = Memory::new();
        let mut s = sample("rcar", model).unwrap();
        change(&mut s);
        let mut packs = scanned(&host, &s, Some("c41"));
        pair(&host, &mut packs);
        assert!(matches!(
            update_of(&packs).support,
            Support::Refused(Refusal::NoUpdateBase(_))
        ));
        assert_eq!(packs[0].components[0].updated, None);
    }
}

/// The base's models listed in its `rvr-package.ini` are matched by that list: the file itself is
/// not read.
#[test]
fn listed_models_are_matched_by_their_listing() {
    let host = Memory::new();
    let mut s = sample("rcar", model).unwrap();
    let low = s
        .base
        .iter_mut()
        .find(|(p, _)| p.ends_with("rcar.zft"))
        .unwrap();
    low.1 = model("another low model");
    let mut packs = scanned(&host, &s, Some("c41"));
    pair(&host, &mut packs);
    assert_eq!(
        update_of(&packs).support,
        Support::Refused(Refusal::Updates("c41 / rcar".into()))
    );
    // its hi model is not listed: hashed
    let mut s = sample("rcar", model).unwrap();
    let hi = s
        .base
        .iter_mut()
        .find(|(p, _)| p.ends_with("rcar_hi.zft"))
        .unwrap();
    hi.1 = model("another hi model");
    let host = Memory::new();
    let mut packs = scanned(&host, &s, Some("c41"));
    pair(&host, &mut packs);
    assert!(matches!(
        update_of(&packs).support,
        Support::Refused(Refusal::NoUpdateBase(_))
    ));
}
