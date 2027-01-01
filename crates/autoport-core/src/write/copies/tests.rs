use super::sources::own_model;
use super::*;
use crate::files::{Files as _, Memory};
use crate::model::CopySource;
use crate::read::register::Renaming;

#[test]
fn own_files_are_the_models_and_the_texture_dictionary() {
    for f in ["Mine.zft", "mine_mid.zft", "mine_HI.zft", "mine.ztd"] {
        assert_eq!(
            own_model(CarFile {
                car: "mine",
                file: f
            }),
            Some(f.to_ascii_lowercase())
        );
    }
    for f in ["mine_hi.ztd", "other.zft", "mine.zmt", "mine_lo.zft"] {
        assert_eq!(
            own_model(CarFile {
                car: "mine",
                file: f
            }),
            None
        );
    }
}
use crate::ir::Format;
use vicerpf_cars::texttable;
use vicerpf_core::hash::joaat;

/// Kept car copies give the catalogue their donors, a handling row when they have a
/// `handlinginfo` of their own, and a Vehicle Forge add-on's catalogue values.
#[test]
fn copies_give_the_catalogue_donors_and_handling() {
    let host = Memory::new();
    let dir = PathBuf::from("catin");
    let comp = |name: &str| {
        let built = dir.join(name);
        host.put_dir(&built.join(ADDON));
        let mut c = Component::new(Format::BikePack, dir.join(name), name);
        c.copy = Some(CarCopy {
            name: name.into(),
            shown: name.into(),
            donor: Some("donor1".into()),
            source: CopySource::ZipModels,
        });
        c.built = Some(built);
        c
    };
    let (with, without, own) = (comp("withrow"), comp("norow"), comp("ownrows"));
    host.put(&dir.join("ownrows").join(PIECE), *b"S21REG01");
    host.put(&dir.join("ownrows").join(RECORDS), "42\nnot a name\n7");
    assert_eq!(own_names(&host, &dir.join("ownrows")), [0x2a, 7]);
    assert_eq!(own_names(&host, &dir.join("norow")), Vec::<u32>::new());
    let info = dir
        .join("withrow")
        .join(ADDON)
        .join("withrow_handlinginfo.zmt");
    host.put(&info, *b"h");
    let manifest = dir.join("withrow").join(crate::read::forge::MANIFEST);
    host.put(&manifest, br#"{"vehicleClass": "SPORT"}"#.as_slice());
    let packs = vec![Pack {
        id: "p".into(),
        root: dir.clone(),
        components: vec![with, without, own],
        skipped: Vec::new(),
        errors: Vec::new(),
    }];
    let plan = Plan {
        kept: (0..3)
            .map(|component| crate::plan::At { pack: 0, component })
            .collect(),
        ..Plan::default()
    };
    let mut stock = catalogue::Stock::synthetic(&[]);
    catalogue_inputs(&host, &packs, &plan, &mut stock);
    assert_eq!(stock.donors["withrow"], "donor1");
    assert_eq!(stock.donors["norow"], "donor1");
    // its own records go in the catalogue, not a clone of its donor's
    assert!(!stock.donors.contains_key("ownrows"));
    assert_eq!(stock.handling.iter().collect::<Vec<_>>(), ["withrow"]);
    assert_eq!(stock.sets.keys().collect::<Vec<_>>(), ["withrow"]);
}

/// A `.bikepack`'s models and data files, in its `bike/` folder, over `car copy` of its `base`,
/// and its handling values in the copied record.
#[test]
fn a_bikepack_s_models_over_the_copy() {
    use vicerpf_cars::newcar::tests::MASS;
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "bikepack_models");
    let mut game = Game::fixture(&host, &dir);
    let zip = dir.join("bike.bikepack");
    let mass = format!(
        r#"{{"handling": {{"{}/{}": [1234.5]}}}}"#,
        &MASS[0][3..],
        &MASS[1][3..]
    );
    host.put(
        &zip,
        unpack::tests::zip(&[
            (b"pack.json", mass.as_bytes()),
            (b"bike/mybike.zft", b"own model"),
            (b"bike/MyBike_hi.zft", b"own hi model"),
            (b"bike/other.zft", b"not this car's"),
            (b"bike/vehicleinfo.zmt", b"own record"),
            (b"bike/nothing.zmt", b"no record of a car"),
        ]),
    );
    let mut c = Component::new(Format::BikePack, zip, "My Bike");
    let copy = CarCopy {
        name: "mybike".into(),
        shown: "My Bike".into(),
        donor: Some(crate::fixture::CAR.into()),
        source: CopySource::ZipModels,
    };
    c.copy = Some(copy.clone());
    let files = mod_files(&mut game, &c, &copy, &mut Vec::new()).unwrap();
    assert_eq!(files["stream/mybike.zft"], b"own model");
    assert_eq!(files["stream/mybike_hi.zft"], b"own hi model");
    // the copy's own `_mid` stays, and nothing of another car comes in
    assert!(files.contains_key("stream/mybike_mid.zft"));
    assert!(
        !files
            .keys()
            .any(|k| k.contains("other") || k.contains("nothing"))
    );
    assert_eq!(
        files[&carcopy::record_path(CarFile {
            car: "mybike",
            file: "vehicleinfo"
        })],
        b"own record"
    );
    let handling = String::from_utf8_lossy(&files[&bikepack::patch_path()]).into_owned();
    assert!(handling.contains(">1234.5<"), "{handling}");
}

