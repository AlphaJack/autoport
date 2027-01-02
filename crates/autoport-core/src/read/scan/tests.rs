use super::recipe::CAR_RECIPE;
use super::stream::forge_package;
use super::*;
use crate::files::Memory;
use crate::model::ForgeFault;

#[test]
fn forge_package_and_bikepack_donors() {
    let ini = "[package]\nname = MyCar\ntemplate = phoenix\n[files]\ntemplate = no\n";
    assert_eq!(
        forge_package(ini),
        Some(("mycar".to_owned(), "phoenix".to_owned()))
    );
    assert_eq!(forge_package("[package]\nname = mycar\n"), None);
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "bikepack_scan");
    let zip = dir.join("bike.bikepack");
    host.put(
        &zip,
        crate::read::unpack::tests::zip(&[(
            b"pack.json",
            br#"{"name": "MyBike", "title": "My Bike", "base": "Double"}"#,
        )]),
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
    let veh = crate::read::unpack::tests::zip(&[(
        b"manifest.json",
        br#"{"name": "Mine", "donor": "Fast", "displayName": "My Car", "paints": {"1": 2},
            "entries": [{"entry": "fast_hi", "file": "a.bin", "flags": 16, "kind": 3}]}"#,
    )]);
    let put = |name: &str, json: &[u8]| {
        let f = dir.join(name);
        host.put(
            &f,
            crate::read::unpack::tests::zip(&[
                (b"package.json", json),
                (b"content/mine.o6veh", veh.as_slice()),
            ]),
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
        let sum = crate::text::hex_text(&sha2::Sha256::digest(b.as_bytes()));
        files.insert(f.into(), sum.into());
    }
    let doc = serde_json::json!({"version": 1, "build": "1.0.2.1", "modelId": "mycar",
        "modelHash": format!("{:016x}", crate::hash::name_hash("mycar")),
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

#[test]
fn loose_models_textures_and_blocks() {
    use sha2::Digest as _;
    let host = Memory::new();
    let dir = Path::new("p");
    let files = dir.join("Car").join("files");
    host.put(&files.join("furia_hi.zft"), b"RSC8b...");
    host.put(&files.join("notes.zft"), b"not a resource");
    host.put(&files.join("inside.dgtex"), b"DGTX");
    host.put(&files.join("setup.ps1"), "Copy levels.rpf; levels.rpf");
    host.put(&files.join("luzes").join("4096.antes"), b"old!");
    host.put(&files.join("luzes").join("4096.bmw"), b"new!");
    host.put(&files.join("luzes").join("8192.bmw"), b"lone");
    let pack = scan(&host, "car", dir);
    let of = |f| pack.components.iter().find(|c| c.format == f).unwrap();
    assert_eq!(of(Format::LooseModels).replaces, ["furia"]);
    assert_eq!(of(Format::ViseTextures).support, Support::Ready);
    let r = &of(Format::BeforeAfter).ranges;
    assert_eq!(
        (r.len(), r[0].file.as_str(), r[0].offset),
        (1, "levels.rpf", 4096)
    );
    assert_eq!(r[0].old_sha256, Some(sha2::Sha256::digest(b"old!").into()));
    let packs = vec![pack];
    let staged = crate::write::package::stage(&crate::plan::assets::cars(
        &host,
        &packs,
        &crate::plan::plan(&packs),
    ));
    let mut rels: Vec<&str> = staged
        .iter()
        .map(|s| s.rel.split_once('/').unwrap().0)
        .collect();
    rels.sort_unstable();
    assert_eq!(rels, ["stream", "textures"]);
}

/// A `FiveM` resource for V (RSC7 models, `.lua`), in two editions: nothing staged, the
/// scripts not offered to VISE.
#[test]
fn v_stream_folder_is_refused() {
    let host = Memory::new();
    let dir = Path::new("p");
    for edition in ["FiveMEnhanced", "FiveMLegacy"] {
        let res = dir.join(edition).join("CAR");
        host.put(&res.join("stream").join("car.yft"), b"RSC7\xa2...");
        host.put(&res.join("fxmanifest.lua"), "fx_version 'cerulean'");
    }
    let pack = scan(&host, "car", dir);
    assert_eq!(pack.components.len(), 2);
    assert!(
        pack.components
            .iter()
            .all(|c| c.support == Support::Refused(Refusal::VResources))
    );
    assert!(pack.skipped.iter().all(|f| f.why == Skipped::Lua));
    let packs = vec![pack];
    let plan = crate::plan::plan(&packs);
    assert_eq!(
        crate::write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan)),
        Vec::new()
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

/// One car in two editions side by side: the package has one folder per pack, so only the
/// first is used; an RSC7 file beside the game's models is not staged.
#[test]
fn same_files_in_two_stream_folders() {
    let host = Memory::new();
    let dir = Path::new("p");
    for (edition, body) in [("A", b"RSC8 a"), ("B", b"RSC8 b")] {
        let stream = dir.join(edition).join("stream");
        host.put(&stream.join("akane.zft"), body);
    }
    host.put(&dir.join("A").join("stream").join("akane.ytd"), b"RSC7....");
    let pack = scan(&host, "car", dir);
    let streams: Vec<_> = pack
        .components
        .iter()
        .filter(|c| c.format == Format::ViseStream)
        .collect();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0].support, Support::Ready);
    assert!(
        matches!(&streams[1].support, Support::Refused(Refusal::SameFiles(first)) if first.starts_with("A"))
    );
    let packs = vec![pack];
    let plan = crate::plan::plan(&packs);
    let staged = crate::write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan));
    assert_eq!(staged.len(), 1);
    assert!(staged[0].src.starts_with(dir.join("A")));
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

