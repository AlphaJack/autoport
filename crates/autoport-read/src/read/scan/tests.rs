use autoport_testkit::lncar::{Textures, block};
use autoport_testkit::unpack::zip as zip_of;

use super::recipe::CAR_RECIPE;
use super::stream::forge_package;
use super::*;
use crate::model::ForgeFault;
use autoport_ir::files::Memory;
use autoport_ir::hash;
use autoport_ir::text;
use autoport_testkit::fixture;

#[test]
fn forge_package_and_bikepack_donors() {
    let ini = "[package]\nname = MyCar\ntemplate = phoenix\n[files]\ntemplate = no\n";
    assert_eq!(
        forge_package(ini),
        Some(("mycar".to_owned(), "phoenix".to_owned()))
    );
    assert_eq!(forge_package("[package]\nname = mycar\n"), None);
    let host = Memory::new();
    let dir = fixture::game(&host, "bikepack_scan").unwrap();
    let zip = dir.join("bike.bikepack");
    host.put(
        &zip,
        zip_of(&[(
            b"pack.json",
            br#"{"name": "MyBike", "title": "My Bike", "base": "Double"}"#,
        )])
        .unwrap(),
    );
    let mut pack = Pack {
        id: "bike".into(),
        root: dir,
        components: Vec::new(),
        skipped: Vec::new(),
        errors: Vec::new(),
    };
    read_bikepack(&host, &mut pack, &zip);
    let c = &pack.components[0];
    let copy = c.copy.as_ref().unwrap();
    assert_eq!(
        (
            copy.name.as_str(),
            copy.shown.as_str(),
            copy.donor.as_deref()
        ),
        ("mybike", "My Bike", Some("double"))
    );
    assert_eq!(copy.source, CopySource::ZipModels);
}

/// An `OpenSix` package: a car copy of each vehicle pack's donor, what the pack sets that is not
/// loaded named; a package of a newer format, or with no vehicle, is refused.
#[test]
fn opensix_packages() {
    let host = Memory::new();
    let dir = Path::new("o6");
    let veh = zip_of(&[(
        b"manifest.json",
        br#"{"name": "Mine", "donor": "Fast", "displayName": "My Car", "paints": {"1": 2},
            "entries": [{"entry": "fast_hi", "file": "a.bin", "flags": 16, "kind": 3}]}"#,
    )])
    .unwrap();
    let put = |name: &str, json: &[u8]| {
        let f = dir.join(name);
        host.put(
            &f,
            zip_of(&[
                (b"package.json", json),
                (b"content/mine.o6veh", veh.as_slice()),
            ])
            .unwrap(),
        );
        f
    };
    let mut pack = Pack {
        id: "o6".into(),
        root: dir.to_path_buf(),
        components: Vec::new(),
        skipped: Vec::new(),
        errors: Vec::new(),
    };
    let items = br#"{"format": 1, "items": [{"type": "vehicle", "file": "content/mine.o6veh"},
        {"type": "asi", "file": "content/x.asi"}]}"#;
    opensix_packs::read_package(&host, &mut pack, &put("mine.o6mod", items.as_slice()));
    let c = &pack.components[0];
    assert_eq!(
        (c.format, c.label.as_str()),
        (Format::OpenSixVehicle, "My Car")
    );
    assert_eq!(c.adds, ["mine"]);
    let copy = c.copy.as_ref().unwrap();
    assert_eq!(
        (copy.name.as_str(), copy.donor.as_deref(), &copy.source),
        (
            "mine",
            Some("fast"),
            &CopySource::OpenSix(Some("content/mine.o6veh".into()))
        )
    );
    assert!(
        c.notes.iter().any(|n| n.contains("(paints)")),
        "{:?}",
        c.notes
    );
    assert!(c.notes.iter().any(|n| n.contains("(asi)")), "{:?}", c.notes);
    opensix_packs::read_package(
        &host,
        &mut pack,
        &put("new.o6mod", br#"{"format": 2}"#.as_slice()),
    );
    opensix_packs::read_package(
        &host,
        &mut pack,
        &put(
            "peds.o6mod",
            br#"{"items": [{"type": "ped", "file": "content/p.o6ped"}]}"#.as_slice(),
        ),
    );
    let refused: Vec<String> = pack.components[1..]
        .iter()
        .map(|c| match &c.support {
            Support::Refused(r) => r.to_string(),
            s => panic!("{s:?}"),
        })
        .collect();
    assert_eq!(
        refused,
        [
            "package.json: package format 2; Autoport reads format 1",
            "package.json: no vehicle; its items (ped) are not loaded"
        ]
    );
}

