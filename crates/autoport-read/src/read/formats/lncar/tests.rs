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

#[cfg(test)]
use vicerpf_core::hash::joaat;

#[cfg(test)]
use super::*;

const README: &str = r#"{"name":"MyCar01","displayName":"Grotti My Custom V8","baseCar":"Carbonizzare",
    "audio":"carbonizzare","rtMode":"full",
    "zfts":{"hi":"mycar01_hi.zft","mid":"mycar01_mid.zft","low":"mycar01.zft"}}"#;

#[test]
fn reads_the_readme_example() {
    let car = read(README.as_bytes()).unwrap();
    assert_eq!(car.name, "mycar01");
    assert_eq!(car.shown, "Grotti My Custom V8");
    assert_eq!(car.donor.as_deref(), Some("carbonizzare"));
    assert!(car.enabled);
    let paths: Vec<_> = car
        .models
        .iter()
        .map(|m| (m.tier, m.path.join("/")))
        .collect();
    assert_eq!(
        paths,
        [
            (Tier::Hi, "mycar01_hi.zft".to_owned()),
            (Tier::Mid, "mycar01_mid.zft".to_owned()),
            (Tier::Low, "mycar01.zft".to_owned()),
        ]
    );
    assert_eq!(car.left_out, [Key::RtMode]);
    assert_eq!(car.audio_hash(), Some(joaat("carbonizzare")));
}

#[test]
fn reads_the_builders_keys() {
    let json = r#"{"name":"a","baseCar":"emerus","raytracing":"lite","enabled":false,
        "models":{"hi":{"path":"sub/a_hi.zft","virt":4096},"mid":"a_mid.zft","low":"a.zft"},
        "modelsPart":"a.s21models","patches":["x.s21patch"]}"#;
    let car = read(json.as_bytes()).unwrap();
    assert!(!car.enabled);
    assert_eq!(car.shown, "a");
    assert_eq!(car.models[0].path, ["sub", "a_hi.zft"]);
    assert_eq!(car.models[0].virt, Some(4096));
    assert_eq!(car.models[1].virt, None);
    assert_eq!(car.left_out, [Key::Raytracing, Key::ModelsPart]);
    assert_eq!(car.left_out_lines().len(), 2);
    assert_eq!(car.patches, ["x.s21patch"]);
    // no `audio`: the stock car's name
    assert_eq!(car.audio_hash(), Some(joaat("emerus")));
}

#[test]
fn an_empty_audio_keeps_the_stock_cars() {
    let json =
        r#"{"name":"a","baseCar":"emerus","audio":"","models":{"hi":"a","mid":"b","low":"c"}}"#;
    assert_eq!(read(json.as_bytes()).unwrap().audio_hash(), None);
}

#[test]
fn a_manifest_without_base_car_has_no_models() {
    let car = read(br#"{"name":"golf","grafts":[],"register":"golf.s21reg"}"#).unwrap();
    assert_eq!(car.donor, None);
    assert!(car.models.is_empty() && car.left_out.is_empty());
}

#[test]
fn refuses_what_the_loader_would() {
    let err = |j: &str| read(j.as_bytes()).unwrap_err().to_string();
    assert!(err(r#"{"baseCar":"a"}"#).contains("`name`"));
    assert!(err(r#"{"name":"a b","baseCar":"x"}"#).contains("not a car name"));
    assert!(err(r#"{"name":"a","baseCar":"x","models":{"hi":"a","mid":"b"}}"#).contains("`low`"));
    assert!(err(r#"{"name":"a","baseCar":"x"}"#).contains("`models`"));
    let up = r#"{"name":"a","baseCar":"x","models":{"hi":"../a","mid":"b","low":"c"}}"#;
    assert!(err(up).contains("car's folder"));
    let drive = r#"{"name":"a","baseCar":"x","models":{"hi":"c:a","mid":"b","low":"c"}}"#;
    assert!(err(drive).contains("car's folder"));
}

#[test]
fn switches_follow_the_loader() {
    let s =
        Switches::read(br#"{"enabled":["a"],"disabled":["B"],"auto_enable_new":false}"#).unwrap();
    assert!(s.on("a") && !s.on("b") && !s.on("c"));
    let s = Switches::read(br#"{"disabled":["b"]}"#).unwrap();
    assert!(s.on("c") && !s.on("B"));
}

/// A model's virtual block as `LNbuild` walks it: one shader of two textures, one of its own
/// dictionary (`own`) and one of the game's (`external`), each naming its key.
pub fn block(own: u64, external: u64) -> Vec<u8> {
    let mut b = vec![0u8; 0x1A0];
    let mut ptr = |at: usize, to: usize| {
        b[at..at + 8].copy_from_slice(&((5u64 << 28) | to as u64).to_le_bytes());
    };
    ptr(0x18, 0x20); // the drawable
    ptr(0x30, 0x40); // its shader group
    ptr(0x48, 0x60); // the group's dictionary
    ptr(0x50, 0xA0); // its shaders
    ptr(0x90, 0xA8); // the dictionary's textures
    ptr(0xA8, 0x100);
    ptr(0xA0, 0xB0); // the shader
    ptr(0xC0, 0xE0); // its slots
    ptr(0xD0, 0xF0); // its info
    ptr(0xE0, 0x100);
    ptr(0xE8, 0x140);
    ptr(0x130, 0x180); // the textures' references
    ptr(0x170, 0x190);
    b[0x58] = 1; // one shader
    b[0x98] = 1; // one texture of its own
    b[0xF1] = 2; // two slots
    b[0x188..0x190].copy_from_slice(&own.to_le_bytes());
    b[0x198..0x1A0].copy_from_slice(&external.to_le_bytes());
    b
}

/// Only the textures of the game a model's shaders name: not those of its own dictionary.
#[test]
fn a_model_needs_the_textures_it_does_not_hold() {
    assert_eq!(external_textures(&block(7, 9)), [9]);
    assert_eq!(external_textures(&[]), Vec::<u64>::new());
    let mut cut = block(7, 9);
    cut.truncate(0x198);
    assert_eq!(external_textures(&cut), Vec::<u64>::new());
}

#[test]
fn a_patch_outside_the_car_s_folder_is_refused() {
    let json = |p: &str| {
        format!(
            r#"{{"name":"a","baseCar":"emerus","patches":["{p}"],
            "models":{{"hi":"a","mid":"b","low":"c"}}}}"#
        )
    };
    for p in ["../x.s21patch", "sub/x.s21patch", "c:x.s21patch", ""] {
        assert!(
            matches!(read(json(p).as_bytes()), Err(Error::Patch(_))),
            "{p}"
        );
    }
    let not_a_list = r#"{"name":"a","baseCar":"emerus","patches":"x.s21patch",
        "models":{"hi":"a","mid":"b","low":"c"}}"#;
    assert!(matches!(
        read(not_a_list.as_bytes()),
        Err(Error::Key(Key::Patches))
    ));
}