/// ViceHook's loose files at game paths (`data/<mount>/<path>`): one component of whole game files
/// by their path in the mount; those vise-vfs takes as no mount's set aside, named in the report.
#[test]
fn vicehook_loose_files_are_whole_game_files() {
    let host = Memory::new();
    let dir = Path::new("vh");
    host.put(&dir.join("vicemod.json"), VICEMOD);
    let data = dir.join("data");
    let version = data.join("common").join("data").join("version.txt");
    host.put(&version, "1");
    let archive = data.join("g").join("common.rpf");
    host.put(&archive, b"RPF8");
    let top = data.join("readme.txt");
    host.put(&top, "read me");
    let textures = data.join("textures").join("notes.txt");
    host.put(&textures, "notes");
    let patched = data.join("common").join("patches").join("a.xml");
    host.put(&patched, "<a/>");
    let pack = scan(&host, "vh", dir);
    assert!(pack.errors.is_empty(), "{:?}", pack.errors);
    let [mounted] = pack.components.as_slice() else {
        panic!("{:?}", pack.components);
    };
    assert_eq!(
        (mounted.format, mounted.label.as_str()),
        (Format::MountedFiles, "BMW M4")
    );
    let mut at: Vec<(&Path, String, u64)> = (mounted.loose.iter())
        .map(|l| (l.path.as_path(), l.at.join("/"), l.len))
        .collect();
    at.sort();
    assert_eq!(
        at,
        [
            (version.as_path(), "common/data/version.txt".to_owned(), 1),
            (archive.as_path(), "g/common.rpf".to_owned(), 4),
        ]
    );
    let why = |p: &Path| pack.skipped.iter().find(|s| s.path == p).map(|s| &s.why);
    for left in [&top, &textures, &patched] {
        assert_eq!(why(left), Some(&Skipped::MountedFile), "{}", left.display());
    }
    let packs = vec![pack];
    let report = crate::report::render(&packs, &crate::plan::plan(&packs));
    assert!(
        report.contains("ViceHook package, not loaded: ") && report.contains("readme.txt"),
        "{report}"
    );
}

