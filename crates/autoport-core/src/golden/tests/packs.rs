//! Packs of files the loader takes as they are, and new cars built on the test game's `fast`.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use autoport_testkit::catalogue::synthetic;
use autoport_testkit::forge_update::sample;
use autoport_testkit::lncar::block;
use autoport_testkit::unpack::zip;
use vicerpf_cars::newcar::Package;
use vicerpf_cars::newcar::tests::{MASS, class_sheet, handled};

use super::cars;
use autoport_ir::files::Memory;
use autoport_ir::hash;
use autoport_ir::ir::Renaming;
use autoport_ir::text;
use autoport_read::read;
use autoport_testkit::fixture::{self, TestGame as _};
use autoport_write::write;
use autoport_write::write::carcopy;

/// A stock model of the real game, which packs replace by name.
const STOCK: &str = "akane";

/// Virtual and physical block bytes of [`resource`], their version nibbles in the low bits.
const SYS: u32 = 0x16;
const GFX: u32 = 0x12;
/// The decoded bytes of [`resource`]: both blocks.
const BLOCKS: usize = 32;

/// A loose resource of `body` (zero-filled to its two blocks), as vise-vfs takes it.
pub(super) fn resource(body: &[u8]) -> Vec<u8> {
    assert!(body.len() <= BLOCKS);
    let mut b = b"RSC8\x62\x1f\x00\x00".to_vec();
    b.extend(SYS.to_le_bytes());
    b.extend(GFX.to_le_bytes());
    b.extend(body);
    b.resize(b.len() + BLOCKS - body.len(), 0);
    b
}

/// A loose model whose shader names a texture of its own (`hi`, by name) and one of the game's
/// (`vehshare_badge`): its virtual block as `LNbuild` walks it.
fn textured(own: &[u8]) -> Vec<u8> {
    let block = block(
        hash::name_hash(&String::from_utf8_lossy(own)),
        hash::name_hash("vehshare_badge"),
    );
    let virt = u32::try_from(block.len()).unwrap() | (SYS & 0xF);
    let mut b = b"RSC8\x62\x1f\x00\x00".to_vec();
    b.extend(virt.to_le_bytes());
    b.extend(GFX.to_le_bytes());
    b.extend(block);
    b.resize(b.len() + BLOCKS / 2, 0);
    b
}

/// `files` (path in the folder, bytes) in `dir`.
pub(super) fn put_all(host: &Memory, dir: &Path, files: &[(&str, Vec<u8>)]) {
    for (rel, bytes) in files {
        host.put(&dir.join(rel), bytes.clone());
    }
}

/// A car's three models, `<car>.zft`, `_mid` and `_hi`, each its own bytes.
fn models(car: &str) -> Vec<(String, Vec<u8>)> {
    ["", "_mid", "_hi"]
        .iter()
        .map(|t| {
            (
                format!("{car}{t}.zft"),
                resource(format!("{car}{t}").as_bytes()),
            )
        })
        .collect()
}

fn put_models(host: &Memory, dir: &Path, car: &str) {
    for (name, bytes) in models(car) {
        host.put(&dir.join(name), bytes);
    }
}

/// A VISE package (`stream/`) by stock name, and loose models and a `.dgtex` outside any layout.
pub(super) fn stream(host: &Memory, _game: &Path) {
    let stream = cars().join("celta").join("mods").join("stream");
    put_models(host, &stream, STOCK);
    let loose = cars().join("laferrari");
    host.put(
        &loose.join("modelos").join(format!("{STOCK}_wing_hi.zft")),
        resource(b"wing"),
    );
    host.put(&loose.join("textures").join("laferrari.dgtex"), [9u8; 64]);
}

/// New cars beside a whole vehicle catalogue the pack ships.
pub(super) fn stream_catalogue(host: &Memory, _game: &Path) {
    let stream = cars().join("vcars").join("mods").join("stream");
    put_models(host, &stream.join("addon"), "vnew");
    host.put(
        &stream.join("lights_and_vehicleinfo.zmt"),
        synthetic(fixture::CATALOGUE_ROOM),
    );
}