/// An `OpenSix` package's vehicle pack: its models, made from its donor's, over `car copy` of that
/// donor, each under the `RSC8` head of the size words its flags give.
#[test]
fn an_opensix_vehicle_s_models_over_the_copy() {
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "opensix_models");
    let mut game = Game::fixture(&host, &dir);
    let body: Vec<u8> = (0..32).collect();
    let manifest = format!(
        r#"{{"name": "mine", "donor": "{car}", "entries": [
            {{"entry": "{car}", "file": "a.bin", "flags": 77309411350, "kind": 3}},
            {{"entry": "{car}_hi", "file": "b.bin", "flags": 77309411350, "kind": 3}}]}}"#,
        car = crate::fixture::CAR
    );
    let veh = unpack::tests::zip(&[
        (b"manifest.json", manifest.as_bytes()),
        (b"a.bin", body.as_slice()),
        (b"b.bin", body.as_slice()),
    ]);
    let file = dir.join("mine.o6mod");
    host.put(
        &file,
        unpack::tests::zip(&[
            (
                b"package.json",
                br#"{"items": [{"type": "vehicle", "file": "content/mine.o6veh"}]}"#,
            ),
            (b"content/mine.o6veh", veh.as_slice()),
        ]),
    );
    let mut c = Component::new(Format::OpenSixVehicle, file, "Mine");
    let copy = CarCopy {
        name: "mine".into(),
        shown: "Mine".into(),
        donor: Some(crate::fixture::CAR.into()),
        source: CopySource::OpenSix(Some("content/mine.o6veh".into())),
    };
    c.copy = Some(copy.clone());
    let files = mod_files(&mut game, &c, &copy, &mut Vec::new()).unwrap();
    for model in ["stream/mine.zft", "stream/mine_hi.zft"] {
        assert_eq!(&files[model][..4], b"RSC8", "{model}");
        assert_eq!(&files[model][16..], &body[..], "{model}");
    }
    // the copy's own `_mid` stays
    assert!(!files["stream/mine_mid.zft"].ends_with(&body));
    assert_eq!(
        built_name(&c),
        format!("{}#content/mine.o6veh", c.path.to_string_lossy())
    );
}

/// A vicerpf mod with no new car: its patch put in the game's table, staged as the car
/// copies' tables are; an entry the game doesn't have is logged.
#[test]
fn a_vicerpf_mod_with_no_car_changes_the_game_s_tables() {
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "nocar_mod");
    let mut game = Game::fixture(&host, &dir);
    let made = carcopy::copy(
        &mut game,
        Renaming {
            donor: crate::fixture::CAR,
            name: "nocarx",
        },
        None,
    )
    .unwrap();
    let packs_dir = dir.join("packs");
    let m = packs_dir.join("nocar");
    let patch = bikepack::patch_path();
    let files = [
        ("vicerpf-mod.json", br#"{"name": "nocar"}"#.to_vec()),
        (patch.as_str(), made.files[&patch].clone()),
        ("data.rpf/data/nothing.zmt", b"no such entry".to_vec()),
    ];
    for (rel, bytes) in files {
        host.put(&m.join(rel), bytes);
    }
    let packs = [scan::scan(&host, "nocar", &m)];
    let c = &packs[0].components[0];
    assert!(c.copy.is_none() && no_car_mod(c), "{c:?}");
    let files = folder_files(&host, &c.path).unwrap();
    let i = carcopy::install(&mut game, &[&files], Vec::new()).unwrap();
    assert!(i.tables.contains_key("vehiclehandling.zmt"));
    assert!(
        i.left_out
            .iter()
            .any(|l| l.starts_with("data.rpf/data/nothing.zmt: ")),
        "{:?}",
        i.left_out
    );
}

