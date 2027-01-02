use std::path::PathBuf;

use autoport_testkit::catalogue::synthetic;

use super::*;
use autoport_ir::files::Memory;
use autoport_ir::ir::catalogue::{Set, Value};
use autoport_read::read;
use autoport_read::read::formats::lncar::catalogue_sets;
use vicerpf_core::hash::joaat;

/// A loose resource of `virt` bytes of virtual block and the rest physical, version 0x26.
fn loose(body: &[u8], virt: u64) -> Vec<u8> {
    loose_resource(&[2, 0, 0, 0, 6, 0, 0, 0], body, Some(virt)).unwrap()
}

#[test]
fn a_headerless_model_takes_the_copy_s_header_with_its_sizes() {
    let stock = loose(&[0; 32], 16);
    let body = [7_u8; 48];
    let m = Model {
        tier: Tier::Mid,
        path: vec!["a.zft".into()],
        virt: Some(32),
    };
    let out = headed(Some(stock.as_slice()), &m, &body).unwrap();
    assert_eq!(read_loose(&out).unwrap(), (32_u64, body.as_slice()));
    assert_eq!(out[..8], stock[..8]);
    let err = |stock: Option<&[u8]>, virt| {
        let m = Model { virt, ..m.clone() };
        headed(stock, &m, &body).unwrap_err().to_string()
    };
    assert!(err(Some(stock.as_slice()), None).contains("no `virt`"));
    assert!(err(None, Some(32)).contains("none to take the header of"));
    assert!(err(Some(stock.as_slice()), Some(20)).contains("model `mid`"));
}

#[test]
fn paths_match_in_any_case() {
    let m = Model {
        tier: Tier::Hi,
        path: vec!["Sub".to_owned(), "A.zft".to_owned()],
        virt: None,
    };
    let dir = Path::new("car");
    let files = [
        dir.join("a.zft"),
        dir.join("other").join("a.zft"),
        dir.join("sub").join("a.ZFT"),
    ];
    assert_eq!(m.file(dir, &files), files[2]);
    assert_eq!(m.file(dir, &files[..2]), dir.join("Sub").join("A.zft"));
}

/// The manifest's models over the copy's, its left-out keys logged, its sound as a catalogue value.
#[test]
fn the_models_go_over_the_copy() {
    let host = Memory::new();
    let dir = PathBuf::from("mycar");
    host.put(
        &dir.join("LNCAR.json"),
        r#"{"name": "mycar", "baseCar": "fast", "audio": "Zentorno", "rtMode": "full",
            "models": {"hi": "MyCar_HI.zft", "mid": {"path": "m/mid.zft", "virt": 32},
                       "low": "mycar.zft"}}"#,
    );
    let hi = loose(&[1; 32], 16);
    host.put(&dir.join("mycar_hi.zft"), hi.clone());
    host.put(&dir.join("m").join("mid.zft"), [2; 48]);
    host.put(&dir.join("mycar.zft"), loose(&[3; 16], 16));
    let car = read::formats::lncar::read(&host.get(&dir.join("LNCAR.json")).unwrap()).unwrap();
    let mut files = Files::new();
    for t in Tier::ALL {
        files.insert(
            format!("stream/mycar{}.zft", t.suffix()),
            loose(&[0; 32], 16),
        );
    }
    let mut log = Vec::new();
    over_copy(&host, &dir, &car, &mut files, &mut log).unwrap();
    assert_eq!(files["stream/mycar_hi.zft"], hi);
    assert_eq!(
        read_loose(&files["stream/mycar_mid.zft"]).unwrap(),
        (32_u64, [2_u8; 48].as_slice())
    );
    assert_eq!(
        read_loose(&files["stream/mycar.zft"]).unwrap().1,
        [3_u8; 16]
    );
    assert!(
        log.iter().any(|l| l.contains("`rtMode` left out")),
        "{log:?}"
    );
    assert_eq!(
        catalogue_sets(&car),
        [Set {
            rows: catalogue::Rows::Model,
            field: AUDIO_FIELD.into(),
            value: Value::Hash(joaat("zentorno")),
        }]
    );
    // no sound set in a record whose schema has no such field
    let mut record = synthetic(0);
    assert!(set_audio(&mut record, 1).is_err());
}