/// A V Cars 1.3 pack: its cars in `mods/stream/gta5-pack1/`, the files the packs share staged as
/// `mods/gta5cars/<NNNN-pack>/files/<path>.bin` (the catalogue, the handling table with its row).
pub(super) fn v_cars_staged(host: &Memory, _game: &Path) {
    let mods = cars().join("vcars-pack1").join("mods");
    put_models(host, &mods.join("stream").join("gta5-pack1"), "vnew");
    let files = mods.join("gta5cars").join("0010-pack1").join("files");
    host.put(
        &files
            .join("mods")
            .join("stream")
            .join("gta5-pack1")
            .join("lights_and_vehicleinfo.zmt.bin"),
        synthetic(fixture::CATALOGUE_ROOM),
    );
    let own: &[_] = &[(MASS, 1000.0)];
    let table = handled(&[("fast", 11, "", own), ("vnew", 15, "", own)]);
    host.put(
        &files
            .join("platform")
            .join("data")
            .join("vehiclehandling.zmt.bin"),
        table,
    );
}

/// A loose add-on set: models and the car's own `vehicleinfostr`, nothing declared.
pub(super) fn addon_set(host: &Memory, _game: &Path) {
    let addon = cars().join("a45").join("mods").join("stream").join("addon");
    put_models(host, &addon, "kcar");
    host.put(
        &addon.join("kcar_vehicleinfostr.zmt"),
        resource(b"own sheet"),
    );
    host.put(&cars().join("a45").join("kiki_a45.luau"), "-- dashboard\n");
}

/// A VISE package (`stream/`) by stock name, with the pack's own VISE script in VISE's flat layout
/// (`scripts/dash.luau`), a sound below its folder that it plays, a prop it places (a `.ztyp`
/// and its `.zdr` in `addon/`) and the plugin it came with, which is not carried.
pub(super) fn pack_script(host: &Memory, _game: &Path) {
    let dir = cars().join("dash");
    let stream = dir.join("mods").join("stream");
    put_models(host, &stream, STOCK);
    host.put(&stream.join("addon").join("dash.ztyp"), resource(b"types"));
    host.put(
        &stream.join("addon").join("dash_needle.zdr"),
        resource(b"needle"),
    );
    let scripts = dir.join("scripts");
    host.put(
        &scripts.join("dash.luau"),
        "--!nocheck\nvise.audio.play(\"sounds/dash/idle.wav\")\n",
    );
    host.put(
        &scripts.join("sounds").join("dash").join("idle.wav"),
        b"RIFF\x04\x00\x00\x00WAVE".as_slice(),
    );
    host.put(&dir.join("plugins").join("dash.asi"), b"MZ".as_slice());
}

/// An `AmericasM` resource of `car`'s models.
fn americasm_pack(host: &Memory, pack: &str, car: &str) {
    let dir = cars().join(pack);
    host.put(&dir.join("resource.toml"), "[resource]\napi_version = 2\n");
    put_models(host, &dir.join("stream"), car);
    host.put(&dir.join("data").join("driving.meta"), "<x/>\n");
}

pub(super) fn americasm(host: &Memory, _game: &Path) {
    americasm_pack(host, "americasm", STOCK);
}

/// New cars with no stock car to build on: recognised, not loaded.
pub(super) fn americasm_new_car(host: &Memory, _game: &Path) {
    americasm_pack(host, "americasm-new", "brandnew");
}

/// Czft's replacement models, and a class sheet its loader serves by name beside them.
pub(super) fn czft(host: &Memory, _game: &Path) {
    let dir = cars().join("charger").join("mods").join("carloader");
    put_models(host, &dir, STOCK);
    host.put(&dir.join("vehicles_cars_muscle.zmt"), resource(b"sheet"));
}

/// A Czft add-on: `car.txt`, its models, the installer's handling table with its row and a class
/// sheet with the car's items but not its donor's, whose every field is taken.
pub(super) fn czft_addon(host: &Memory, _game: &Path) {
    let tables = cars().join("fusion").join("car");
    let car = tables.join("czcar");
    host.put(
        &car.join("car.txt"),
        format!(
            "group=vehicles_cars_sedan\ndonor={}\ntitle=CZ Car\n",
            fixture::CAR
        ),
    );
    put_models(host, &car, "czcar");
    let own: &[_] = &[(MASS, 1000.0)];
    let mine: &[_] = &[(MASS, 1234.5)];
    let table = handled(&[
        ("fast", 11, "", own),
        ("other", 12, "", own),
        ("czcar", 14, "", mine),
    ]);
    host.put(&tables.join("vehiclehandling.zmt"), table);
    host.put(
        &tables.join("vehicles_cars_sedan.zmt"),
        class_sheet(&["other", "czcar"]),
    );
}