/// A V Cars 1.3 pack at `dir`: the car `<dir>car` in its stream folder, and the pack's shared
/// files in a copy for its plugin, numbered `order` (`mods/gta5cars/<order>-<name>/files/`): the
/// vehicle catalogue (`body`), the handling table, the audio metadata, a script and a plugin.
fn staged_pack(host: &Memory, dir: &Path, order: &str, body: &[u8]) {
    let mods = dir.join("mods");
    let car = format!("{}car", dir.display());
    let addon = mods.join("stream").join("pack1").join(&car).join("addon");
    for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
        host.put(&addon.join(format!("{car}{s}")), b"RSC8....".as_slice());
    }
    let files = mods.join("gta5cars").join(order).join("files");
    let copied = files.join("mods");
    let shared = [
        copied
            .join("stream")
            .join("pack1")
            .join("lights_and_vehicleinfo.zmt.bin"),
        copied
            .join("platform")
            .join("data")
            .join("vehiclehandling.zmt.bin"),
        copied
            .join("audio")
            .join("config")
            .join("game_common.dat581.rel.bin"),
        files.join("scripts").join("cars.luau.bin"),
        files.join("plugins").join("car_traffic.asi.bin"),
    ];
    for f in shared {
        host.put(&f, body);
    }
    host.put(&dir.join("plugins").join("pack.asi"), b"MZ");
}

/// The V Cars packs 1.3: the shared files in the plugin's copy are read in their place, so the
/// car is ready with the catalogue's rows; the copy's scripts and plugins are set aside, and
/// nothing of the copy is a component of its own.
#[test]
fn a_plugin_s_staged_copy_is_read_in_place() {
    let host = Memory::new();
    let dir = Path::new("p");
    staged_pack(&host, dir, "0010-supercars", b"RSC8 a");
    let pack = scan(&host, "v", dir);
    assert_eq!(pack.components.len(), 1, "{:?}", pack.components);
    let c = &pack.components[0];
    assert_eq!(c.format, Format::ViseStream);
    assert_eq!(c.adds, ["pcar"]);
    assert_eq!(c.support, Support::Ready);
    assert!(c.copy.is_none());
    let staged = c.staged.as_ref().unwrap();
    assert_eq!(staged.order, 10);
    assert_eq!(staged.at, Path::new("mods").join("stream"));
    let why = |name: &str| {
        (pack.skipped.iter())
            .find(|s| lower_name(&s.path) == name)
            .map(|s| s.why.clone())
    };
    assert_eq!(why("cars.luau.bin"), Some(Skipped::Luau));
    assert_eq!(why("car_traffic.asi.bin"), Some(Skipped::WindowsPlugin));
    assert_eq!(why("pack.asi"), Some(Skipped::WindowsPlugin));
}

/// Of the kept packs' copies the highest numbered is staged, for every pack's folder: the
/// catalogue in it by its own name, the audio metadata in vise-vfs's loose mount, and not the
/// handling table (its rows go in the shared tables) nor the scripts and plugins.
#[test]
fn the_highest_numbered_copy_of_the_kept_packs_is_staged() {
    let host = Memory::new();
    let packs: Vec<Pack> = [("a", "0010-supercars"), ("b", "0015-pack3")]
        .into_iter()
        .map(|(id, order)| {
            let dir = Path::new(id);
            staged_pack(&host, dir, order, id.as_bytes());
            scan(&host, id, dir)
        })
        .collect();
    let plan = crate::plan::plan(&packs);
    let staged = crate::write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan));
    let of = |end: &str| -> Vec<&crate::vise::Staged> {
        staged.iter().filter(|s| s.rel.ends_with(end)).collect()
    };
    let catalogues = of("/pack1/lights_and_vehicleinfo.zmt");
    assert_eq!(catalogues.len(), 2, "{staged:?}");
    assert!(catalogues.iter().all(|s| s.src.starts_with("b")));
    let audio = of("game_common.dat581.rel");
    assert_eq!(audio.len(), 1);
    assert_eq!(
        audio[0].rel,
        "overrides/audio/config/game_common.dat581.rel"
    );
    assert!(audio[0].src.starts_with("b"));
    assert_eq!(of("vehiclehandling.zmt").len(), 0);
    let bin = |s: &&crate::vise::Staged| {
        Path::new(&s.rel)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("bin"))
    };
    assert_eq!(staged.iter().filter(bin).count(), 0);
    for car in ["acar", "bcar"] {
        assert_eq!(of(&format!("/addon/{car}.zft")).len(), 1);
    }
}