/// A Czft add-on's own handling row, from the installer's whole table, in the copied record.
#[test]
fn a_czft_add_on_s_own_handling_row() {
    use vicerpf_cars::newcar::tests::{MASS, handled};
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "czft_handling");
    let mut game = Game::fixture(&host, &dir);
    let car = dir.join("car").join("czcar");
    host.put_dir(&car);
    let own: &[_] = &[(MASS, 1000.0)];
    let mine: &[_] = &[(MASS, 1234.5)];
    let table = handled(&[
        ("fast", 11, "", own),
        ("other", 12, "", own),
        ("fast", 13, "", own),
        ("czcar", 14, "", mine),
    ]);
    host.put(&dir.join("car").join("vehiclehandling.zmt"), table);
    let mut c = Component::new(Format::CzftAddon, car, "czcar");
    let copy = CarCopy {
        name: "czcar".into(),
        shown: "czcar".into(),
        donor: Some(crate::fixture::CAR.into()),
        source: CopySource::Models,
    };
    c.copy = Some(copy.clone());
    let mut log = Vec::new();
    let files = mod_files(&mut game, &c, &copy, &mut log).unwrap();
    let handling = String::from_utf8_lossy(&files[&bikepack::patch_path()]).into_owned();
    assert!(handling.contains(">1234.5<"), "{handling}");
    assert_eq!(
        log,
        [
            // the row's own number (the fixture's second field) and its mass
            "vehiclehandling.zmt: 1 values and 1 fields of its own"
        ]
    );
}

/// An installed Vehicle Forge add-on's `handlingOverrides`, in the copied record, and its own
/// name among the copy's labels.
#[test]
fn a_forge_add_on_s_handling_overrides() {
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "forge_overrides");
    let mut game = Game::fixture(&host, &dir);
    let car = dir.join("forgecar");
    host.put_dir(&car);
    let key = |k: &str| format!("{:08x}", hash::joaat_exact(k));
    let manifest = serde_json::json!({"modelId": "forgecar",
        "handlingOverrides": {"fMass": 1234.5}, "labelVersion": 1,
        "identity": {"name": "Forge Car", "manufacturer": ""},
        "localization": {key("vsdk_name_forgecar"): "Forge Car", key("vsdk_make_forgecar"): ""}});
    host.put(
        &car.join(crate::read::forge::MANIFEST),
        manifest.to_string(),
    );
    let mut c = Component::new(Format::ViseStream, car, "forgecar");
    // decoded when scanned
    let manifest = crate::read::forge::Manifest::from(manifest);
    c.forge = Some(crate::read::forge::edits(&manifest).unwrap());
    let copy = CarCopy {
        name: "forgecar".into(),
        shown: "forgecar".into(),
        donor: Some(crate::fixture::CAR.into()),
        source: CopySource::Models,
    };
    c.copy = Some(copy.clone());
    let files = mod_files(&mut game, &c, &copy, &mut Vec::new()).unwrap();
    let handling = String::from_utf8_lossy(&files[&bikepack::patch_path()]).into_owned();
    assert!(handling.contains(">1234.5<"), "{handling}");
    let labels = &files[&carcopy::labels::english()];
    let labels = texttable::from_json(labels).unwrap();
    let name = joaat("vsdk_name_forgecar");
    assert!(labels.contains(&(name, "Forge Car".into())), "{labels:?}");
}

/// A pack holding `components`, as `build` and `shared` take it.
fn pack(components: Vec<Component>) -> Pack {
    Pack {
        id: "p".into(),
        root: PathBuf::from("packs"),
        components,
        skipped: Vec::new(),
        errors: Vec::new(),
    }
}

/// A car copy of the test game's car named `name`, waiting to be built, with its own model in
/// `packs/<name>`.
fn waiting_copy(host: &Memory, dir: &Path, name: &str, donor: Option<&str>) -> Component {
    let car = dir.join("packs").join(name);
    host.put(&car.join(format!("{name}.zft")), *b"own model");
    let mut c = Component::new(Format::Vicerpf, car, name);
    c.support = Support::Planned("car copy");
    c.adds = vec![name.to_owned()];
    c.copy = Some(CarCopy {
        name: name.into(),
        shown: name.into(),
        donor: donor.map(str::to_owned),
        source: CopySource::Models,
    });
    c
}