/// A `.bikepack` of `fast`, with its own models, records and handling value.
pub(super) fn bikepack(host: &Memory, _game: &Path) {
    let pack = format!(
        r#"{{"name": "MyBike", "title": "My Bike", "base": "{}",
            "handling": {{"{}/{}": [1234.5]}}}}"#,
        fixture::CAR,
        &MASS[0][3..],
        &MASS[1][3..]
    );
    host.put(
        &cars().join("nr750").join("bike.bikepack"),
        zip(&[
            (b"pack.json", pack.as_bytes()),
            (b"bike/mybike.zft", b"own model"),
            (b"bike/MyBike_hi.zft", b"own hi model"),
            (b"bike/other.zft", b"not this car's"),
            (b"bike/vehicleinfo.zmt", b"own record"),
        ])
        .unwrap(),
    );
}

/// An `LNcarLoader` add-on of `fast` with its three models, one headed and two by `virt`.
pub(super) fn lncar(host: &Memory, game: &Path) {
    let dir = cars().join("lncar").join("mods").join("mycar");
    host.put(
        &dir.join("lncar.json"),
        r#"{"name": "mycar", "displayName": "My Car", "baseCar": "fast", "audio": "",
            "rtMode": "full", "patches": ["livery.s21patch"], "models": {"hi": "mycar_hi.zft",
            "mid": {"path": "m/mid.zft", "virt": 16}, "low": {"path": "mycar.zft", "virt": 16}}}"#,
    );
    host.put(&dir.join("mycar_hi.zft"), textured(b"hi"));
    host.put(&dir.join("m").join("mid.zft"), [2u8; 48]);
    host.put(&dir.join("mycar.zft"), [3u8; 32]);
    let stock = [5u8; 64];
    host.put(&game.join(PATCHED).join("livery.bin"), stock);
    host.put(
        &dir.join("livery.s21patch"),
        s21_patch(&format!("{PATCHED}/livery.bin"), &stock, 16, b"new"),
    );
}

/// The game folder of the file [`lncar`]'s texture patch changes.
const PATCHED: &str = "data";

/// An `S21PTCH1` texture patch (`FORMATS.md`, "s21 shared lists") of the game's file `file`,
/// `stock`, writing `new` at `at`: one part, no starts.
fn s21_patch(file: &str, stock: &[u8], at: usize, new: &[u8]) -> Vec<u8> {
    let old = &stock[at..at + new.len()];
    let mut b = read::formats::s21::PATCH_MAGIC.to_vec();
    b.extend(0u32.to_le_bytes());
    b.extend(1u32.to_le_bytes());
    b.extend(u64::try_from(stock.len()).unwrap().to_le_bytes());
    b.extend(u32::try_from(file.len()).unwrap().to_le_bytes());
    b.extend(file.as_bytes());
    for v in [at, new.len(), new.len()] {
        b.extend(u64::try_from(v).unwrap().to_le_bytes());
    }
    b.extend(0u32.to_le_bytes());
    b.extend(0u32.to_le_bytes());
    b.extend(hash::fnv(old).to_le_bytes());
    b.extend(new);
    b
}

