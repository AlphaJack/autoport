#![cfg_attr(
    not(test),
    allow(
        dead_code,
        unused_imports,
        reason = "built without its tests for other crates' tests (`test-support`)"
    )
)]
#![allow(
    missing_debug_implementations,
    clippy::expect_used,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::panic,
    clippy::too_long_first_doc_paragraph,
    clippy::unwrap_used,
    clippy::wildcard_imports,
    reason = "test helpers: built for other crates' tests too (`test-support`), where clippy does not take them for tests"
)]

use std::io::Write as _;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::ZlibEncoder;
use serde_json::{Map, Value as Json, json};

use super::*;
use crate::text::hex_text as hex;

/// The variant of the prepared install the samples have.
pub const VARIANT: &str = "only";
/// The lamp the sample update adds to the car's catalogue record.
pub const NEW_LAMP: &str = "drlight_lf";
/// The sample base's audio metadata.
pub const AUDIO: &[u8] = b"base audio";
/// The base's own file the sample update keeps.
const KEPT: &str = "rvr-source.txt";

/// A package (the Revuelto's C41: a Vehicle Forge package with its prepared install) and an update
/// of it (C69), each as files by path below its own folder.
pub struct Sample {
    pub base: Vec<(PathBuf, Vec<u8>)>,
    pub update: Vec<(PathBuf, Vec<u8>)>,
}

/// The path `parts`, its components separated by `/`.
pub fn rel(parts: &str) -> PathBuf {
    parts.split('/').collect()
}

fn ini(car: &str, build: &str) -> Vec<u8> {
    format!("[package]\nname = {car}\ntemplate = fast\nbuild = {build}\n").into_bytes()
}

/// `old` and `new` XOR'd (the shorter as zeros past its end), zlib'd.
fn xor_patch(old: &[u8], new: &[u8]) -> (Vec<u8>, usize) {
    let len = old.len().max(new.len());
    let at = |b: &[u8], i: usize| b.get(i).copied().unwrap_or(0);
    let x: Vec<u8> = (0..len).map(|i| at(old, i) ^ at(new, i)).collect();
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(&x).unwrap();
    (z.finish().unwrap(), len)
}

/// A report of the car's catalogue record with `lamps`.
fn report(car: &str, lamps: &[&str]) -> Json {
    let positions: Map<String, Json> = (lamps.iter())
        .map(|l| ((*l).to_owned(), json!([0.0, 0.0, 0.0])))
        .collect();
    json!({"records": {car: {"lamp_positions": positions}}})
}

/// The sample for the car `car`, its models' bytes made by `model` from a name.
pub fn sample(car: &str, model: fn(&str) -> Vec<u8>) -> Sample {
    let mut base = Vec::new();
    let mut update = Vec::new();
    let mut assets = Map::new();
    let prefix = format!("mods/stream/vehicles/{car}");
    let mut asset = |at: &str, old: Vec<u8>, new: Option<Vec<u8>>| {
        let mut a =
            json!({"old": hex(&sha256(&old)), "new": hex(&sha256(new.as_deref().unwrap_or(&old)))});
        if let Some(n) = new {
            let payload = format!("payload/{at}");
            a["payload"] = json!(payload);
            update.push((rel(&payload), n));
        }
        assets.insert(format!("{prefix}/{at}"), a);
        base.push((rel(&format!("package/{at}")), old));
    };
    // the base lists its low model: that one is matched by its listed SHA-256
    let mut listing = ini(car, "c41");
    listing.extend(format!("[files]\n{car}.zft = {}\n", hex(&sha256(&model(car)))).bytes());
    asset("rvr-package.ini", listing, Some(ini(car, "c69")));
    asset(KEPT, b"kept".to_vec(), None);
    for s in ["", "_hi", "_mid"] {
        let name = format!("{car}{s}");
        asset(
            &format!("addon/{name}.zft"),
            model(&name),
            Some(model(&format!("{name} c69"))),
        );
    }
    let mut files = Map::new();
    let registry = |at: &str| rel(&format!("registry/{VARIANT}/{at}"));
    let tables = [
        (
            "mods/stream/gen/lights_and_vehicleinfo.zmt",
            b"catalogue, C41".to_vec(),
            b"catalogue, C69".to_vec(),
        ),
        (
            "mods/platform/data/vehiclehandling.zmt",
            b"handling".to_vec(),
            b"handling, longer".to_vec(),
        ),
    ];
    for (i, (at_table, old, new)) in tables.into_iter().enumerate() {
        let (delta, len) = xor_patch(&old, &new);
        let at = format!("patch/{VARIANT}-{i}.xor.z");
        files.insert(
            at_table.to_owned(),
            json!({"old": hex(&sha256(&old)), "new": hex(&sha256(&new)),
                "old_length": old.len(), "new_length": new.len(), "length": len,
                "delta": at, "delta_sha": hex(&sha256(&delta))}),
        );
        update.push((rel(&at), delta));
        base.push((registry(at_table), old));
    }
    base.push((
        registry("mods/audio/config/game_common.dat581.rel"),
        AUDIO.to_vec(),
    ));
    let old_lamps = ["headlight_l", "headlight_r"];
    let manifest = json!({
        "model": car,
        "package_prefix": prefix,
        "assets": assets,
        "audio": hex(&sha256(AUDIO)),
        "variants": {VARIANT: {
            "files": files,
            "old_report": report(car, &old_lamps),
            "new_report": report(car, &[old_lamps[0], old_lamps[1], NEW_LAMP]),
        }},
    });
    update.push((PathBuf::from(FILE), manifest.to_string().into_bytes()));
    Sample { base, update }
}

fn bytes<'a>(files: &'a [(PathBuf, Vec<u8>)], at: &str) -> &'a [u8] {
    let at = rel(at);
    &files.iter().find(|(p, _)| *p == at).unwrap().1
}

#[test]
fn reads_the_manifest() {
    let s = sample("rcar", |n| n.as_bytes().to_vec());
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
    let s = sample("rcar", |n| n.as_bytes().to_vec());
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
