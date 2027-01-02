use std::path::Path;

use autoport_testkit::workshop::{MASS, RIM_LIKE, UNKNOWN, package};
use serde_json::json;

use super::*;
use autoport_ir::files::Memory;

/// The sample package of `car` in `mods/`, and its folder.
fn sample(car: &str) -> (Memory, std::path::PathBuf) {
    let host = Memory::new();
    for (at, b) in package(car) {
        host.put(&Path::new("mods").join(at), b);
    }
    (
        host,
        Path::new("mods").join("stream").join("vehicles").join(car),
    )
}

fn read_sample(host: &Memory, dir: &Path, car: &str) -> Read {
    let ini = host.read_string(&dir.join(INI)).unwrap();
    assert!(is_workshop(&ini));
    read(host, dir, car, Ini(&ini))
}

#[test]
fn a_package_s_handling_wheels_and_levels_of_detail() {
    let (host, dir) = sample("wcar");
    let r = read_sample(&host, &dir, "wcar");
    let fields: Vec<(u32, &str, &[f32])> = (r.edits.handling.iter())
        .map(|f| (f.record, f.path.as_str(), f.values.as_slice()))
        .collect();
    // no hydraulics: no suspension value
    assert_eq!(fields, [(0xB4E0_F8B0, "23762435", &[MASS][..])]);
    let places: Vec<&str> = r.workshop.files.iter().map(|(at, _)| at.as_str()).collect();
    assert_eq!(
        places,
        [
            "stream/wcar.zft",
            "stream/rim_wcar.zdr",
            "stream/rim_wcar_hi.zdr",
            "stream/rim_wcar_mid.zdr",
            "stream/tyre_wcar_hi.zdr",
        ]
    );
    assert!(r.workshop.files[0].1.ends_with("addon/wcar_mid.zft"));
    assert_eq!(
        r.workshop.texts[0],
        (
            "stream/rim_wcar.zdr.like".to_owned(),
            format!("{RIM_LIKE}\n")
        )
    );
    assert_eq!(r.workshop.texts.len(), 4);
    assert_eq!(r.workshop.inputs.len(), 3);
    let notes = r.notes.join("\n");
    for said in [
        UNKNOWN,
        WRAP,
        ENGINE,
        "edits left out: roof",
        "4 drawable(s)",
    ] {
        assert!(notes.contains(said), "{said}: {notes}");
    }
    assert!(!notes.contains("custom_wrap_layout"), "{notes}");
}

#[test]
fn a_wheel_not_as_listed_is_left_out() {
    let (host, dir) = sample("wcar");
    host.put(
        &dir.join("addon").join("rim_wcar_hi.zdr"),
        b"other".as_slice(),
    );
    let r = read_sample(&host, &dir, "wcar");
    assert_eq!(r.workshop.files.len(), 4);
    assert!(
        r.notes
            .iter()
            .any(|n| n.starts_with("addon/rim_wcar_hi.zdr: missing"))
    );
}

#[test]
fn hydraulics_vectors_and_the_gearbox() {
    let mut r = Read::default();
    let ground = json!({"__hydraulics": 1.0, "fSuspensionCompDamp": 2.0, "fSteeringLock": 45.0,
        "vecCentreOfMassOffset.x": 0.1, "vecCentreOfMassOffset.y": 0.2,
        "vecCentreOfMassOffset.z": 0.3, "vecInertiaMultiplier.y": 1.5,
        "gearCount": 2.0, "gearRatio.0": -3.0, "gearRatio.1": 3.0, "gearRatio.2": 1.5});
    super::ground(ground.to_string().as_bytes(), &mut r);
    let got: Vec<(&str, Vec<f32>)> = (r.edits.handling.iter())
        .map(|f| (f.path.as_str(), f.values.clone()))
        .collect();
    assert_eq!(
        got,
        [
            ("d9cd734b", vec![45f32.to_radians()]),
            ("a7494918[0].efb55ba5", vec![0.2]),
            ("a7494918[1].efb55ba5", vec![0.2]),
            ("9044a6a6", vec![0.1, 0.2, 0.3]),
            ("15add5ef", vec![-3.0, 3.0, 1.5]),
        ]
    );
    // a vector without its first parts
    assert_eq!(r.notes, ["rvr-ground.txt: left out: vecInertiaMultiplier"]);
    let mut wrong = Read::default();
    let gears = json!({"gearCount": 3.0, "gearRatio.0": -3.0, "gearRatio.1": 3.0});
    super::ground(gears.to_string().as_bytes(), &mut wrong);
    assert_eq!(wrong.edits.handling, []);
    assert_eq!(wrong.notes, ["rvr-ground.txt: left out: gearCount"]);
}

#[test]
fn an_aircraft_s_forward_flight_and_gear_doors() {
    let vtol = json!({
        "HANDLING_TYPE_FLYING": {"fThrust": [0.9], "vecTurnRes": [1.0, 2.0, 3.0]},
        "HANDLING_TYPE_VERTICAL_FLYING": {"fThrust": [1.3], "fGearDoorFrontOpen": [90.0],
            "fGearDoorRearOpen": [270.0]}});
    let mut r = Read::default();
    flight(vtol.to_string().as_bytes(), &mut r);
    let got: Vec<(u32, &str, Vec<f32>)> = (r.edits.handling.iter())
        .map(|f| (f.record, f.path.as_str(), f.values.clone()))
        .collect();
    assert_eq!(
        got,
        [
            (FLYING, "db9dc63a.fada0c06", vec![0.9]),
            (FLYING, "db9dc63a.8c62960a", vec![1.0, 2.0, 3.0]),
            (0x5ED1_63EA, "7e7e0b25", vec![90f32.to_radians()]),
        ]
    );
    assert!(r.notes[0].contains("vertical flight mode left out"));
    // the stock values, said so and set as they are
    let (host, dir) = sample("wcar");
    let bytes = vtol.to_string().into_bytes();
    host.put(&dir.join(FLIGHT), bytes.clone());
    host.put(&dir.join(NATIVE_FLIGHT), hex_text(&sha256(&bytes)));
    let r = read_sample(&host, &dir, "wcar");
    assert!(!r.edits.handling.iter().any(|f| f.record == FLYING));
    assert!(
        r.notes
            .iter()
            .any(|n| n.contains("the stock flight values"))
    );
}

#[test]
fn a_forge_package_is_no_workshop_package() {
    assert!(!is_workshop("[package]\nname = a\ntemplate = fast\n"));
    assert!(!is_workshop("[files]\nconverter = rageconv\n"));
    assert!(is_workshop("[package]\nconverter = rageconv\n"));
}