/// An `OpenSix` package holding a vehicle pack of `fast`, with lamp moves and wheel sizes for its
/// class file (the test donor's has no lamp groups or wheel rows, so the log says none matched).
pub(super) fn opensix_package(host: &Memory, _game: &Path) {
    let body: Vec<u8> = (0..32).collect();
    let manifest = format!(
        r#"{{"version": 1, "name": "mine", "donor": "{car}", "displayName": "Mine",
            "makeName": "Make", "paints": {{"1": 2}}, "ownWheels": true, "size": 1.5,
            "shift": [0, 0.5, 0], "lampMoves": {{"headlight_l": [0, 0.1, 0]}},
            "wheelSizes": {{"wheel_lf": [0.29, 0.1]}}, "entries": [
            {{"entry": "{car}", "file": "a.bin", "flags": 77309411350, "kind": 3}},
            {{"entry": "{car}_hi", "file": "b.bin", "flags": 77309411350, "kind": 3}}]}}"#,
        car = fixture::CAR
    );
    let veh = zip(&[
        (b"manifest.json", manifest.as_bytes()),
        (b"a.bin", body.as_slice()),
        (b"b.bin", body.as_slice()),
    ])
    .unwrap();
    host.put(
        &cars().join("ninja").join("mine.o6mod"),
        zip(&[
            (
                b"package.json",
                br#"{"format": 1, "items": [{"type": "vehicle", "file": "content/mine.o6veh"},
                    {"type": "asi", "file": "content/x.asi"}]}"#,
            ),
            (b"content/mine.o6veh", veh.as_slice()),
        ])
        .unwrap(),
    );
}

/// What vicerpf's `car copy` makes of `fast` as `name`, from the test game.
fn car_copy(host: &Memory, game: &Path, (name, shown): (&str, Option<&str>)) -> Package {
    let mut g = carcopy::Game::fixture(host, game);
    carcopy::copy(
        &mut g,
        Renaming {
            donor: fixture::CAR,
            name,
        },
        shown,
    )
    .unwrap()
}

/// A vicerpf mod adding a car (`car copy` output).
pub(super) fn vicerpf_addon(host: &Memory, game: &Path) {
    let made = car_copy(host, game, ("vcar", None));
    let dir = cars().join("leon");
    for (rel, bytes) in &made.files {
        host.put(&dir.join(rel), bytes.clone());
    }
    host.put(
        &dir.join("vicerpf-mod.json"),
        r#"{"name": "vcar", "cars": [{"name": "vcar", "shown": "V Car"}]}"#,
    );
}

/// A vicerpf mod with no new car: a table patch, an entry the game lacks, stream files.
pub(super) fn vicerpf_replace(host: &Memory, game: &Path) {
    let made = car_copy(host, game, ("nocarx", None));
    let patch = write::bikepack::patch_path();
    let dir = cars().join("e46");
    put_all(
        host,
        &dir,
        &[
            ("vicerpf-mod.json", br#"{"name": "nocar"}"#.to_vec()),
            (patch.as_str(), made.files[&patch].clone()),
            ("data.rpf/data/nothing.zmt", b"no such entry".to_vec()),
            ("stream/akane_hi.zft", resource(b"e46 hi")),
        ],
    );
}

/// A Vehicle Forge add-on declared by `rvr-package.ini`, its template `fast`.
pub(super) fn forge(host: &Memory, _game: &Path) {
    let dir = cars()
        .join("forge")
        .join("mods")
        .join("stream")
        .join("fcar");
    host.put(
        &dir.join("rvr-package.ini"),
        "[package]\nname = fcar\ntemplate = fast\n[files]\ntemplate = no\n",
    );
    put_models(host, &dir.join("addon"), "fcar");
}

/// Real Car Logos as its zip unpacks (`Vrais-Logos-Voitures-2.4/`): `logos.pak` of the test game's
/// entries and pictures (`autoport_testkit::logos`), beside its installer and loader, which are
/// set aside; the texture pool its pictures are in, in the game.
pub(super) fn logos(host: &Memory, game: &Path) {
    let dir = cars().join("logos").join("Vrais-Logos-Voitures-2.4");
    host.put(
        &dir.join("logos.pak"),
        autoport_testkit::logos::pak().unwrap(),
    );
    host.put(&dir.join("logos-installer.exe"), b"MZ installer".as_slice());
    host.put(&dir.join("carswap.dll"), b"MZ loader".as_slice());
    host.put(
        &dir.join("Install.bat"),
        b"\"%~dp0logos-installer.exe\"".as_slice(),
    );
    host.put(
        &game.join(autoport_testkit::logos::POOL),
        autoport_testkit::logos::pool(),
    );
}

/// An add-on as Vehicle Forge installs it (`package.json`) on its own body: attachments and the
/// Phoenix's blowers taken off, its own rims and tyres, no donor wheel header. The test game has
/// no Phoenix to copy.
pub(super) fn forge_installed(host: &Memory, _game: &Path) {
    use sha2::Digest as _;
    let dir = cars().join("vfinst").join("vfcar");
    let mut files = serde_json::Map::new();
    let mut set = models("vfcar");
    set.push(("vfcar_vehicleinfostr.zmt".into(), resource(b"info")));
    for (name, bytes) in &set {
        host.put(&dir.join(name), bytes.clone());
        let sum = text::hex_text(&sha2::Sha256::digest(bytes));
        files.insert(name.clone(), sum.into());
    }
    let doc = serde_json::json!({"version": 1, "build": "1.0.2.1", "modelId": "vfcar",
        "modelHash": format!("{:016x}", hash::name_hash("vfcar")),
        "infoKey": format!("{:08x}", vicerpf_core::hash::joaat("vfcar_vehicleinfostr")),
        "donor": "phoenix",
        "componentCatalog": {"binding": "startup", "profile": "phoenix", "variants": 1},
        "files": files, "startupBody": "00",
        "omitVisuals": ["aerial_lr_mnt_02", "induction_hrmu_base_a"],
        "importedWheelAssembly": ["rims", "tyres"]});
    host.put(&dir.join("package.json"), doc.to_string());
}

/// A Vehicle Forge package update (the Revuelto's C69), in `cars/c69`, and the package it
/// updates (C41, with its prepared install) in `cars/c41` when `with_base`.
fn forge_update_packs(host: &Memory, with_base: Base) {
    let s = sample("ucar", |name| resource(name.as_bytes())).unwrap();
    if with_base == Base::Given {
        for (at, b) in &s.base {
            host.put(&cars().join("c41").join(at), b.clone());
        }
    }
    for (at, b) in &s.update {
        host.put(&cars().join("c69").join(at), b.clone());
    }
}

/// Whether a scenario has the package an update is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Base {
    Given,
    Missing,
}

