//! s21carloader's packs and what goes with them, over the s21 test game.

use std::path::{Path, PathBuf};

use autoport_testkit::catalogue::synthetic;
use autoport_testkit::register::fragment;
use autoport_testkit::s21build::diff;
use autoport_testkit::shared::one_more_bytes;

use super::cars;
use crate::load::s21cars::tests::write_car;
use autoport_ir::files::{Files as _, Memory};
use autoport_ir::game;
use autoport_ir::hash::name_hash;
use autoport_read::read;
use autoport_testkit::fixture;

/// The car `bcps` of `write_car` in `dir`, without its texture patch (which needs the game's
/// texture pools).
fn write_bcps(host: &Memory, dir: &Path) {
    write_car(host, dir, b"AB");
    let json = dir.join("s21car.json");
    let mut car: serde_json::Value = serde_json::from_slice(&host.get(&json).unwrap()).unwrap();
    car.as_object_mut().unwrap().remove("patches");
    host.put(&json, car.to_string());
}

/// The car `bcps` of `write_car`, in the pack `pack`.
fn bcps(host: &Memory, pack: &str) -> PathBuf {
    let dir = cars().join(pack).join("mods").join("bcps");
    write_bcps(host, &dir);
    dir
}

/// An s21 car in its folder.
pub(super) fn car(host: &Memory, _game: &Path) {
    bcps(host, "s21");
}

/// The s21carloader Linux port's pack (the F1 pack's layout, 1.3.0 for PengVIn).
///
/// The car in `s21carloader/cars/<car>/` beside the port's loader and builder, with the port's part
/// kinds (`furia_models` and `screens`, `S21PSIN1` each) and a whole lights sheet (`lights.bin`, no
/// `.s21diff`); a sound plugin of native code, a texture and a script of VISE's flat layout.
pub(super) fn linux_port(host: &Memory, game: &Path) {
    fixture::add_port_lists(host, game).unwrap();
    let top = cars().join("f1").join("F1-cars-PengVIn");
    let files = top.join("files");
    let loader = files.join("s21carloader");
    port_car(host, &loader.join("cars").join("bcps"));
    let elf = b"\x7fELF".as_slice();
    host.put(&loader.join("libs21carloader.so"), elf);
    host.put(&loader.join("s21build"), elf);
    host.put(
        &loader.join("mod.toml"),
        "name = \"s21 CarLoader (Linux port)\"\nlibrary = \"libs21carloader.so\"\n",
    );
    let sound = files.join("f1-sound");
    host.put(&sound.join("libf1_sound.so"), elf);
    host.put(
        &sound.join("mod.toml"),
        "name = \"F1 Sound\"\nlibrary = \"libf1_sound.so\"\n",
    );
    host.put(
        &files.join("textures").join("ffffdb3db88137b9.dgtex"),
        [7u8; 64].as_slice(),
    );
    host.put(
        &files.join("scripts").join("car_names.luau"),
        "--!nocheck\nvise.on_tick(function(dt: number) end)\n",
    );
    host.put(&top.join("install.sh"), "#!/bin/bash\n");
}

/// The Linux port's car `bcps` in `dir`.
///
/// A model like `fast_hi`, its vehicleinfo changed from `fast`'s, a whole lights sheet, a register
/// fragment and the port's two parts. It ships no dials table: its row of the live displays is its
/// `screens` part.
fn port_car(host: &Memory, dir: &Path) {
    let key = |n: &str| format!("{:016x}", name_hash(n));
    let sheets = key("packs/base/data/vehicles/vehicle_metadata");
    let json = serde_json::json!({
        "name": "bcps",
        "grafts": [
            { "file": "levels.rpf", "archive": key("levels/vehicles/fast"),
              "name": key("bcps_hi"), "ty": fixture::MODEL, "like": key("fast_hi"),
              "virt": 0, "path": "bcps_hi.zft" },
            { "file": "packs.rpf", "archive": sheets, "name": key("bcps/vehicleinfo"),
              "ty": fixture::TABLE, "like": key("fast/vehicleinfo"), "path": "vehicleinfo.s21diff" },
            { "file": "packs.rpf", "archive": sheets, "name": key("bcps/lights"),
              "ty": fixture::TABLE, "like": key("fast/vehicleinfo"), "virt": 16, "path": "lights.bin" }
        ],
        "register": "bcps.s21reg",
        "parts": [
            { "kind": "furia_models", "path": "bcps.s21models" },
            { "kind": "screens", "path": "bcps.s21screens" }
        ]
    });
    host.put(&dir.join("s21car.json"), json.to_string());
    host.put(&dir.join("bcps_hi.zft"), [7u8; 32]);
    host.put(
        &dir.join("vehicleinfo.s21diff"),
        diff(fixture::S21_INFO, 0, b"bcps"),
    );
    host.put(&dir.join("lights.bin"), [7u8; 16]);
    host.put(&dir.join("bcps.s21reg"), fragment(0x55).encode());
    host.put(&dir.join("bcps.s21models"), one_more_bytes());
    host.put(&dir.join("bcps.s21screens"), one_more_bytes());
}