/// An `OpenSix` Lite list with DFX2 edits beside it is a car fix, built over the pack it fixes.
#[test]
fn an_opensix_list_with_edits_is_a_car_fix() {
    use std::io::Write as _;
    let host = Memory::new();
    let dir = Path::new("fix").join("scripts");
    let record = "00".repeat(20);
    host.put(
        &dir.join(opensix::LIST),
        format!("# pack one\nredirect 00000000000000AB 10 - {record} 03 -\n"),
    );
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(b"DFX2\0\0\0\0").unwrap();
    let mut edits = 8u32.to_le_bytes().to_vec();
    edits.extend(z.finish().unwrap());
    host.put(&dir.join("edits-packs-1.bin"), edits);
    let mut pack = Pack {
        id: "fix".into(),
        root: PathBuf::from("fix"),
        components: Vec::new(),
        skipped: Vec::new(),
        errors: Vec::new(),
    };
    read_opensix(&host, &mut pack, &dir.join(opensix::LIST));
    let c = &pack.components[0];
    assert_eq!((c.format, c.label.as_str()), (Format::OpenSixFix, "one"));
    assert!(
        c.notes.iter().any(|n| n.contains("packs.o6tail (1 files)")),
        "{:?}",
        c.notes
    );
}

/// Vehicle Forge's installed add-on: one car copy of its donor, its files checked against
/// `package.json`, the fields it doesn't use named; a changed file refuses it.
#[test]
fn forge_installed_package() {
    use sha2::Digest as _;
    let host = Memory::new();
    let dir = Path::new("p");
    let car = dir.join("mycar");
    let mut files = serde_json::Map::new();
    for f in [
        "mycar.zft",
        "mycar_hi.zft",
        "mycar_mid.zft",
        "mycar_vehicleinfostr.zmt",
    ] {
        let b = format!("RSC8 {f}");
        host.put(&car.join(f), b.as_str());
        let sum = text::hex_text(&sha2::Sha256::digest(b.as_bytes()));
        files.insert(f.into(), sum.into());
    }
    let doc = serde_json::json!({"version": 1, "build": "1.0.2.1", "modelId": "mycar",
        "modelHash": format!("{:016x}", hash::name_hash("mycar")),
        "infoKey": format!("{:08x}", vicerpf_core::hash::joaat("mycar_vehicleinfostr")),
        "donor": "phoenix", "componentCatalog": {"binding": "startup", "profile": "phoenix", "variants": 1},
        "files": files, "startupBody": "00", "vehicleClass": "SPORT", "omitVisuals": ["aerial_lr_mnt_02"]});
    host.put(&car.join("package.json"), doc.to_string());
    let pack = scan(&host, "forge", dir);
    assert_eq!(pack.components.len(), 1, "{:?}", pack.components);
    let c = &pack.components[0];
    assert_eq!(c.copy.as_ref().unwrap().donor.as_deref(), Some("phoenix"));
    assert!(
        !c.notes.iter().any(|n| n.contains("left out")),
        "{:?}",
        c.notes
    );
    // a value Vehicle Forge does not write refuses it
    let mut number = doc.clone();
    number["vehicleClass"] = 3.into();
    host.put(&car.join("package.json"), number.to_string());
    let pack = scan(&host, "forge", dir);
    assert!(
        matches!(&pack.components[0].support, Support::Refused(why) if why.to_string().contains("vehicleClass"))
    );
    host.put(&car.join("package.json"), doc.to_string());
    host.put(&car.join("mycar_hi.zft"), "RSC8 changed");
    let pack = scan(&host, "forge", dir);
    assert!(
        matches!(&pack.components[0].support, Support::Refused(Refusal::Forge(why)) if why.contains(&ForgeFault::NotListed("mycar_hi.zft".into())))
    );
}

