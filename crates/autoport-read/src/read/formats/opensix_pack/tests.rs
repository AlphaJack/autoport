use autoport_testkit::unpack::zip;

use super::*;
use autoport_ir::files::Memory;

/// Size words of a resource of 16 system and 16 graphics bytes (versions 6 and 2), as a pack's
/// `flags` give them.
const FLAGS: u64 = 77_309_411_350;
const WORDS: [u32; 2] = [0x16, 0x12];

fn manifest(entries: &str) -> String {
    format!(
        r#"{{"version": 1, "name": "MyBike", "donor": "Fast", "class": "motorbikes",
            "entries": [{entries}], "displayName": "My Bike", "makeName": "Maker",
            "lampMoves": {{"headlight_l": [0.1, 0, 0]}}, "size": 1, "shift": [0, 0, 0],
            "seatMove": [0, 0.2, 0], "sirenMounts": [], "rim": null, "paints": {{}}}}"#
    )
}

fn entry(name: &str, kind: u64) -> String {
    format!(r#"{{"entry": "{name}", "file": "{name}.bin", "flags": {FLAGS}, "kind": {kind}}}"#)
}

#[test]
fn a_package_names_its_vehicle_packs() {
    let p = package(
        br#"{"format": 1, "items": [{"type": "vehicle", "file": "content\\a.o6veh"},
            {"type": "asi", "file": "content/x.asi"}, {"type": "Vehicle", "file": "content/b.o6veh"}]}"#,
    )
    .unwrap();
    assert_eq!(p.vehicles, ["content/a.o6veh", "content/b.o6veh"]);
    assert_eq!(p.others, ["asi"]);
    assert!(matches!(
        package(br#"{"format": 2, "items": []}"#),
        Err(Error::Format(2))
    ));
}

#[test]
fn a_vehicle_pack_s_models_are_its_donor_s() {
    let entries = [entry("fast", 3), entry("Fast_hi", 3)].join(",");
    let v = vehicle(manifest(&entries).as_bytes()).unwrap();
    assert_eq!((v.name.as_str(), v.donor.as_str()), ("mybike", "fast"));
    assert_eq!(v.shown.as_deref(), Some("My Bike"));
    assert_eq!(
        v.bodies,
        [
            Body {
                suffix: "",
                file: "fast.bin".into(),
                words: WORDS,
            },
            Body {
                suffix: "_hi",
                file: "Fast_hi.bin".into(),
                words: WORDS,
            },
        ]
    );
    assert_eq!(v.own(&v.bodies[1]), "mybike_hi.zft");
    // what is set is named; what is empty, null, zero or 1 (`size`) is not
    assert_eq!(v.left_out, ["makeName", "seatMove"]);
    assert_eq!(v.carried, ["lampMoves"]);
    assert_eq!(v.shape.lamps.len(), 1);
    assert_eq!(v.shape.lamps[0].bone.code, 0x8f40_3980);
    assert_eq!(v.shape.lamps[0].by, [0.1, 0.0, 0.0]);
    assert!(!v.shape.resized() && !v.shape.shifted() && v.shape.wheels.is_empty());
    let refused = |entries: &str| vehicle(manifest(entries).as_bytes()).unwrap_err();
    assert!(matches!(
        refused(&entry("fast", 2)),
        Error::Kind { kind: 2, .. }
    ));
    assert!(matches!(
        refused(&entry("fast_lo", 3)),
        Error::NotDonors { .. }
    ));
    assert!(matches!(
        refused(&entry("other", 3)),
        Error::NotDonors { .. }
    ));
    assert!(matches!(refused(""), Error::NoEntries));
    let named = manifest(&entry("fast", 3)).replace("MyBike", "../x");
    assert!(matches!(vehicle(named.as_bytes()), Err(Error::Name(_))));
}

#[test]
fn a_vehicle_pack_s_class_fields_are_numbers() {
    let json = manifest(&entry("fast", 3)).replace(
        r#""size": 1, "shift": [0, 0, 0]"#,
        r#""size": 1.5, "shift": [0, 0.5, 0], "wheelSizes": {"wheel_lf": [0.29, 0.1], "Wheel_LF": [0.29, 0.1]}"#,
    );
    let v = vehicle(json.as_bytes()).unwrap();
    assert_eq!(v.carried, ["lampMoves", "wheelSizes", "size", "shift"]);
    assert_eq!((v.shape.size, v.shape.shift), (1.5, [0.0, 0.5, 0.0]));
    // a bone named twice, in another case, counts once
    assert_eq!(v.shape.wheels.len(), 1);
    assert_eq!(v.shape.wheels[0].bone.code, 0xc563_2281);
    assert_eq!(
        (v.shape.wheels[0].radius, v.shape.wheels[0].width),
        (0.29, 0.1)
    );
    for (from, to) in [
        (r#""size": 1,"#, r#""size": "big","#),
        (r#""shift": [0, 0, 0]"#, r#""shift": [0, 0]"#),
        (r"[0.1, 0, 0]", r#"[0.1, "up", 0]"#),
        (r#""paints": {}"#, r#""paints": {}, "wheelSizes": []"#),
    ] {
        let json = manifest(&entry("fast", 3)).replace(from, to);
        assert!(
            matches!(vehicle(json.as_bytes()), Err(Error::Field(_))),
            "{to}"
        );
    }
}

#[test]
fn a_package_s_vehicle_pack_gives_loose_models() {
    let host = Memory::new();
    let file = Path::new("p").join("bike.o6mod");
    let body: Vec<u8> = (0..32).collect();
    let pack = |hi: &[u8]| {
        let json = manifest(&[entry("fast", 3), entry("fast_hi", 3)].join(","));
        zip(&[
            (b"manifest.json", json.as_bytes()),
            (b"fast.bin", body.as_slice()),
            (b"fast_hi.bin", hi),
        ])
        .unwrap()
    };
    let put = |veh: &[u8]| {
        host.put(
            &file,
            zip(&[
                (
                    b"package.json",
                    br#"{"format": 1, "items": [{"type": "vehicle", "file": "content/bike.o6veh"}]}"#,
                ),
                (b"content/bike.o6veh", veh),
            ]).unwrap(),
        );
    };
    put(pack(body.as_slice()).as_slice());
    assert_eq!(
        read_package(&host, &file).unwrap().vehicles,
        ["content/bike.o6veh"]
    );
    let place = Place {
        file: &file,
        item: Some("content/bike.o6veh"),
    };
    assert_eq!(read_vehicle(&host, place).unwrap().name, "mybike");
    let (v, files) = models(&host, place).unwrap();
    assert_eq!(v.donor, "fast");
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        ["mybike.zft", "mybike_hi.zft"]
    );
    let model = &files["mybike_hi.zft"];
    assert_eq!(&model[..16], b"RSC8\x62\x1f\0\0\x16\0\0\0\x12\0\0\0");
    assert_eq!(&model[16..], &body[..]);
    // a body of another size than its flags give
    put(pack(&body[1..]).as_slice());
    assert!(matches!(
        models(&host, place),
        Err(Error::Size { have: 31, .. })
    ));
    let elsewhere = Place {
        file: &file,
        item: Some("content/other.o6veh"),
    };
    assert!(matches!(
        read_vehicle(&host, elsewhere),
        Err(Error::Missing(_))
    ));
}