/// Image base, section place and size of [`dll_bytes`].
const BASE: u64 = 0x1_8000_0000;
const RVA: u32 = 0x1000;
const RAW: usize = 0x400;
const PE: usize = 0x80;
const OPTIONAL_SIZE: u16 = 0xF0;
/// Bigger than an s21 on/off switch.
const SECTION: usize = 40 << 10;

/// A 64-bit DLL holding `files` as s21 packs it: each name then its bytes in one section, then a
/// record (name VA, name length, data VA, data length) of each, `s21car.json` last.
fn dll_bytes(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut records = Vec::new();
    let va = |at: usize| BASE + u64::from(RVA) + u64::try_from(at).unwrap();
    for (name, bytes) in files {
        let at = data.len();
        data.extend(name.as_bytes());
        data.extend(bytes);
        let len = |n: usize| u64::try_from(n).unwrap();
        for w in [
            va(at),
            len(name.len()),
            va(at + name.len()),
            len(bytes.len()),
        ] {
            records.extend(w.to_le_bytes());
        }
    }
    data.extend(records);
    assert!(data.len() < SECTION);
    data.resize(SECTION, 0);
    let mut out = vec![0u8; RAW];
    out[..2].copy_from_slice(b"MZ");
    out[0x3C..0x40].copy_from_slice(&u32::try_from(PE).unwrap().to_le_bytes());
    out[PE..PE + 4].copy_from_slice(b"PE\0\0");
    out[PE + 6..PE + 8].copy_from_slice(&1u16.to_le_bytes());
    out[PE + 20..PE + 22].copy_from_slice(&OPTIONAL_SIZE.to_le_bytes());
    out[PE + 24..PE + 26].copy_from_slice(&0x20Bu16.to_le_bytes());
    out[PE + 48..PE + 56].copy_from_slice(&BASE.to_le_bytes());
    let s = PE + 24 + usize::from(OPTIONAL_SIZE);
    out[s..s + 5].copy_from_slice(b".data");
    let size = u32::try_from(SECTION).unwrap();
    let raw = u32::try_from(RAW).unwrap();
    for (at, w) in [(8, size), (12, RVA), (16, size), (20, raw)] {
        out[s + at..s + at + 4].copy_from_slice(&w.to_le_bytes());
    }
    out.extend(data);
    out
}

/// The s21 car packed in its own DLL.
pub(super) fn dll(host: &Memory, _game: &Path) {
    let src = Path::new("dll-source");
    write_bcps(host, src);
    let mut files: Vec<(String, Vec<u8>)> = host
        .list(src)
        .unwrap()
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, host.get(&p).unwrap())
        })
        .collect();
    // `s21car.json` last, as s21 packs it
    files.sort_by_key(|(n, _)| n == "s21car.json");
    let dll = cars().join("s21dll").join("mods").join("bcps.dll");
    host.put(&dll, dll_bytes(&files));
}

/// The car, and another pack's shared list for it (`.s21diff` with no `s21car.json`).
pub(super) fn shared_lists(host: &Memory, _game: &Path) {
    bcps(host, "a-car");
    let lists = cars().join("b-lists").join("mods").join("bcps");
    host.put(&lists.join("dials.s21diff"), diff(fixture::DIALS, 0, b"ZZ"));
}