/// A car whose launcher switch is renamed `.disabled` is refused; with its `.dll`, or with
/// neither, it is read.
#[test]
fn switched_off_s21_cars() {
    let host = Memory::new();
    let dir = Path::new("p");
    let car = dir.join("mycar");
    host.put(
        &car.join("s21car.json"),
        r#"{"name": "mycar", "grafts": []}"#,
    );
    let off = |pack: &Pack| pack.components[0].support == Support::Refused(Refusal::SwitchedOff);
    assert!(!off(&scan(&host, "p", dir)));
    host.put(&dir.join("mycar.disabled"), b"");
    assert!(off(&scan(&host, "p", dir)));
    host.put(&dir.join("mycar.dll"), b"");
    assert!(!off(&scan(&host, "p", dir)));
}

/// `LNcarLoader`'s `shared/shared.json`: stock entries replaced by the files beside it, not loose
/// models; the bundled loader is not loaded.
#[test]
fn a_loader_s_shared_grafts() {
    let host = Memory::new();
    let dir = Path::new("p");
    let mods = dir.join("mods");
    let shared = mods.join("LNcarLoader").join("shared");
    host.put(
        &shared.join("shared.json"),
        r#"{"grafts": [{"file": "levels.rpf", "archive": "1", "name": "2", "ty": 3,
            "like": null, "virt": 16, "needs": [], "path": "akane_hi.zft"}]}"#,
    );
    host.put(&shared.join("akane_hi.zft"), b"RSC8 a");
    host.put(&mods.join("LNcarLoader.dll"), b"");
    let pack = scan(&host, "wheel", dir);
    assert_eq!(pack.components.len(), 1);
    let c = &pack.components[0];
    assert_eq!(c.format, Format::S21Grafts);
    assert_eq!(c.path, shared);
    assert_eq!(c.replaces, ["akane"]);
    assert!(pack.skipped.iter().any(|s| s.why == Skipped::BundledLoader));
}

/// New cars beside the whole vehicle catalogue their pack ships (the V Cars packs): ready, their
/// rows from it; without it, a complete add-on set is a car copy whose donor is found at build.
#[test]
fn new_cars_with_their_catalogue_are_ready() {
    for with in [true, false] {
        let host = Memory::new();
        let stream = Path::new("p").join("mods").join("stream").join("pack1");
        let addon = stream.join("newcar").join("addon");
        for s in [".zft", "_hi.zft", "_mid.zft"] {
            host.put(&addon.join(format!("newcar{s}")), b"RSC8....".as_slice());
        }
        host.put(
            &addon.join("newcar_vehicleinfostr.zmt"),
            b"RSC8....".as_slice(),
        );
        // a tuning part of the car: no car of its own
        host.put(&addon.join("newcar_spoiler_hi.zft"), b"RSC8....".as_slice());
        if with {
            host.put(
                &stream.join("lights_and_vehicleinfo.zmt"),
                b"RSC8....".as_slice(),
            );
        }
        let pack = scan(&host, "v", Path::new("p"));
        let c = (pack.components.iter())
            .find(|c| c.format == Format::ViseStream)
            .unwrap();
        assert_eq!(c.adds, ["newcar"]);
        assert_eq!(c.support == Support::Ready, with, "{:?}", c.support);
        assert_eq!(c.notes.iter().any(|n| n.starts_with("new cars: ")), with);
        assert_eq!(c.copy.is_some(), !with);
    }
}

