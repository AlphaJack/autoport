use std::path::{Path, PathBuf};

use autoport_testkit::forge_update::{AUDIO, KEPT, NEW_LAMP, VARIANT, rel, sample};
use serde_json::json;

use super::*;
use autoport_ir::text::hex_text as hex;

fn bytes<'a>(files: &'a [(PathBuf, Vec<u8>)], at: &str) -> &'a [u8] {
    let at = rel(at);
    &files.iter().find(|(p, _)| *p == at).unwrap().1
}

#[test]
fn reads_the_manifest() {
    let s = sample("rcar", |n| n.as_bytes().to_vec()).unwrap();
    let text = String::from_utf8(bytes(&s.update, FILE).to_vec()).unwrap();
    let u = read(&text, Path::new("up")).unwrap();
    assert_eq!(u.model, "rcar");
    assert_eq!(u.dir, Path::new("up"));
    assert_eq!(u.assets.len(), 5);
    let zft = u
        .assets
        .iter()
        .find(|a| a.at == ["addon", "rcar_hi.zft"])
        .unwrap();
    assert_eq!(
        zft.payload.as_ref().map(|p| p.join("/")).as_deref(),
        Some("payload/addon/rcar_hi.zft")
    );
    let kept = u.assets.iter().find(|a| a.at == [KEPT]).unwrap();
    assert_eq!((kept.payload.as_ref(), kept.old), (None, kept.new));
    assert_eq!(u.audio, sha256(AUDIO));
    let [v] = u.variants.as_slice() else {
        panic!("{:?}", u.variants)
    };
    assert_eq!(v.name, VARIANT);
    assert_eq!(v.files.len(), 2);
    assert_eq!(v.lamps_added, [NEW_LAMP]);
}

#[test]
fn refuses_paths_out_of_the_package() {
    assert!(matches!(parts("a/../b"), Err(Error::Path(_))));
    assert!(matches!(parts("a//b"), Err(Error::Path(_))));
    let a = json!({"old": hex(&[0; 32]), "new": hex(&[0; 32])});
    assert!(matches!(
        asset("mods/x", (&"mods/y/a.zft".to_owned(), &a)),
        Err(Error::Path(_))
    ));
    assert_eq!(
        asset("mods/x", (&"mods/x/addon/a.zft".to_owned(), &a))
            .unwrap()
            .at,
        ["addon", "a.zft"]
    );
}

/// Each table patched to the update's bytes, longer or not; a wrong file or a damaged patch fails.
#[test]
fn patches_and_checks() {
    let s = sample("rcar", |n| n.as_bytes().to_vec()).unwrap();
    let text = String::from_utf8(bytes(&s.update, FILE).to_vec()).unwrap();
    let u = read(&text, Path::new("up")).unwrap();
    for p in &u.variants[0].files {
        let file = bytes(&s.base, &format!("registry/{VARIANT}/{}", p.at.join("/")));
        let delta = bytes(&s.update, &p.delta.join("/"));
        let out = patch(file, Zipped(delta), p).unwrap();
        assert_eq!(sha256(&out), p.new);
        assert!(matches!(
            patch(b"other", Zipped(delta), p),
            Err(Error::Result)
        ));
        assert!(matches!(
            patch(file, Zipped(b"damaged"), p),
            Err(Error::DeltaHash)
        ));
    }
    let long = vec![0; 64];
    let p = &u.variants[0].files[0];
    let delta = bytes(&s.update, &p.delta.join("/"));
    assert!(matches!(
        patch(&long, Zipped(delta), p),
        Err(Error::Longer { .. })
    ));
}

#[test]
fn lists_a_package_s_files() {
    let sha = hex(&sha256(b"a"));
    let ini = format!(
        "[package]\nname = a\n[files]\na.zft = {sha}\nb.zft = no\n[delta]\nc.zft = {sha}\n"
    );
    let got = listed(&ini);
    assert_eq!(got.len(), 1);
    assert_eq!(got["a.zft"], sha256(b"a"));
}
