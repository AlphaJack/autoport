//! Packs read, planned and staged: the cases of `read/scan/tests.rs` that need the load plan or the report, which
//! are the core's.

use std::path::Path;

use autoport_ir::files::Memory;
use autoport_ir::ir::Format;
use autoport_ir::vise;
use autoport_read::model::{LooseFile, Pack, Refusal, Skipped, Support};
use autoport_read::read::scan::scan;
use autoport_write::write;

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
    let staged = write::package::stage(&crate::plan::assets::cars(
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
        write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan)),
        Vec::new()
    );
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
    let staged = write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan));
    assert_eq!(staged.len(), 1);
    assert!(staged[0].src.starts_with(dir.join("A")));
}

/// ViceHook's loose files at game paths (`data/<mount>/<path>`): one component of whole game files
/// by their path in the mount; those vise-vfs takes as no mount's set aside, named in the report.
#[test]
fn vicehook_loose_files_are_whole_game_files() {
    let host = Memory::new();
    let dir = Path::new("vh");
    host.put(
        &dir.join("vicemod.json"),
        r#"{"id":"m4","name":"BMW M4","version":"1.0.0"}"#,
    );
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
    let staged = write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan));
    let of = |end: &str| -> Vec<&vise::Staged> {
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
    let bin = |s: &&vise::Staged| {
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
    let staged = write::package::stage(&crate::plan::assets::cars(&host, &packs, &plan));
    let catalogues: Vec<_> = (staged.iter())
        .filter(|s| s.rel.ends_with("/pack1/lights_and_vehicleinfo.zmt"))
        .collect();
    assert_eq!(catalogues.len(), 3, "{staged:?}");
    assert!(catalogues.iter().all(|s| s.src.starts_with("b")));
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
    let staged = write::package::stage(&crate::plan::assets::cars(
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
            .find(|s| s.path.file_name().is_some_and(|n| n == name))
            .map(|s| s.why.clone())
    };
    assert_eq!(why("cars.luau.bin"), Some(Skipped::Luau));
    assert_eq!(why("car_traffic.asi.bin"), Some(Skipped::WindowsPlugin));
    assert_eq!(why("pack.asi"), Some(Skipped::WindowsPlugin));
}