/// The staged files' paths in the package.
fn rels(staged: &[Staged]) -> Vec<&str> {
    staged.iter().map(|s| s.rel.as_str()).collect()
}

/// A car copy is built once into the cache, its own model among its mod files, and taken from
/// there while its inputs stay; a copy with no donor is refused with the reason.
#[test]
fn a_car_copy_is_built_once_and_refused_without_a_donor() {
    let host = Memory::new();
    let dir = crate::fixture::tests::game_with_exe(&host, "copies_build");
    let cache = dir.join("cache");
    let mut packs = vec![pack(vec![
        waiting_copy(&host, &dir, "mine", Some(crate::fixture::CAR)),
        waiting_copy(&host, &dir, "nodonor", None),
        // not waiting: left alone
        Component::new(Format::Vicerpf, dir.join("packs").join("ready"), "ready"),
    ])];
    packs[0].components[2].copy = packs[0].components[0].copy.clone();
    let log = build(&host, &mut packs, &dir, Cache(&cache));
    let [mine, nodonor, ready] = &packs[0].components[..] else {
        panic!("{:?}", packs[0].components);
    };
    assert!(matches!(mine.support, Support::Ready), "{log:?}");
    assert!(
        log.iter()
            .any(|l| l.starts_with("p / mine: car copy of fast: ") && l.ends_with(" add-on files")),
        "{log:?}"
    );
    let built = mine.built.clone().unwrap();
    assert_eq!(
        host.get(&built.join(MOD).join("stream").join("mine.zft")),
        Some(b"own model".to_vec())
    );
    assert!(host.is_file(&built.join(STAMP)));
    assert!(matches!(nodonor.support, Support::Refused(_)));
    assert!(nodonor.built.is_none());
    assert!(
        log.contains(&"p / nodonor: no car copy: no donor".to_owned()),
        "{log:?}"
    );
    assert!(ready.built.is_none());
    assert_eq!(log.len(), 2, "{log:?}");
    // built again with the same inputs: taken from the cache
    packs[0].components[0].support = Support::Planned("car copy");
    let again = build(&host, &mut packs[..], &dir, Cache(&cache));
    assert_eq!(again, ["p / mine: car copy made earlier"]);
    assert!(matches!(packs[0].components[0].support, Support::Ready));
    assert_eq!(packs[0].components[0].built.as_ref(), Some(&built));
}

/// With no executable in the game folder, nothing is copied: the car is refused, and the shared
/// tables are logged as not made and stage nothing.
#[test]
fn no_game_no_car_copy_and_no_shared_tables() {
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "copies_noexe");
    let cache = dir.join("cache");
    let mut packs = vec![pack(vec![waiting_copy(
        &host,
        &dir,
        "mine",
        Some(crate::fixture::CAR),
    )])];
    let log = build(&host, &mut packs, &dir, Cache(&cache));
    assert!(
        matches!(packs[0].components[0].support, Support::Refused(_)),
        "{log:?}"
    );
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].starts_with("p / mine: no car copy: "), "{log:?}");
    assert!(log[0].contains(game::EXE), "{log:?}");
    // the model it adds still wants room in the pool: not made without the game
    let plan = Plan {
        kept: vec![crate::plan::At {
            pack: 0,
            component: 0,
        }],
        ..Plan::default()
    };
    let out = shared(&host, &packs, &plan, &dir, Cache(&cache));
    assert!(
        out.log
            .last()
            .is_some_and(|l| l.starts_with("new cars' shared tables: ")),
        "{:?}",
        out.log
    );
    assert_eq!(rels(&out.staged), Vec::<&str>::new());
    assert_eq!(out.serve, Vec::new());
    assert_eq!(out.rows, Vec::<String>::new());
    // nothing kept: nothing made, nothing logged
    let none = shared(&host, &packs, &Plan::default(), &dir, Cache(&cache));
    assert_eq!(none.log, Vec::<String>::new());
}