/// Loose add-on sets that nothing declares (the Mercedes A45 S, the Ford Mustang GT3): one car copy
/// per car, its donor found at build; files beside them that are no part of a car are noted. A
/// set without its `vehicleinfostr` waits, as before.
#[test]
fn loose_add_on_sets_are_car_copies() {
    let host = Memory::new();
    let addon = Path::new("p").join("mods").join("stream").join("addon");
    for car in ["kiki_a", "kiki_b"] {
        for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
            host.put(&addon.join(format!("{car}{s}")), b"RSC8....".as_slice());
        }
    }
    host.put(&addon.join("mtdb_needle.zdr"), b"RSC8....".as_slice());
    host.put(&addon.join("mtdb.ztyp"), b"RSC8....".as_slice());
    let pack = scan(&host, "kiki", Path::new("p"));
    let sets: Vec<_> = (pack.components.iter())
        .filter(|c| c.format == Format::ViseStream)
        .collect();
    assert_eq!(sets.len(), 2);
    for (c, car) in sets.iter().zip(["kiki_a", "kiki_b"]) {
        assert_eq!(c.adds, [car]);
        assert_eq!(c.path, addon);
        assert_eq!(c.support, Support::Planned(COPY));
        let copy = c.copy.as_ref().unwrap();
        assert_eq!((copy.name.as_str(), copy.donor.as_ref()), (car, None));
        assert_eq!(copy.source, CopySource::Models);
        assert!(c.notes.iter().any(|n| n.starts_with("2 other file(s)")));
    }

    let host = Memory::new();
    for s in [".zft", "_hi.zft", "_mid.zft"] {
        host.put(&addon.join(format!("kiki_a{s}")), b"RSC8....".as_slice());
    }
    let pack = scan(&host, "kiki", Path::new("p"));
    assert!(pack.components.iter().all(|c| c.copy.is_none()));
}

/// A pack with a VISE of its own (the Golf R's `ZoomStream`): its core, renamed, and VISE's
/// plugins are bundled loaders; the pack's own plugin is a plugin; its stream folder loads.
#[test]
fn a_bundled_vise_is_a_loader() {
    let host = Memory::new();
    let vise = Path::new("p").join("files").join("ZoomStream");
    host.put(&vise.join("vise.ini"), "[core]\n");
    host.put(&vise.join("ZoomStream.dll"), b"MZ".as_slice());
    host.put(&vise.join("plugins").join("vise-vfs.asi"), b"MZ".as_slice());
    host.put(
        &Path::new("p").join("files").join("ZoomGolf.asi"),
        b"MZ".as_slice(),
    );
    let stream = vise.join("mods").join("stream").join("golf-r");
    host.put(&stream.join("akane.zft"), b"RSC8....".as_slice());
    let pack = scan(&host, "golf", Path::new("p"));
    let why = |n: &str| {
        (pack.skipped.iter())
            .find(|f| f.path.file_name().is_some_and(|f| f == n))
            .map(|f| f.why.clone())
    };
    assert_eq!(why("ZoomStream.dll"), Some(Skipped::BundledLoader));
    assert_eq!(why("vise-vfs.asi"), Some(Skipped::BundledLoader));
    assert_eq!(why("ZoomGolf.asi"), Some(Skipped::WindowsPlugin));
    assert!(
        pack.components
            .iter()
            .any(|c| c.format == Format::ViseStream)
    );
}

/// A car recipe (`installer/car.json`): planned, and the `patches.txt` it builds the files of is
/// read once they are built, not now, when they are missing.
#[test]
fn a_car_recipe_waits_for_its_build() {
    let host = Memory::new();
    let dir = Path::new("p");
    host.put(
        &dir.join("installer").join("car.json"),
        r#"{"id":"m2","name":"BMW M2","donor":"Cypher",
            "tables":[{"file":"cars/M2/car/a.bin","archive":"packs.rpf","size":4,"parts":[[0,4,0]],
              "sha":"0000000000000000000000000000000000000000000000000000000000000000"}],
            "files":[{"file":"cars/M2/patches.txt","sha":"00"}]}"#,
    );
    host.put(
        &dir.join("files")
            .join("cars")
            .join("M2")
            .join("patches.txt"),
        "packs.rpf\t0xa934010\t4\tcar\\a.bin\n",
    );
    let pack = scan(&host, "m2", dir);
    assert!(pack.errors.is_empty(), "{:?}", pack.errors);
    let [c] = &pack.components[..] else {
        panic!("{:?}", pack.components)
    };
    assert_eq!(c.format, Format::CarRecipe);
    assert_eq!(c.support, Support::Planned(CAR_RECIPE));
    assert_eq!(c.label, "BMW M2");
}