/// An update and its package: the update's models over the package's car.
pub(super) fn forge_update(host: &Memory, _game: &Path) {
    forge_update_packs(host, Base::Given);
}

/// An update alone: refused, as it needs its package.
pub(super) fn forge_update_alone(host: &Memory, _game: &Path) {
    forge_update_packs(host, Base::Missing);
}

/// The `.viCAR` folder `id` of route `route` with `files`.
fn oasis(host: &Memory, (id, route): (&str, &str), files: &[(String, Vec<u8>)]) {
    let dir: PathBuf = cars().join(format!("{id}.viCAR"));
    let doc = serde_json::json!({"version": 1, "id": id, "route": route,
        "displayName": "OASIS car", "author": "test", "engineSound": "fast"});
    host.put(&dir.join("workshop.json"), doc.to_string());
    for (rel, bytes) in files {
        host.put(&dir.join(rel), bytes.clone());
    }
}

pub(super) fn oasis_replace(host: &Memory, _game: &Path) {
    let files: Vec<(String, Vec<u8>)> = models(STOCK)
        .into_iter()
        .map(|(n, b)| (format!("mods/stream/{STOCK}/{n}"), b))
        .collect();
    oasis(host, (STOCK, "replace"), &files);
}

pub(super) fn oasis_addon(host: &Memory, _game: &Path) {
    let mut files: Vec<(String, Vec<u8>)> = models("ocar")
        .into_iter()
        .map(|(n, b)| (format!("resources/{n}"), b))
        .collect();
    files.push((
        "resources/ocar_vehicleinfostr.zmt".into(),
        resource(b"sheet"),
    ));
    files.push(("index/addons.tsv".into(), b"ocar\n".to_vec()));
    files.push(("bindings/lamps.zmt".into(), b"lamps".to_vec()));
    oasis(host, ("ocar", "addon"), &files);
}

/// A ViceHook package: stream files, loose game files in two mounts (served from `overrides/`) and
/// one at the top of `data/` (left out), a plugin and a Lua mod.
pub(super) fn vicehook(host: &Memory, _game: &Path) {
    let dir = cars().join("vicehook-car");
    put_all(
        host,
        &dir,
        &[
            (
                "vicemod.json",
                br#"{"id": "vh-car", "name": "VH Car", "version": "1.0"}"#.to_vec(),
            ),
            ("data/stream/akane_hi.zft", resource(b"vh hi")),
            ("data/g/common/loose.txt", b"a loose game file".to_vec()),
            ("data/common/data/version.txt", b"1".to_vec()),
            ("data/readme.txt", b"no mount".to_vec()),
            ("asi/plugin.asi", b"MZ".to_vec()),
            ("scripts/vh-car/main.lua", b"-- mod\n".to_vec()),
        ],
    );
}