/// A kept car copy's shared tables: the vehicle model pool raised by the model it adds, staged
/// in the package and as byte ranges of `data.rpf`, not `data.rpf` whole; made once, then read
/// back from the cache the same.
#[test]
fn a_kept_copy_s_shared_tables_are_staged_then_cached() {
    let host = Memory::new();
    let dir = crate::fixture::tests::game_with_exe(&host, "copies_shared");
    let cache = dir.join("cache");
    let mut packs = vec![pack(vec![waiting_copy(
        &host,
        &dir,
        "mine",
        Some(crate::fixture::CAR),
    )])];
    let log = build(&host, &mut packs, &dir, Cache(&cache));
    assert!(packs[0].components[0].built.is_some(), "{log:?}");
    let plan = Plan {
        kept: vec![crate::plan::At {
            pack: 0,
            component: 0,
        }],
        ..Plan::default()
    };
    let out = shared(&host, &packs, &plan, &dir, Cache(&cache));
    let models = crate::fixture::VEHICLE_MODELS;
    let pool = format!(
        "{}: {} pool {models} -> {}, for 1 added models",
        gameconfig::NAME,
        gameconfig::VEHICLE_POOL,
        models + 1
    );
    assert!(out.log.contains(&pool), "{:?}", out.log);
    let staged = rels(&out.staged);
    for rel in [
        "stream/_shared/gameconfig.zmt",
        "overrides/platform/data/gameconfig.zmt",
    ] {
        assert!(staged.contains(&rel), "{rel}: {staged:?} {:?}", out.log);
    }
    assert!(!staged.contains(&"overrides/g/data.rpf"), "{staged:?}");
    assert_eq!(ranged_pool(&host, &dir, &out.serve), models + 1);
    let again = shared(&host, &packs, &plan, &dir, Cache(&cache));
    assert_eq!(
        again.log.last().map(String::as_str),
        Some("new cars' shared tables made earlier")
    );
    assert_eq!(rels(&again.staged), staged);
    assert_eq!(again.serve, out.serve);
    assert_eq!(again.catalogue, out.catalogue);
}

/// A cache of the shared tables reads back as written: the staged files but its own dot files,
/// the byte ranges by `<file>@<hex offset>`, the game files rebuilt whole and the log.
#[test]
fn the_shared_tables_cache_reads_back() {
    let host = Memory::new();
    let dir = PathBuf::from("cache").join("carcopy").join("shared");
    host.put(
        &dir.join("stream").join("_shared").join("gameconfig.zmt"),
        *b"t",
    );
    host.put(&dir.join(SERVE).join("data.rpf@1f"), *b"xy");
    host.put(
        &dir.join(UNSIGNED)
            .join("overrides")
            .join("g")
            .join("data.rpf"),
        *b"whole",
    );
    host.put(
        &dir.join(UNSIGNED).join("other").join("data.rpf"),
        *b"not staged whole",
    );
    host.put(&dir.join(LOG), "one\ntwo");
    let out = cached(&host, &dir).unwrap();
    assert_eq!(rels(&out.staged), ["stream/_shared/gameconfig.zmt"]);
    let [range] = &out.serve[..] else {
        panic!("{:?}", out.serve);
    };
    assert_eq!((range.file.as_str(), range.offset), ("data.rpf", 0x1f));
    assert_eq!(range.bytes.as_ref(), b"xy");
    let [whole] = &out.unsigned[..] else {
        panic!("{:?}", out.unsigned);
    };
    assert_eq!(whole.file, "data.rpf");
    assert_eq!(whole.staged.rel, "overrides/g/data.rpf");
    assert_eq!(out.log, ["one", "two"]);
    assert_eq!(out.catalogue, None);
    // the s21 cars' catalogue staged: its decoded copy is wanted too
    host.put(&dir.join(crate::write::package::CATALOGUE), *b"c");
    assert!(matches!(cached(&host, &dir), Err(Error::Io(_))));
    host.put(&dir.join(CATALOGUE), *b"decoded");
    assert_eq!(
        cached(&host, &dir).unwrap().catalogue,
        Some(b"decoded".to_vec())
    );
}

/// A damaged cache of the shared tables is not used: a range with no offset, or one not in hex.
#[test]
fn a_damaged_shared_tables_cache_is_refused() {
    let host = Memory::new();
    let (named, hex) = (PathBuf::from("named"), PathBuf::from("hex"));
    host.put(&named.join(SERVE).join("data.rpf"), *b"z");
    host.put(&hex.join(SERVE).join("data.rpf@zz"), *b"z");
    assert!(matches!(cached(&host, &named), Err(Error::RangeName)));
    assert!(matches!(cached(&host, &hex), Err(Error::RangeOffset(_))));
    assert_eq!(Error::RangeName.to_string(), "bad range name");
}