/// hazey's standalone cars: an s21 car beside hazey's s21carloader fork (its `.dll`, its builder
/// `.exe`) and a sound plugin; the car is read, the rest set aside, each with its reason.
#[test]
fn a_hazey_car_is_an_s21_car_beside_his_loader() {
    let host = Memory::new();
    let mods = Path::new("p").join("mods");
    let car = mods.join("g468");
    host.put(
        &car.join("s21car.json"),
        r#"{"name": "g468", "grafts": [], "content": false, "sound": "jugular"}"#,
    );
    host.put(&mods.join("g468.dll"), b"");
    host.put(&mods.join("hazeyloader.dll"), b"MZ".as_slice());
    host.put(
        &mods.join("hazeyloader").join("hazeybuild.exe"),
        b"MZ".as_slice(),
    );
    host.put(
        &Path::new("p").join("SOUND").join("Gear.asi"),
        b"MZ".as_slice(),
    );
    let pack = scan(&host, "touring", Path::new("p"));
    assert_eq!(pack.components.len(), 1);
    assert_eq!(pack.components[0].format, Format::S21);
    assert_eq!(pack.components[0].adds, ["g468"]);
    let why = |n: &str| {
        (pack.skipped.iter())
            .find(|f| f.path.file_name().is_some_and(|f| f == n))
            .map(|f| f.why.clone())
    };
    assert_eq!(why("hazeyloader.dll"), Some(Skipped::BundledLoader));
    assert_eq!(why("hazeybuild.exe"), Some(Skipped::Installer));
    assert_eq!(why("Gear.asi"), Some(Skipped::WindowsPlugin));
    assert_eq!(why("g468.dll"), Some(Skipped::Switch));
}

/// An `lncar.json` with `baseCar` is a car copy of it, off when the manifest or `LNcarLoader`'s
/// `cars.json` says so; one without is refused.
#[test]
fn lncar_add_ons() {
    let host = Memory::new();
    let dir = Path::new("ln");
    let car = dir.join("mods").join("mycar");
    host.put(
        &car.join("LNcar.JSON"),
        r#"{"name": "MyCar", "displayName": "My Car", "baseCar": "Emerus",
            "models": {"hi": "mycar_hi.zft", "mid": "mycar_mid.zft", "low": "mycar.zft"}}"#,
    );
    host.put(&car.join("mycar_hi.zft"), b"model");
    let pack = scan(&host, "ln", dir);
    let [c] = pack.components.as_slice() else {
        panic!("{:?}", pack.components)
    };
    assert_eq!(c.format, Format::Lncar);
    assert_eq!(c.support, Support::Planned(COPY));
    assert_eq!(c.adds, ["mycar"]);
    let copy = c.copy.as_ref().unwrap();
    assert_eq!(
        (
            copy.name.as_str(),
            copy.shown.as_str(),
            copy.donor.as_deref()
        ),
        ("mycar", "My Car", Some("emerus"))
    );
    assert!(
        matches!(&copy.source, CopySource::Lncar(car) if car.models.len() == 3),
        "{copy:?}"
    );
    let switches = dir.join("mods").join("LNcarLoader").join("cars.json");
    host.put(&switches, r#"{"disabled": ["mycar"]}"#);
    let off = scan(&host, "ln", dir);
    assert_eq!(
        off.components[0].support,
        Support::Refused(Refusal::LncarOff)
    );
    host.put(&switches, b"{}");
    host.put(
        &car.join("LNcar.JSON"),
        r#"{"name": "mycar", "grafts": []}"#,
    );
    let legacy = scan(&host, "ln", dir);
    assert_eq!(
        legacy.components[0].support,
        Support::Refused(Refusal::NoLncarDonor)
    );
    host.put(&car.join("LNcar.JSON"), b"{");
    assert_eq!(scan(&host, "ln", dir).errors.len(), 1);
}

