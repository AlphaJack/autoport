use autoport_testkit::lncar::{Textures, block};
use vicerpf_core::hash::joaat;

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

/// Only the textures of the game a model's shaders name: not those of its own dictionary.
#[test]
fn a_model_needs_the_textures_it_does_not_hold() {
    assert_eq!(
        external_textures(&block(Textures {
            own: 7,
            external: 9,
        })),
        [9]
    );
    assert_eq!(external_textures(&[]), Vec::<u64>::new());
    let mut cut = block(Textures {
        own: 7,
        external: 9,
    });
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