/// The vehicle model pool the game in `dir` reads with the byte ranges of `serve` laid over its
/// `data.rpf` (as vise-vfs serves them): what the old whole `overrides/g/data.rpf` held.
fn ranged_pool(host: &Memory, dir: &Path, serve: &[Serve]) -> u32 {
    let mut data = Vec::from(host.read(&dir.join(gameconfig::ARCHIVE)).unwrap());
    for range in serve.iter().filter(|r| r.file == gameconfig::ARCHIVE) {
        let at = usize::try_from(range.offset).unwrap();
        data[at..at + range.bytes.len()].copy_from_slice(&range.bytes);
    }
    let ranged = crate::fixture::tests::game_with_exe(host, "copies_ranged");
    host.put(&ranged.join(gameconfig::ARCHIVE), data);
    let mut game = Game::fixture(host, &ranged);
    let archives = game.archives_mut();
    let (archive, entry) = archives
        .find(gameconfig::ARCHIVE, hash::name_hash(gameconfig::NAME))
        .unwrap();
    gameconfig::vehicle_pool(&archives.read_entry(archive, &entry).unwrap())
        .unwrap()
        .1
}

/// The package paths of the game files rebuilt whole.
#[test]
fn a_game_file_rebuilt_whole_by_its_package_path() {
    assert_eq!(whole_file("overrides/g/common.rpf"), Some("common.rpf"));
    assert_eq!(whole_file("overrides/platform/data/gameconfig.zmt"), None);
    assert_eq!(whole_file("stream/g/common.rpf"), None);
}

/// A loose add-on set's own sheet is found in its folder whatever its case, not in a folder of
/// it; a set with none names no donor.
#[test]
fn a_set_s_donor_comes_from_its_own_sheet() {
    let host = Memory::new();
    let game_dir = crate::fixture::game(&host, "copies_sheet");
    let mut game = Game::fixture(&host, &game_dir);
    let set = PathBuf::from("set");
    let sheet = set.join("MINE_VehicleInfoStr.zmt");
    host.put(&sheet, *b"sheet");
    host.put(&set.join("sub").join("other_vehicleinfostr.zmt"), *b"sheet");
    assert_eq!(set_sheet(&host, &set, "mine"), Some(sheet));
    assert_eq!(set_sheet(&host, &set, "other"), None);
    let c = Component::new(Format::ViseStream, set.clone(), "other");
    let mut copy = CarCopy {
        name: "other".into(),
        shown: "other".into(),
        donor: None,
        source: CopySource::Models,
    };
    assert!(matches!(
        find_donor(&host, &mut game, &c, &mut copy),
        Err(Error::NoDonor)
    ));
    // a format that names its donor otherwise: left as it is
    let c = Component::new(Format::Vicerpf, set, "other");
    find_donor(&host, &mut game, &c, &mut copy).unwrap();
    assert_eq!(copy.donor, None);
}

/// Lowercase hex of `b`, as `liste.txt` has its SHA-256 sums.
fn hex(b: &[u8]) -> String {
    use std::fmt::Write as _;
    b.iter().fold(String::new(), |mut s, x| {
        write!(s, "{x:02x}").unwrap();
        s
    })
}

/// An installer diff record that copies `n` bytes of the source at `at`.
fn copied(at: i32, n: usize) -> Vec<u8> {
    let n = i32::try_from(n).unwrap();
    [at.to_le_bytes(), n.to_le_bytes()].concat()
}

/// `mod_files` of an installer whose `modifs.zip` holds `liste.txt` (`liste`, when given) and
/// `entries`, over `car copy` of the test game's car to `mine`.
fn installed(
    host: &Memory,
    dir: &Path,
    liste: Option<&str>,
    entries: &[(&[u8], &[u8])],
) -> R<Files> {
    let mut game = Game::fixture(host, dir);
    let mut all: Vec<(&[u8], &[u8])> = entries.to_vec();
    if let Some(l) = liste {
        all.push((b"liste.txt", l.as_bytes()));
    }
    let zip = dir.join("installer").join("modifs.zip");
    host.put(&zip, unpack::tests::zip(&all));
    let c = Component::new(Format::Vicerpf, zip, "mine");
    let copy = CarCopy {
        name: "mine".into(),
        shown: "mine".into(),
        donor: Some(crate::fixture::CAR.into()),
        source: CopySource::Liste,
    };
    mod_files(&mut game, &c, &copy, &mut Vec::new())
}