/// The shown name the Multivia's installer gives its copies.
const SHOWN: &str = "Principe Multivia 1200";

/// A Multivia `MVP1` recipe over `car copy` of `fast`: one new stream model from new bytes.
pub(super) fn multivia(host: &Memory, game: &Path) {
    let int = |out: &mut Vec<u8>, n: usize| out.extend(i32::try_from(n).unwrap().to_le_bytes());
    let text = |out: &mut Vec<u8>, s: &str| {
        out.extend(i32::try_from(s.len()).unwrap().to_le_bytes());
        out.extend(s.as_bytes());
    };
    let data = resource(b"multivia model");
    let mut body = Vec::new();
    int(&mut body, 1);
    body.push(0);
    text(&mut body, "stream/multivia.zft");
    body.extend(write::multivia::sha(&data));
    int(&mut body, data.len());
    int(&mut body, 1);
    let made = car_copy(host, game, ("multivia", Some(SHOWN)));
    let source = &made.files["stream/multivia.zft"];
    text(&mut body, "fast/stream/multivia.zft");
    body.extend(write::multivia::sha(source));
    int(&mut body, 1);
    body.push(0xFF);
    int(&mut body, 0);
    int(&mut body, data.len());
    int(&mut body, data.len());
    body.extend(&data);
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&body).unwrap();
    let mut dat = b"MVP1".to_vec();
    int(&mut dat, body.len());
    dat.extend(z.finish().unwrap());
    let dir = cars().join("multivia").join("files");
    host.put(&dir.join("multivia.dat"), dat);
    host.put(
        &dir.join("install.ps1"),
        format!("& vicerpf car copy esskey multivia '--shown', '{SHOWN}'\n"),
    );
}

/// Formats recognised and not loaded: projects, V resources, a PS5 car patch.
pub(super) fn recognised(host: &Memory, _game: &Path) {
    let project =
        br#"{"version": 1, "module": "vehicles", "settings": {"values": {"id": "ocar"}}}"#;
    host.put(
        &cars().join("oasis-project").join("car.oasis"),
        zip(&[
            (b"project.json", project.as_slice()),
            (b"source.glb", b"glTF"),
        ])
        .unwrap(),
    );
    let stream = cars().join("v-car").join("stream");
    host.put(&stream.join("rs6.yft"), b"RSC7\x00\x00\x00\x00");
    host.put(&stream.join("rs6.ytd"), b"RSC7\x00\x00\x00\x00");
    host.put(&cars().join("forge-project").join("car.vehicle"), b"{}");
    let share = br#"{"schema": 1, "model": "vcar"}"#;
    host.put(
        &cars().join("forge-share").join("car.vadd"),
        zip(&[
            (b"vehicle.json", share.as_slice()),
            (b"assets/car.glb", b"glTF"),
        ])
        .unwrap(),
    );
    let mut head = vec![0u8; 120];
    head[..8].copy_from_slice(b"VIMODPT1");
    let strings = ["app", "levels_concat.rpf", "ps5car", "akane", "ppsa", "1.0"];
    for (i, s) in strings.iter().enumerate() {
        let at = 108 + 2 * i;
        head[at..at + 2].copy_from_slice(&u16::try_from(s.len()).unwrap().to_le_bytes());
    }
    for s in strings {
        head.extend(s.as_bytes());
    }
    host.put(&cars().join("ps5").join("car.vmpatch"), head);
}

/// The car and donor of [`convert_addon`].
const CONVERTED: (&str, &str) = ("myfa", fixture::CAR);