/// s21carloader's shared grafts: a stock model replaced whole, and a new entry with no car.
pub(super) fn grafts(host: &Memory, _game: &Path) {
    let shared = cars()
        .join("wheel")
        .join("mods")
        .join("s21carloader")
        .join("shared");
    let key = |n: &str| format!("{:016x}", name_hash(n));
    let archive = key("levels/vehicles/fast");
    let json = serde_json::json!({ "grafts": [
        { "file": "levels.rpf", "archive": archive, "name": key("fast_hi"),
          "ty": fixture::MODEL, "like": null, "virt": 0, "needs": [key("wheel_badge")],
          "path": "fast_hi.zft" },
        { "file": "levels.rpf", "archive": archive, "name": key("new_hi"),
          "ty": fixture::MODEL, "like": key("fast_hi"), "path": "new_hi.zft" }
    ]});
    host.put(&shared.join("shared.json"), json.to_string());
    host.put(&shared.join("fast_hi.zft"), [7u8; 32]);
    host.put(&shared.join("new_hi.zft"), [7u8; 32]);
}

/// The car with a `valet.ini`: its dials, roofs, sound and what is left out (its item, a mod shop
/// part, and one without its part's code).
pub(super) fn valet(host: &Memory, _game: &Path) {
    let dir = bcps(host, "valet");
    let ini = format!(
        "[car]\ncode={:x}\n[gauges]\non=1\n[roof]\non=1\n[sound]\nlike=fast\n[item]\nid=my_item\n[part1]\nid=my_hood\npart=1a2b3c4d\ncopy=ae64ac90\n[part2]\nid=my_wing\n[spoiler]\nparent=3\n[dents]\nprint=0.5\n[keep]\nprint=1\n",
        name_hash("bcps")
    );
    host.put(&dir.join("valet.ini"), ini);
}

/// The car with ray-tracing trees (type 17, `core_bvh4.rpf`): one its donor's as it is, left out,
/// and one of its own, staged.
pub(super) fn ray_tracing(host: &Memory, game: &Path) {
    fixture::add_trees(host, game).unwrap();
    let dir = bcps(host, "rt");
    let json = dir.join("s21car.json");
    let mut car: serde_json::Value = serde_json::from_slice(&host.get(&json).unwrap()).unwrap();
    let key = |n: &str| format!("{:016x}", name_hash(n));
    for (name, path) in [("bcps_hi", "rt_hi.s21diff"), ("bcps", "rt.s21diff")] {
        car["grafts"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "file": fixture::TREES, "archive": key("levels/vehicles/fast_bvh"),
                "name": key(name), "ty": fixture::TREE, "like": key("fast_hi"),
                "virt": 0, "path": path
            }));
    }
    host.put(&json, car.to_string());
    host.put(
        &dir.join("rt_hi.s21diff"),
        diff(fixture::FAST_TREE, 0, &fixture::FAST_TREE[..1]),
    );
    host.put(&dir.join("rt.s21diff"), diff(fixture::FAST_TREE, 0, b"X"));
}

/// An s21 car whose only graft is an untyped audio metadata file (`audio.rpf`), staged by the path
/// the game opens it by.
pub(super) fn audio_graft(host: &Memory, game: &Path) {
    let dir = cars().join("constellation").join("mods").join("bcps");
    let key = format!("{:016x}", name_hash(fixture::REL));
    let json = serde_json::json!({
        "name": "bcps",
        "grafts": [ { "file": "audio.rpf", "name": key, "from": key, "path": "game_common.s21diff" } ],
        "parts": []
    });
    host.put(&dir.join("s21car.json"), json.to_string());
    let mut g = game::Archives::with_exe(host, game, fixture::exe());
    let (a, e) = g.find("audio.rpf", name_hash(fixture::REL)).unwrap();
    let stock = g.read_entry(a, &e).unwrap();
    let at = u32::try_from(stock.len() - 2).unwrap();
    host.put(&dir.join("game_common.s21diff"), diff(&stock, at, b"CK"));
}

/// An s21 car whose only graft replaces an untyped entry of `audio.rpf` that has no path (its
/// list of metadata names) with longer bytes: no name or type to stage it by, and no room for it as
/// byte ranges, so it is left out, with a line.
pub(super) fn untyped_graft(host: &Memory, _game: &Path) {
    let dir = cars().join("constellation").join("mods").join("bcps");
    let key = format!("{:016x}", name_hash("manifest"));
    let json = serde_json::json!({
        "name": "bcps",
        "grafts": [ { "file": "audio.rpf", "name": key, "path": "manifest.txt" } ],
        "parts": []
    });
    host.put(&dir.join("s21car.json"), json.to_string());
    let names =
        "BaseCommon:game_common:GameObjects\nBaseCommon:bcps_common:GameObjects\n".repeat(64);
    host.put(&dir.join("manifest.txt"), names);
}