/// What `car copy` of the test game's car to `mine` makes.
fn copy_of_mine(host: &Memory, dir: &Path) -> Files {
    let mut game = Game::fixture(host, dir);
    let mine = Renaming {
        donor: crate::fixture::CAR,
        name: "mine",
    };
    carcopy::copy(&mut game, mine, Some("mine")).unwrap().files
}

/// An installer's `liste.txt` over `car copy`: a new file from `modifs.zip`, a file of the copy
/// as made, one made from the copy's by a diff, and one from the game's own entry by a diff.
#[test]
fn an_installer_s_list_is_made_over_the_copy() {
    use vicerpf_cars::newcar::HANDLING;
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "copies_liste");
    let made = copy_of_mine(&host, &dir);
    let record = carcopy::record_path(CarFile {
        car: "mine",
        file: "vehicleinfo",
    });
    let patch = bikepack::patch_path();
    let (info, handling) = (&made[&record], &made[&patch]);
    let (stock, _) = Game::fixture(&host, &dir).stock_forms(HANDLING).unwrap();
    let sha = |b: &[u8]| hex(&multivia::sha(b));
    let liste = [
        format!("N|stream/extra.zft|3|{}||extra.bin", sha(b"new")),
        format!("=|{record}|{}|{}||", info.len(), sha(info)),
        format!(
            "C|{patch}|{}|{}|{}|patch.diff",
            handling.len(),
            sha(handling),
            sha(handling)
        ),
        format!(
            "M|{HANDLING}|4|{}|{}|stock.diff",
            sha(&stock[..4]),
            sha(&stock)
        ),
    ]
    .join("\n");
    let files = installed(
        &host,
        &dir,
        Some(&liste),
        &[
            (b"extra.bin", b"new"),
            (b"patch.diff", &copied(0, handling.len())),
            (b"stock.diff", &copied(0, 4)),
        ],
    )
    .unwrap();
    assert_eq!(files.len(), 4, "{:?}", files.keys());
    assert_eq!(files["stream/extra.zft"], b"new");
    assert_eq!(&files[&record], info);
    assert_eq!(&files[&patch], handling);
    assert_eq!(files[HANDLING], stock[..4]);
}

/// An installer's list that does not make what it says is refused: no list, an entry
/// `modifs.zip` lacks, a file `car copy` did not make, a diff of other bytes than the copy's or
/// the game's, and a file of other bytes than listed.
#[test]
fn an_installer_s_list_that_does_not_match_is_refused() {
    use vicerpf_cars::newcar::HANDLING;
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "copies_liste_refused");
    let record = carcopy::record_path(CarFile {
        car: "mine",
        file: "vehicleinfo",
    });
    let some = hex(&multivia::sha(b"other"));
    let new: &[(&[u8], &[u8])] = &[(b"extra.bin", b"new"), (b"x.diff", &[0; 8])];
    let check = |liste: Option<&str>| installed(&host, &dir, liste, new).unwrap_err();
    assert!(matches!(check(None), Error::NoListe));
    let lines = [
        format!("N|stream/x.zft|3|{some}||missing.bin"),
        format!("=|stream/notmade.zft|3|{some}||"),
        format!("C|{record}|3|{some}|{some}|x.diff"),
        format!("M|{HANDLING}|3|{some}|{some}|x.diff"),
        format!("N|stream/x.zft|3|{some}||extra.bin"),
    ];
    let errors: Vec<String> = lines
        .iter()
        .map(|l| check(Some(l.as_str())).to_string())
        .collect();
    assert_eq!(
        errors,
        [
            "stream/x.zft: no missing.bin in modifs.zip".to_owned(),
            "stream/notmade.zft: car copy did not make it".to_owned(),
            format!("{record}: car copy made other bytes"),
            format!("{HANDLING}: not the game's bytes the diff is for"),
            "stream/x.zft: made other bytes than the pack lists".to_owned(),
        ]
    );
}