/// [`convert_addon`]'s `tables/` files: the car's name and its clones of the donor's register
/// and handling rows.
fn convert_tables() -> std::collections::BTreeMap<String, Vec<u8>> {
    use autoport_ir::ir::vise::{self, CloneRow, CloneValue, PackageClone};
    use autoport_ir::ir::{Car, Kind, Origin, RowSet, TableId, TableRows};
    let (car, donor) = CONVERTED;
    let mut named = Car::new(
        car,
        Kind::Unnamed,
        Origin {
            format: None,
            path: PathBuf::new(),
            label: car.to_owned(),
            pack: String::new(),
        },
    );
    named.shared.push(TableRows {
        table: TableId::Content,
        rows: RowSet::Names(vec![car.to_owned()]),
    });
    let mut t = vise::tables(&[named], &mut |_| None);
    t.hand_register(None);
    let register = CloneRow {
        from: donor.to_owned(),
        to: car.to_owned(),
        set: vec![(
            "vehicleClass".to_owned(),
            CloneValue::Name("VC_SPORT".to_owned()),
        )],
        sheets: vec!["vehicleinfostr", "handlinginfo"],
    };
    let handling = PackageClone::Handling {
        from: donor.to_owned(),
        to: car.to_owned(),
        set: vec![(
            "0xb4e0f8b0/0x23762435".to_owned(),
            serde_json::Number::from_f64(1450.0).unwrap(),
        )],
    };
    t.carry_clones(vec![
        (car.to_owned(), PackageClone::Register(register)),
        (car.to_owned(), handling),
    ]);
    t.files
}

/// [`convert_addon`]'s `entries/` files: the donor's sheets under the car's names with a diff,
/// and its ray-tracing tree under the car's key.
fn convert_entries() -> std::collections::BTreeMap<String, Vec<u8>> {
    use autoport_ir::hash::name_hash;
    use autoport_ir::ir::s21::{Change, Diff};
    use autoport_ir::ir::vise_package::{StockEntry, entries_files};
    let (car, donor) = CONVERTED;
    let sheets = 0x323d_f7ea_46ec_4c21;
    // a diff naming the car over 8 stock bytes: the format, not the game's bytes
    let renamed = Diff {
        size: 8,
        fnv: 0,
        reserved: 0,
        changes: vec![Change {
            at: 0,
            bytes: name_hash(car).to_le_bytes().to_vec(),
        }],
    };
    let sheet = |k: &str| StockEntry {
        key: name_hash(&format!("{car}_{k}")),
        name: Some(format!("{car}_{k}")),
        ext: "zmt".to_owned(),
        from: name_hash(&format!("{donor}/{k}")),
        file: "packs.rpf".to_owned(),
        archive: sheets,
        diff: Some(renamed.clone()),
    };
    let tree = StockEntry {
        key: name_hash(&format!("{car}_hi")),
        name: None,
        ext: "zbft".to_owned(),
        from: name_hash(&format!("{donor}_hi")),
        file: fixture::TREES.to_owned(),
        archive: name_hash("levels/vehicles/fast_bvh"),
        diff: None,
    };
    entries_files(
        &[sheet("vehicleinfostr"), sheet("handlinginfo"), tree],
        "autoport convert: a new car over a stock donor",
    )
}

/// What `autoport convert --type addon` writes (the converter's `s21/package.rs`), dropped
/// in `cars/` as it is: a VISE package of a new car `myfa` over `fast`, its models with `.like`
/// sidecars, its name and its rows cloned from `fast`'s by `tables/tables.json`, its own sheets
/// served by name with diffs and its ray-tracing tree by key by `entries/entries.json`, all
/// written by the IR's writers the converter uses.
pub(super) fn convert_addon(host: &Memory, _game: &Path) {
    let (car, donor) = CONVERTED;
    let mut files: Vec<(String, Vec<u8>)> = vec![(
        "vise.mod.json".to_owned(),
        br#"{"schema": "vise.mod.v1", "id": "myfast", "name": "myfa (new car over fast)", "version": "1.0.0"}"#.to_vec(),
    )];
    files.extend(convert_tables());
    files.extend(convert_entries());
    for s in ["", "_mid", "_hi"] {
        files.push((format!("stream/{car}{s}.zft"), resource(car.as_bytes())));
        files.push((
            format!("stream/{car}{s}.zft.like"),
            format!("{donor}{s}\n").into_bytes(),
        ));
    }
    let files: Vec<(&str, Vec<u8>)> = files.iter().map(|(p, b)| (p.as_str(), b.clone())).collect();
    put_all(host, &cars().join("myfast"), &files);
}