/// ViceHook's package (`vicemod.json`): its `data/stream/` is vise-vfs stream files, its plugin and
/// Lua mod are set aside; with `data/vicerpf-mod.json` the data is one vicerpf mod, read once; a
/// manifest the installer refuses is an error.
#[test]
fn vicehook_packages_frame_formats_read_on_their_own() {
    let host = Memory::new();
    let dir = Path::new("vh");
    host.put(&dir.join("vicemod.json"), VICEMOD);
    host.put(&dir.join("asi").join("M4Tune.asi"), b"MZ");
    host.put(&dir.join("scripts").join("m4").join("main.lua"), "-- lua");
    let data = dir.join("data");
    host.put(&data.join("stream").join("furia_hi.zft"), b"RSC8b...");
    let pack = scan(&host, "vh", dir);
    assert!(pack.errors.is_empty(), "{:?}", pack.errors);
    let streams: Vec<_> = (pack.components.iter())
        .filter(|c| c.format == Format::ViseStream)
        .collect();
    assert_eq!(streams.len(), 1, "{:?}", pack.components);
    assert_eq!(streams[0].replaces, ["furia"]);
    let why = |p: &Path| pack.skipped.iter().find(|s| s.path == p).map(|s| &s.why);
    assert_eq!(
        why(&dir.join("asi").join("M4Tune.asi")),
        Some(&Skipped::WindowsPlugin)
    );
    assert_eq!(
        why(&dir.join("scripts").join("m4").join("main.lua")),
        Some(&Skipped::Lua)
    );

    let host = Memory::new();
    host.put(&dir.join("vicemod.json"), VICEMOD);
    host.put(&data.join("vicerpf-mod.json"), r#"{"name":"m4"}"#);
    host.put(&data.join("stream").join("furia_hi.zft"), b"RSC8b...");
    let pack = scan(&host, "vh", dir);
    assert_eq!(pack.components.len(), 1, "{:?}", pack.components);
    assert_eq!(pack.components[0].path, data.join("stream"));
    assert!(pack.skipped.is_empty(), "{:?}", pack.skipped);

    let host = Memory::new();
    host.put(
        &dir.join("vicemod.json"),
        r#"{"id":"m 4","name":"x","version":"1"}"#,
    );
    assert!(
        scan(&host, "vh", dir)
            .errors
            .iter()
            .any(|e| e.to_string().contains("id m 4"))
    );
}

/// A ViceHook package's manifest.
const VICEMOD: &str = r#"{"id":"m4","name":"BMW M4","version":"1.0.0"}"#;

/// A copy's folder is the plugin's only when it starts with a 4-character number (read as a
/// `u32`), `-` and a name.
#[test]
fn a_copy_s_folder_is_four_characters_of_number_a_dash_and_a_name() {
    let order = |folder: &str| {
        let rel = Path::new("mods")
            .join("gta5cars")
            .join(folder)
            .join("files")
            .join("a.bin");
        staged::copy_of(&rel).map(|c| c.order)
    };
    assert_eq!(order("0018-supercars"), Some(18));
    assert_eq!(order("0020-pack2-x"), Some(20));
    assert_eq!(order("+020-pack2"), Some(20));
    for skipped in [
        "010-pack1",
        "00010-pack1",
        "0010-",
        "0010",
        "00a0-pack1",
        "-010-pack1",
    ] {
        assert_eq!(order(skipped), None, "{skipped}");
    }
}

/// A VISE package in a pack (`packages/<id>/`): its `stream/` and `.dgtex` are read as anywhere, its
/// byte ranges, whole game files and patches are one component; its rows and its scripts' assets
/// are set aside, its script and plugin as any package's.
#[test]
fn vise_packages_in_a_pack_are_read_whole_but_their_rows() {
    let host = Memory::new();
    let dir = Path::new("p");
    let pkg = dir.join("packages").join("vp");
    host.put(
        &pkg.join("vise.mod.json"),
        r#"{"schema":"vise.mod.v1","id":"vp","load_order":3}"#,
    );
    host.put(&pkg.join("stream").join("furia_hi.zft"), b"RSC8b...");
    host.put(&pkg.join("textures").join("furia.dgtex"), b"DGTX");
    let ranges = pkg.join("ranges");
    host.put(
        &ranges.join("ranges.json"),
        r#"{"schema":"vise.byte_ranges.v1","ranges":[{"file":"levels.rpf","offset":16,"data":"a.dat"}]}"#,
    );
    host.put(&ranges.join("a.dat"), b"MVP1");
    let version = pkg
        .join("overrides")
        .join("common")
        .join("data")
        .join("version.txt");
    host.put(&version, "1");
    host.put(&pkg.join("patches").join("a.vpatch.json"), "{}");
    let table = pkg.join("tables").join("tables.json");
    host.put(
        &table,
        r#"{"schema":"vise.table_merge.v1","vehicles":["vp"],"parts":[{"table":"rig","data":"vp.rig"}],
            "diffs":[{"entry":"handling","data":"h.s21diff"}],"clone":[{"table":"walk","from":"akane","as":"vp"}]}"#,
    );
    host.put(&pkg.join("tables").join("vp.rig"), b"rig items");
    let entries = pkg.join("entries").join("entries.json");
    host.put(
        &entries,
        r#"{"schema":"vise.stock_entries.v1","entries":[{"key":"0x0000000000000002","ext":"zmt","from":"0x0000000000000001","file":"levels.rpf"}],"x":1}"#,
    );
    let icon = pkg.join("assets").join("icon.png");
    host.put(&icon, b"PNG");
    let script = pkg.join("scripts").join("main.luau");
    host.put(&script, "-- entry\n");
    let plugin = pkg.join("plugins").join("vp.asi");
    host.put(&plugin, b"MZ");
    let pack = scan(&host, "p", dir);
    assert!(pack.errors.is_empty(), "{:?}", pack.errors);
    let of = |f: Format| pack.components.iter().filter(move |c| c.format == f);
    assert_eq!(of(Format::ViseStream).count(), 1, "{:?}", pack.components);
    assert_eq!(of(Format::ViseTextures).count(), 1, "{:?}", pack.components);
    let [c] = of(Format::VisePackage).collect::<Vec<_>>()[..] else {
        panic!("{:?}", pack.components);
    };
    assert_eq!(c.label, "vp");
    assert_eq!(
        (c.ranges.len(), c.ranges[0].offset, c.ranges[0].len),
        (1, 16, 4)
    );
    assert_eq!(c.ranges[0].data.path, ranges.join("a.dat"));
    assert_eq!(c.loose.len(), 1);
    assert_eq!(
        (c.loose[0].path.as_path(), c.loose[0].at.join("/")),
        (version.as_path(), "common/data/version.txt".to_owned())
    );
    // its rows: the names, the rig items and the clone; its diff of a table and its entries, whose
    // manifest vise-vfs rejects, left out and noted
    let rows = c.vise.as_deref().unwrap();
    assert_eq!((rows.id.as_str(), rows.load_order), ("vp", 3));
    assert_eq!(rows.car.shared.len(), 2);
    assert_eq!(rows.clones.len(), 1);
    assert!(rows.diffs.is_empty() && rows.entries.is_empty());
    let noted = |what: &str| c.notes.iter().any(|n| n.contains(what));
    assert!(noted("a diff of a shared table left out"), "{:?}", c.notes);
    assert!(noted("unknown key 'x'; left out whole"), "{:?}", c.notes);
    let why = |p: &Path| pack.skipped.iter().find(|s| s.path == p).map(|s| &s.why);
    assert_eq!(why(&table), None);
    assert_eq!(why(&icon), Some(&Skipped::PackageAssets));
    assert_eq!(why(&script), Some(&Skipped::Luau));
    assert_eq!(why(&plugin), Some(&Skipped::WindowsPlugin));
}

/// The textures of the game an `LNcarLoader` car's models name besides their own: held with
/// `.needs`, read from a headerless model's virtual block by its `virt`, its path in any case.
#[test]
fn lncar_models_name_textures_of_the_game() {
    let host = Memory::new();
    let dir = Path::new("ln");
    let car = dir.join("mods").join("mycar");
    let block = block(Textures {
        own: 7,
        external: 9,
    });
    host.put(
        &car.join("lncar.json"),
        format!(
            r#"{{"name": "mycar", "baseCar": "emerus", "models": {{"hi": "mycar_hi.zft",
            "mid": {{"path": "m/Mid.zft", "virt": {}}}, "low": "mycar.zft"}}}}"#,
            block.len()
        ),
    );
    host.put(&car.join("M").join("mid.zft"), block);
    let pack = scan(&host, "ln", dir);
    assert_eq!(pack.components[0].requests, [9]);
}