/// A table vise-vfs merges and serves by its path is not staged whole there too: the game's
/// handling list with the part handed to vise-vfs appended, as vise-vfs merges it, is the whole
/// copy Autoport staged there before.
#[test]
fn a_table_vise_vfs_serves_by_path_is_not_staged_whole() {
    let host = Memory::new();
    let mut game = Game::fixture(&host, &crate::fixture::game(&host, "copies_by_path"));
    let renaming = Renaming {
        donor: crate::fixture::CAR,
        name: "ownrow",
    };
    let rows = s21cars::handling_rows(&mut game, renaming, &[]).unwrap();
    let mut component = Component::new(Format::S21, "p".into(), "P");
    component.adds = vec!["ownrow".into()];
    let mut car = Car::of(&component).remove(0);
    car.shared = vec![rows];
    let cars = [car];
    let mut log = Vec::new();
    let installed =
        carcopy::install_merged(&mut game, &cars, shared::merge(&cars, &mut log)).unwrap();
    let rel = "platform/data/vehiclehandling.zmt";
    let handed = vise::tables(&cars, &mut |_: Located<'_>| Some("zmt".into()));
    assert!(handed.serves(rel), "{:?}", handed.left);
    let manifest = &handed.files[&format!("{}/{}", vise::DIR, vise::MANIFEST)];
    let json: serde_json::Value = serde_json::from_slice(manifest).unwrap();
    assert_eq!(json["parts"][0]["table"], "handling", "{json}");
    let data = json["parts"][0]["data"].as_str().unwrap();
    let part = handed.files[&format!("{}/{data}", vise::DIR)].clone();
    let archives = game.archives_mut();
    let (archive, entry) = archives
        .find("data.rpf", hash::name_hash("data/vehiclehandling"))
        .unwrap();
    let merged = crate::write::s21build::lists::psin_append(
        &archives.read_entry(archive, &entry).unwrap(),
        &[s21::append(&part).unwrap()],
    );
    assert_eq!(merged.unwrap(), installed.overrides[rel]);
    let mut log = Vec::new();
    let staged = by_path(&handed, installed.overrides, &mut log);
    assert!(
        !staged.contains_key(&format!("overrides/{rel}")),
        "{staged:?}"
    );
    assert_eq!(
        log,
        [format!(
            "{rel}: not staged whole by its path; vise-vfs serves its merge there"
        )]
    );
}

/// The language tables stay whole by their path, with one line saying why.
#[test]
fn language_tables_stay_whole_and_logged() {
    let rel = "platform/data/lang/french_final.rpf/global.zmt";
    let mut log = Vec::new();
    let staged = by_path(
        &vise::Tables::default(),
        Files::from([(rel.to_owned(), b"t".to_vec())]),
        &mut log,
    );
    assert_eq!(staged[&format!("overrides/{rel}")], b"t");
    assert_eq!(
        log,
        [
            "text tables of 1 languages: staged whole; VISE merges no text labels, so another package's copy of one replaces these names"
        ]
    );
}

/// The handling table of a pack's staged copy (the V Cars packs'), the game's with rows appended:
/// its rows go in the shared tables, held by a car of no name of the component; a table that is
/// not the game's with rows appended is left out, logged.
#[test]
fn a_staged_copy_s_handling_rows_join_the_shared_tables() {
    use crate::model::StagedCopy;
    use crate::write::s21build::lists::psin_append;
    let host = Memory::new();
    let dir = crate::fixture::game(&host, "copies_staged_handling");
    let mut game = Game::fixture(&host, &dir);
    let own = s21cars::handling_rows(
        &mut game,
        Renaming {
            donor: crate::fixture::CAR,
            name: "staged",
        },
        &[],
    )
    .unwrap();
    let RowSet::PsinAppend(fragment) = own.rows else {
        panic!("not a PsinAppend: {:?}", own.rows);
    };
    let (_, stock) = game.stock_forms(newcar::HANDLING).unwrap();
    let pack = psin_append(&stock, &[fragment]).unwrap();
    let mut c = Component::new(Format::ViseStream, dir.join("mods").join("stream"), "v");
    c.staged = Some(StagedCopy {
        order: 10,
        files: dir.join("copy"),
        at: Path::new("mods").join("stream"),
    });
    let table = scan::staged::handling(c.staged.as_ref().unwrap());
    let mut log = Vec::new();
    assert!(staged_handling(&mut game, &c, &mut log).is_none());
    host.put(&table, pack);
    let car = staged_handling(&mut game, &c, &mut log).unwrap();
    assert_eq!(car.kind, Kind::Unnamed);
    assert!(matches!(
        car.shared.as_slice(),
        [TableRows {
            rows: RowSet::PsinAppend(_),
            ..
        }]
    ));
    host.put(&table, b"not a table".as_slice());
    assert!(staged_handling(&mut game, &c, &mut log).is_none());
    assert!(log.last().unwrap().contains("left out"), "{log:?}");
}