/// A WAV of 16-bit PCM, `channels` channels at `rate`, of `samples` frames of a rising ramp.
pub(super) fn wav(channels: u16, rate: u32, samples: u16) -> Vec<u8> {
    let data: Vec<u8> = (0..samples)
        .flat_map(|s| std::iter::repeat_n(s.wrapping_mul(64).to_le_bytes(), channels.into()))
        .flatten()
        .collect();
    let mut b = b"RIFF".to_vec();
    b.extend(u32::try_from(36 + data.len()).unwrap().to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(channels.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * u32::from(channels) * 2).to_le_bytes());
    b.extend((channels * 2).to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    b.extend(data);
    b
}

/// hazey's sound pack beside an s21 car (Hazey Car Loader 2.0, the M5 Touring 0.6's layout):
/// `SOUND/` next to `mods/` with the four loops (`idle` in stereo at 44.1 kHz, made mono at
/// 48 kHz), the two up shifts, a pop, `rpm.txt` and `sound.json`.
pub(super) fn hazey_sound(host: &Memory, _game: &Path) {
    let top = cars().join("hazey-m5");
    write_bcps(host, &top.join("mods").join("bcps"));
    let sound = top.join("SOUND");
    host.put(&sound.join("idle.wav"), wav(2, 44_100, 64));
    for n in ["low", "mid", "high", "dsg1", "dsg2", "pop1"] {
        host.put(&sound.join(format!("{n}.wav")), wav(1, 48_000, 32));
    }
    host.put(&sound.join("rpm.txt"), "810,2250,4100,6100,6900\r\n");
    host.put(&sound.join("sound.json"), r#"{"schema":1,"volume":0.8}"#);
    host.put(&sound.join("plugins").join("Gear.asi"), b"MZ".as_slice());
}

/// hazey's own sound in the game's audio beside an s21 car (Hazey Car Loader 2.1, the M2 G87
/// 0.2's layout): `s21car.json`'s `native_sound` names a `.hzsound` made over the test game's
/// entries; checked against them and left out, as vise-vfs cannot serve its sound bank.
pub(super) fn native_sound(host: &Memory, _game: &Path) {
    use autoport_testkit::hzsound::{Over, file};
    let dir = bcps(host, "hazey-m2");
    let json = dir.join("s21car.json");
    let mut car: serde_json::Value = serde_json::from_slice(&host.get(&json).unwrap()).unwrap();
    car["native_sound"] = serde_json::json!({
        "path": "bcps.hzsound",
        "archive": format!("{:016x}", name_hash(fixture::BANK_ARCHIVE)),
        "bank": format!("{:016x}", name_hash(fixture::BANK)),
        "name": "bcps",
    });
    host.put(&json, car.to_string());
    let [objects, records, bank] = fixture::native_stock().unwrap();
    let over = Over {
        objects: &objects,
        object_names: 0,
        records: &records,
        record_names: 0,
        bank: &bank,
    };
    host.put(&dir.join("bcps.hzsound"), file("bcps", &over));
}

/// PROJECT OASIS's independent install of a new car with no donor (`vi_wrx`): its models and own
/// record in `addon/`, the game's car list with a row appended as OASIS appends its startup
/// records' names, a class sheet the test game has not, its badges, its boot plugin and its script.
pub(super) fn independent(host: &Memory, _game: &Path) {
    use autoport_read::read::scan::independent::{
        ADDON, BADGE_TABLE, BOOT_PLUGINS, FOLDER, record_name,
    };
    use autoport_testkit::lists::car_list;
    use autoport_write::write::s21build::lists::psin_append;
    let root = cars().join("wrx").join("files");
    let mods = root.join("mods");
    let dir = mods.join("stream").join(FOLDER);
    let addon = dir.join(ADDON);
    for s in ["", "_hi", "_mid"] {
        host.put(
            &addon.join(format!("vi_wrx{s}.zft")),
            format!("RSC8 vi_wrx{s}"),
        );
    }
    host.put(&addon.join(record_name("vi_wrx")), synthetic(0));
    host.put(
        &addon.join("vsfswk0n1.zmt"),
        b"RSC8 its vehicleinfostr".as_slice(),
    );
    let content = psin_append(
        &car_list(),
        &[read::formats::s21::append(&one_more_bytes()).unwrap()],
    )
    .unwrap();
    host.put(&dir.join("vehiclecontent.zmt"), content);
    host.put(&dir.join("vehicles_cars_coupe.zmt"), car_list());
    host.put(
        &mods.join("VIWorkshop").join("addons.tsv"),
        b"vi_wrx\t977cf7f786198579\tWRX 2005\n".as_slice(),
    );
    let badges = mods.join("textures").join("VI-Workshop");
    host.put(
        &badges.join(format!("vi_wrx.{BADGE_TABLE}")),
        b"badges".as_slice(),
    );
    for key in ["ffffdb3db88137b9", "ffffef0ab7c5d4f5"] {
        host.put(&badges.join(format!("{key}.dgtex")), [7u8; 64].as_slice());
    }
    host.put(
        &root.join("plugins").join(BOOT_PLUGINS[0]),
        b"MZ".as_slice(),
    );
    host.put(
        &root.join("scripts").join("vi_wrx.luau"),
        b"local car = vise.mm3_64(\"vi_wrx\")\n".as_slice(),
    );
}

/// VISE packages in a pack, as Hazey Car Loader 2.0 ships them: `aaa` with a register fragment,
/// a car name, a diff of `data/dials`, two clones and a stock entry under a new key; `bbb` (same
/// `load_order`, after `aaa` by id) with its own diff of `data/dials` (joined after `aaa`'s), a
/// clone and a stock entry of names `aaa` has (left out); `ccc`, whose `tables.json` vise-vfs
/// rejects.
pub(super) fn package_rows(host: &Memory, _game: &Path) {
    let dials = format!("0x{:016x}", name_hash("data/dials"));
    let manifest = |id: &str| format!(r#"{{"schema":"vise.mod.v1","id":"{id}","name":"{id}"}}"#);
    let entries = |from: &str| {
        serde_json::json!({ "schema": "vise.stock_entries.v1", "entries": [
            { "key": "0x00000000000000a1", "ext": "zmt", "from": from, "file": "data.rpf" }
        ]})
        .to_string()
    };
    let packages = cars().join("hazey-pack").join("packages");
    let aaa = serde_json::json!({
        "schema": "vise.table_merge.v1",
        "vehicles": ["vpa"],
        "register": "vpa.s21reg",
        "diffs": [{ "entry": dials, "file": "data.rpf", "data": "dials.s21diff" }],
        "clone": [
            { "table": "register", "from": "fast", "as": "vpa", "set": { "year": 1999 } },
            { "table": "walk", "from": "fast", "as": "vpa" }
        ]
    });
    let bbb = serde_json::json!({
        "schema": "vise.table_merge.v1",
        "diffs": [{ "entry": dials, "file": "data.rpf", "data": "dials.s21diff" }],
        "clone": [{ "table": "walk", "from": "fast", "as": "vpa" }]
    });
    let fragment = fragment(0x55).encode();
    super::packs::put_all(
        host,
        &packages.join("aaa"),
        &[
            ("vise.mod.json", manifest("aaa").into_bytes()),
            ("tables/tables.json", aaa.to_string().into_bytes()),
            ("tables/vpa.s21reg", fragment),
            ("tables/dials.s21diff", diff(fixture::DIALS, 0, b"AA")),
            ("entries/entries.json", entries(&dials).into_bytes()),
        ],
    );
    super::packs::put_all(
        host,
        &packages.join("bbb"),
        &[
            ("vise.mod.json", manifest("bbb").into_bytes()),
            ("tables/tables.json", bbb.to_string().into_bytes()),
            ("tables/dials.s21diff", diff(fixture::DIALS, 1, b"BB")),
            ("entries/entries.json", entries(&dials).into_bytes()),
        ],
    );
    super::packs::put_all(
        host,
        &packages.join("ccc"),
        &[
            ("vise.mod.json", manifest("ccc").into_bytes()),
            (
                "tables/tables.json",
                br#"{"schema":"vise.table_merge.v1","vehicles":["vpc"],"extra":1}"#.to_vec(),
            ),
        ],
    );
}