/// Of equally numbered copies (V Cars 1.3: `0010` for Pack 1, Pack 2 and the Vigilante) the one
/// with the greatest folder name is staged, as the packs' 1.4.0 plugin picks it, whatever the
/// packs' order.
#[test]
fn of_equally_numbered_copies_the_greatest_folder_name_is_staged() {
    let host = Memory::new();
    let packs: Vec<Pack> = [
        ("a", "0010-pack2"),
        ("b", "0010-vigilante"),
        ("c", "0010-pack1"),
    ]
    .into_iter()
    .map(|(id, order)| {
        let dir = Path::new(id);
        staged_pack(&host, dir, order, id.as_bytes());
        scan(&host, id, dir)
    })
    .collect();
    let plan = crate::plan::plan(&packs);
    let staged = crate::write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan));
    let catalogues: Vec<_> = (staged.iter())
        .filter(|s| s.rel.ends_with("/pack1/lights_and_vehicleinfo.zmt"))
        .collect();
    assert_eq!(catalogues.len(), 3, "{staged:?}");
    assert!(catalogues.iter().all(|s| s.src.starts_with("b")));
}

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

/// A Vehicle Forge package outside any `stream` folder, with its installer's prepared install
/// (the Lamborghini Revuelto add-on C41): the car is a car copy of its template, the first
/// variant's audio metadata is served whole by its path, and the rest of the registry (its
/// catalogue, handling and the other variant) is set aside, no component of its own.
#[test]
fn a_forge_package_with_its_prepared_audio() {
    let host = Memory::new();
    let dir = Path::new("rev");
    let package = dir.join("package");
    host.put(
        &package.join("rvr-package.ini"),
        "[package]\nname = mycar\ntemplate = vitello\n",
    );
    for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
        host.put(
            &package.join("addon").join(format!("mycar{s}")),
            b"RSC8....".as_slice(),
        );
    }
    let registry = dir.join("registry");
    let audio = |variant: &str| {
        registry
            .join(variant)
            .join("mods")
            .join("audio")
            .join("config")
            .join("game_common.dat581.rel")
    };
    host.put(&audio("only"), b"audio".as_slice());
    host.put(&audio("with-other"), b"audio".as_slice());
    let only = registry.join("only").join("mods");
    let catalogue = only
        .join("stream")
        .join("gen")
        .join("lights_and_vehicleinfo.zmt");
    host.put(&catalogue, b"RSC8....".as_slice());
    host.put(
        &only
            .join("platform")
            .join("data")
            .join("vehiclehandling.zmt"),
        b"PSIN".as_slice(),
    );
    let mut pack = scan(&host, "rev", dir);
    assert_eq!(pack.components.len(), 1, "{:?}", pack.components);
    let c = &pack.components[0];
    assert_eq!(c.copy.as_ref().unwrap().donor.as_deref(), Some("vitello"));
    assert_eq!(c.path, package.join("addon"));
    assert_eq!(
        c.loose,
        [LooseFile {
            path: audio("only"),
            at: vec![
                "audio".into(),
                "config".into(),
                "game_common.dat581.rel".into()
            ],
            len: 5,
        }]
    );
    assert!(
        c.notes.iter().any(|n| n.starts_with("only: ")),
        "{:?}",
        c.notes
    );
    let prepared: Vec<&Path> = (pack.skipped.iter())
        .filter(|s| s.why == Skipped::Prepared)
        .map(|s| s.path.as_path())
        .collect();
    assert_eq!(prepared.len(), 3, "{prepared:?}");
    assert!(prepared.contains(&catalogue.as_path()));
    // built, the car stages the file by the path the game opens it by
    pack.components[0].support = Support::Ready;
    let packs = vec![pack];
    let staged = crate::write::package::stage(&crate::plan::assets::cars(
        &host,
        &packs,
        &crate::plan::plan(&packs),
    ));
    assert!(
        staged
            .iter()
            .any(|s| s.rel == "overrides/audio/config/game_common.dat581.rel"
                && s.src == audio("only")),
        "{staged:?}"
    );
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
    let block = crate::read::formats::lncar::tests::block(7, 9);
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
