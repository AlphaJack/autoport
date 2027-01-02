//! Every pack layout Autoport knows, end to end and offline: a stand-in game folder and one made-up
//! pack per format, built here from invented bytes (nothing of the game), then scanned, planned,
//! checked against the stand-in game, staged as a VISE package and listed in `cars-metadata.json`.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "helpers outside `#[test]` build fixtures: a failure fails the test"
)]
#![expect(
    clippy::disallowed_methods,
    reason = "the packs and the game are written to the disk, as players have them"
)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use autoport_core::plan::{Plan, assets, plan};
use autoport_core::{load_packs, rebuild_decoded};
use autoport_io::Disk;
use autoport_ir::cache::Cache;
use autoport_ir::ir::Format;
use autoport_read::model::{Component, Pack, Support};
use autoport_write::{write::apply, write::metadata, write::package};
use sha2::{Digest, Sha256};

const LEVELS: usize = 64 << 10;
const PACKS: usize = 8 << 10;
const AUDIO: usize = 8 << 10;

fn stock(len: usize, seed: u8) -> Vec<u8> {
    (0..len)
        .map(|i| u8::try_from(i % 251).unwrap() ^ seed)
        .collect()
}

fn sha(b: &[u8]) -> [u8; 32] {
    Sha256::digest(b).into()
}

fn hex(b: &[u8]) -> String {
    use std::fmt::Write as _;
    b.iter().fold(String::new(), |mut s, x| {
        write!(s, "{x:02x}").ok();
        s
    })
}

fn i32_of(n: usize) -> [u8; 4] {
    i32::try_from(n).unwrap().to_le_bytes()
}

fn i64_of(n: usize) -> [u8; 8] {
    i64::try_from(n).unwrap().to_le_bytes()
}

fn write(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, bytes).unwrap();
}

/// A zip of deflated entries, as most packs are.
fn zip(path: &Path, files: &[(&str, &[u8])]) {
    let mut out = Vec::new();
    let mut zip = rawzip::ZipArchiveWriter::new(&mut out);
    for (name, data) in files {
        let (mut entry, config) = zip
            .new_file(*name)
            .compression_method(rawzip::CompressionMethod::DEFLATE)
            .start()
            .unwrap();
        let enc = flate2::write::DeflateEncoder::new(&mut entry, flate2::Compression::default());
        let mut w = config.wrap(enc);
        w.write_all(data).unwrap();
        let (enc, descriptor) = w.finish().unwrap();
        enc.finish().unwrap();
        entry.finish(descriptor).unwrap();
    }
    zip.finish().unwrap();
    fs::write(path, out).unwrap();
}

/// A Kagasaki range `.dat`: magic, count, then `{i64 offset, i32 size, old sha, new sha, data}`.
fn range_records(game: &[u8], records: &[(usize, &[u8])]) -> Vec<u8> {
    let mut v = Vec::new();
    for (off, data) in records {
        v.extend(i64_of(*off));
        v.extend(i32_of(data.len()));
        v.extend(sha(&game[*off..*off + data.len()]));
        v.extend(sha(data));
        v.extend(*data);
    }
    v
}

fn autopak(levels: &[u8], off: usize, data: &[u8]) -> Vec<u8> {
    let s = |v: &mut Vec<u8>, t: &str| {
        v.extend(i32_of(t.len()));
        v.extend(t.as_bytes());
    };
    let mut v = b"AUTOPAK1".to_vec();
    s(&mut v, "Made-up Coupe");
    s(&mut v, "comet7");
    s(&mut v, "comet7");
    v.extend(1i32.to_le_bytes());
    s(&mut v, "levels.rpf");
    v.extend(i64_of(LEVELS));
    v.extend(1i32.to_le_bytes());
    v.extend(0i32.to_le_bytes());
    v.extend(i64_of(off));
    v.extend(i32_of(data.len()));
    v.extend(sha(&levels[off..off + data.len()]));
    v.extend(sha(data));
    v.extend(data);
    let h = sha(&v);
    v.extend(h);
    v
}

fn leb(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = u8::try_from(v & 0x7f).unwrap();
        v >>= 7;
        if v == 0 {
            return out.push(b);
        }
        out.push(b | 0x80);
    }
}

fn deflate(b: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(b).unwrap();
    e.finish().unwrap()
}

/// A `VRV1` recipe of one 4-byte chunk at 0x8000 of levels.rpf, rebuilt as "made".
fn vrv1() -> Vec<u8> {
    let mut b = Vec::new();
    leb(&mut b, 10);
    b.extend(b"levels.rpf");
    leb(&mut b, 1);
    leb(&mut b, 0x8000);
    leb(&mut b, 12);
    leb(&mut b, 4);
    b.extend(sha(b"was!"));
    b.extend(sha(b"made"));
    leb(&mut b, 4);
    b.extend(b"made");
    leb(&mut b, 0);
    let mut out = b"VRV1".to_vec();
    out.extend(deflate(&b));
    out
}

/// An `MVP1` build recipe of one model, `stream/multivia.zft`, from `esskey`'s.
fn mvp1() -> Vec<u8> {
    let mut b = Vec::new();
    let text = |b: &mut Vec<u8>, t: &str| {
        b.extend(i32_of(t.len()));
        b.extend(t.as_bytes());
    };
    b.extend(i32_of(1));
    b.push(1);
    text(&mut b, "stream/multivia.zft");
    b.extend([0; 32]);
    text(&mut b, "esskey/stream/multivia.zft");
    let mut out = b"MVP1".to_vec();
    out.extend(i32_of(b.len()));
    out.extend(deflate(&b));
    out
}

/// A Czft `.ctex` of one texture in one 4 KiB piece.
fn ctex() -> Vec<u8> {
    let mut v = b"CZTX".to_vec();
    v.extend(1u32.to_le_bytes());
    v.extend(1u32.to_le_bytes());
    v.extend(0x1234u64.to_le_bytes());
    v.extend(1u32.to_le_bytes());
    v.extend(4096u32.to_le_bytes());
    v.extend(0x2000u64.to_le_bytes());
    for n in [0x100u32, 4096, 0, 0] {
        v.extend(n.to_le_bytes());
    }
    v.extend([7u8; 4096]);
    v
}

fn rsc(tag: &str) -> Vec<u8> {
    let mut v = b"RSC8b\0\0\0".to_vec();
    v.extend(tag.as_bytes());
    v
}

struct World {
    dir: PathBuf,
    game: PathBuf,
    packs: PathBuf,
    levels: Vec<u8>,
    packs_rpf: Vec<u8>,
    audio: Vec<u8>,
}

fn world(name: &str) -> World {
    let dir = std::env::temp_dir().join(format!("autoport-formats-{name}-{}", std::process::id()));
    fs::remove_dir_all(&dir).ok();
    let (game, packs) = (dir.join("Game"), dir.join("cars"));
    let (levels, packs_rpf, audio) = (stock(LEVELS, 0), stock(PACKS, 0x5a), stock(AUDIO, 0xa5));
    write(&game, "levels.rpf", &levels);
    write(&game, "packs.rpf", &packs_rpf);
    write(&game, "Audio.RPF", &audio);
    fs::create_dir_all(&packs).unwrap();
    World {
        dir,
        game,
        packs,
        levels,
        packs_rpf,
        audio,
    }
}

/// A copy of `w`'s game, in a folder named after `file`, with `bytes` in place of `file`: Windows
/// writes no file that is mapped, and the game's are, once read.
fn game_with(w: &World, file: &str, bytes: &[u8]) -> PathBuf {
    let game = w.dir.join(format!("Game-{file}"));
    for (name, stock) in [
        ("levels.rpf", &w.levels),
        ("packs.rpf", &w.packs_rpf),
        ("Audio.RPF", &w.audio),
    ] {
        write(&game, name, if name == file { bytes } else { stock });
    }
    game
}

/// The range packs (E): `.dat`s with and without a header, AUTOPAK1, XOR deltas, before/after blocks.
fn range_packs(w: &World) {
    let p = &w.packs;
    // E: Kagasaki range .dat with header and credits.
    let mut dat = b"M4CYMOD1".to_vec();
    dat.extend(2i32.to_le_bytes());
    dat.extend(range_records(
        &w.levels,
        &[(0x100, b"m4-a"), (0x200, b"m4-b")],
    ));
    dat.extend(b"\r\nMade-up M4 (replaces cypher) v1.0\r\n");
    write(p, "kagasaki/M4-Mod/m4-mod.dat", &dat);
    write(p, "kagasaki/M4-Mod/M4Mod.ps1", "# installer, never run");

    // E: header-less ranges (Ducati), archive named by the script, packed in a zip.
    let bare = range_records(&w.audio, &[(0x40, b"sound")]);
    let script = b"Copy-Item ducati-sound.dat -> audio.rpf\r\n";
    zip(
        &p.join("ducati.zip"),
        &[
            ("Ducati/ducati-sound.dat", &bare),
            ("Ducati/install.ps1", script),
        ],
    );

    // E: AUTOPAK1.
    write(p, "hazey/files/car.dat", autopak(&w.levels, 0x300, b"gt3"));

    // E: XOR delta described by the installer's assignments.
    let (off, delta) = (0x400usize, [0x11u8, 0x22, 0x33, 0x44]);
    let old = &w.levels[off..off + 4];
    let new: Vec<u8> = old.iter().zip(delta).map(|(a, b)| a ^ b).collect();
    let ps1 = format!(
        "$offset={off}L\n$length={LEVELS}L\n$count=4\n$stock='{}'\n$tuned='{}'\n$patchHash='{}'\n# levels.rpf levels.rpf\n",
        hex(&sha(old)),
        hex(&sha(&new)),
        hex(&sha(&delta))
    );
    write(p, "saveiro/Iluminacao/Saveiro.delta", delta);
    write(p, "saveiro/Instalar.ps1", ps1);

    // E: XOR delta with a JSON manifest, checked against the whole stock archive.
    let pdelta = [1u8; 8];
    let manifest = format!(
        r#"{{"offset": 512, "length": 8, "original": "{}", "files": {{"packs.rpf": {PACKS}}},
            "components": {{"Perfil\\Catalogo.pmdelta": "{}"}}}}"#,
        hex(&sha(&w.packs_rpf)),
        hex(&sha(&pdelta))
    );
    write(p, "trailblazer/Perfil/Catalogo.pmdelta", pdelta);
    write(p, "trailblazer/Perfil/manifesto.json", manifest);
    write(
        p,
        "trailblazer/Instalar.ps1",
        "Confirm packs.rpf; Copy packs.rpf",
    );

    // E: before/after blocks, archive named by a Python script read as text.
    write(p, "m1000rr/luzes/1280.antes", &w.levels[1280..1290]);
    write(p, "m1000rr/luzes/1280.bmw", b"0123456789");
    write(p, "m1000rr/BMW.py", "LEVELS=GAME/'levels.rpf'");
    write(p, "m1000rr/modelos/alvinov1_hi.zft", rsc("bike"));
}

/// The packs of models (D, A, `CarsVIMod`, OASIS, VI-VehicleMods): streamed, loose, Czft, with their textures.
fn model_packs(w: &World) {
    let p = &w.packs;
    // D: vise-vfs stream replacement, and an add-on with a new name.
    write(p, "celta/mods/stream/celta/akane_hi.zft", rsc("akane"));
    write(p, "bmw320/mods/stream/bmw320d_hi.zft", rsc("new car"));

    // D: loose stock-named models and a .dgtex beside them.
    write(p, "laferrari/files/furia_hi.zft", rsc("furia"));
    write(p, "laferrari/files/laferrari_inside.dgtex", b"DGTX made-up");
    write(p, "laferrari/files/setup.ps1", "# copies files to vise");

    // A: Czft replacement models; one with .ctex textures, converted with the game's texture
    // pools (the stand-in game has none).
    write(p, "czft/mods/carloader/ganado_mid.zft", rsc("ganado"));
    write(p, "charger/mods/carloader/buffalo6_hi.zft", rsc("buffalo"));
    write(p, "charger/mods/carloader/buffalo6.ctex", ctex());
    // CarsVIMod: Czft's layout under `mods/CarsVIMod/cars/`
    write(
        p,
        "carsvi/mods/CarsVIMod/cars/baller2_hi.zft",
        rsc("baller2"),
    );
    // PROJECT OASIS .viCAR: a replacement (a VISE package, `stream/`) and an add-on (Vehicle Forge's set)
    write(
        p,
        "oasisrep/workshop.json",
        r#"{"version":1,"id":"asterope2","route":"replace"}"#,
    );
    write(
        p,
        "oasisrep/mods/stream/asterope2/asterope2_hi.zft",
        rsc("asterope2"),
    );
    write(
        p,
        "oasisadd/workshop.json",
        r#"{"version":1,"id":"aeone","route":"addon"}"#,
    );
    write(p, "oasisadd/resources/aeone_hi.zft", rsc("aeone"));
    write(
        p,
        "oasisadd/resources/aeone_vehicleinfostr.zmt",
        rsc("info"),
    );
    write(
        p,
        "oasisadd/index/addons.tsv",
        "aeone\t0123456789abcdef\tAEON E\n",
    );
    // VI-VehicleMods' PS5 car patch
    let mut vm = b"VIMODPT1".to_vec();
    vm.resize(108, 0);
    for s in [
        "app0",
        "levels_concat.rpf",
        "mycar",
        "coquette_hatch",
        "PPSA38500",
        "01.002.001",
    ] {
        vm.extend(u16::try_from(s.len()).unwrap().to_le_bytes());
    }
    for s in [
        "app0",
        "levels_concat.rpf",
        "mycar",
        "coquette_hatch",
        "PPSA38500",
        "01.002.001",
    ] {
        vm.extend(s.as_bytes());
    }
    write(p, "vmods/mycar.vmpatch", vm);
    // a .ctex with no model of its own waits with the pack's add-on car
    write(p, "bugatti/carloader/vitello.ctex", ctex());
}

/// The add-ons and their kin (B, C, I): a Czft add-on, a `.bikepack`, s21 cars, `patches.txt`.
fn addon_packs(w: &World) {
    let p = &w.packs;
    // B: Czft add-on, .bikepack.
    write(
        p,
        "fusion/car/fusion16/car.txt",
        "group=vehicles\ndonor=akane\ntitle=Made-up Fusion\n",
    );
    let pack_json = br#"{"name":"H750","title":"Made-up Bike","base":"double","credit":{"license":"CC BY 4.0"}}"#;
    zip(
        &p.join("nr750-folder.bikepack.tmp"),
        &[("pack.json", pack_json), ("bike/h750_hi.zft", &rsc("bike"))],
    );
    fs::create_dir_all(p.join("nr750")).unwrap();
    fs::rename(
        p.join("nr750-folder.bikepack.tmp"),
        p.join("nr750").join("H750.bikepack"),
    )
    .unwrap();

    // C: s21 car, and an s21 car inside a DLL.
    let car = r#"{"name":"golfgti","grafts":[{"file":"levels.rpf","name":"fdd573ab679c0cc6","ty":3,"like":"9132b1fa6b156c7c","path":"golfgti_hi.zft"}],"parts":[]}"#;
    write(p, "golf/mods/golfgti/s21car.json", car);
    write(p, "golf/mods/golfgti/golfgti_hi.zft", rsc("golf"));
    let json = br#"{"name":"bullet350","grafts":[],"parts":[]}"#;
    let dll = car_dll(&[("lights.s21diff", b"S21DIFF1"), ("s21car.json", json)]);
    write(p, "bullet/mods/bullet350.dll", dll);

    // I: patches.txt (decoded resources).
    write(p, "vida/cars/Made-up/car/elegy_hi_cpu0.bin", [0u8; 4]);
    write(
        p,
        "vida/cars/Made-up/patches.txt",
        "levels.rpf\t0x800\t4\tcar\\elegy_hi_cpu0.bin\n",
    );
}

/// The packs recognised, not loaded yet, or refused: vicerpf mods, recipes, Vehicle Forge and OASIS projects.
fn recognised_packs(w: &World) {
    let p = &w.packs;
    // Recognised, not loaded yet, or refused.
    // G: a vicerpf mod adding a car; one replacing a stock model by name only (as a VISE package, `stream/`).
    write(
        p,
        "leon/vicerpf-mod.json",
        r#"{"name":"leon","build":"1.0.2.1","cars":[{"name":"leon","shown":"Made-up Leon"}]}"#,
    );
    write(p, "leon/stream/leon_hi.zft", rsc("leon"));
    write(
        p,
        "leon/packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/vehiclecontent.zmt.patch.json",
        "{}",
    );
    write(
        p,
        "vicestock/vicerpf-mod.json",
        r#"{"name":"banshee-body"}"#,
    );
    write(p, "vicestock/stream/banshee_hi.zft", rsc("banshee"));
    // Recipes: VRV1 (its stock chunk is not in the stand-in game), MVP1 (an add-on).
    write(p, "valoria/recipe.bin", vrv1());
    write(p, "multivia/files/multivia.dat", mvp1());
    write(p, "forge/my.vehicle", "{}");
    // Vehicle Forge's share file: zipped in a pack, and as a .vadd unpacked; another tool's vehicle.json
    let project = br#"{"schema":1,"model":"forge_kestrel","template":"phoenix"}"#;
    fs::create_dir_all(p.join("vadd")).unwrap();
    zip(
        &p.join("vadd").join("kestrel.vadd"),
        &[("vehicle.json", project), ("assets/kestrel.glb", b"glTF")],
    );
    write(p, "vaddopen/vehicle.json", project);
    write(p, "vaddopen/assets/kestrel.glb", b"glTF");
    write(p, "celta/vehicle.json", r#"{"name":"some other tool"}"#);
    // PROJECT OASIS's project: zipped in a pack, and unpacked; another tool's project.json
    let oasis =
        br#"{"version":1,"module":"vehicles","settings":{"values":{"id":"tushek_aeon_e"}}}"#;
    fs::create_dir_all(p.join("oasisproj")).unwrap();
    zip(
        &p.join("oasisproj").join("aeon.oasis"),
        &[("project.json", oasis), ("source.glb", b"glTF")],
    );
    write(p, "oasisopen/project.json", oasis);
    write(p, "oasisopen/source.glb", b"glTF");
    write(p, "celta/project.json", r#"{"version":1,"module":"peds"}"#);
}

/// The nested packs: a folder holding a zip, a zip holding a zip.
fn nested_packs(w: &World) {
    let p = &w.packs;
    // Nested: a folder holding a zip; a zip holding a zip; a 7z fixture.
    let inner = |model: &str| {
        let path = w.dir.join(format!("{model}.zip"));
        zip(
            &path,
            &[(&format!("Pack/mods/stream/{model}_hi.zft"), &rsc(model))],
        );
        fs::read(&path).unwrap()
    };
    write(p, "download-folder/the-car.zip", inner("zorrusso"));
    zip(
        &p.join("zip-in-zip.zip"),
        &[
            ("readme.txt", b"see inner"),
            ("inner/the-car.zip", &inner("ruiner")),
        ],
    );
}

/// A clash: the same car as `kagasaki`, lower in name order.
fn clash_pack(w: &World) {
    let p = &w.packs;
    // A clash: the same car as `kagasaki`, lower in name order.
    let mut clash = b"REVUMOD1".to_vec();
    clash.extend(1i32.to_le_bytes());
    clash.extend(range_records(&w.levels, &[(0x1000, b"other")]));
    clash.extend(b"\r\nAnother car (replaces cypher)\r\n");
    write(p, "zz-clash/other.dat", &clash);
}

/// One pack per layout. Range packs change disjoint bytes, except `zz-clash`, which replaces the
/// same car as `kagasaki` and must lose to it.
fn build(w: &World) {
    range_packs(w);
    model_packs(w);
    addon_packs(w);
    recognised_packs(w);
    nested_packs(w);
    clash_pack(w);
}

fn find<'a>(packs: &'a [Pack], id: &str, f: Format) -> &'a Component {
    let pack = packs.iter().find(|p| p.id == id).unwrap_or_else(|| {
        panic!(
            "no pack {id}: {:?}",
            packs.iter().map(|p| &p.id).collect::<Vec<_>>()
        )
    });
    pack.components
        .iter()
        .find(|c| c.format == f)
        .unwrap_or_else(|| panic!("{id}: no {f}: {:?} {:?}", pack.components, pack.errors))
}

/// The range packs are read as their formats.
fn ranges_are_recognised(packs: &[Pack]) {
    let ready = Support::Ready;
    // Recognition and readiness, per layout.
    assert_eq!(
        find(packs, "kagasaki", Format::RangeDat).replaces,
        ["cypher"]
    );
    assert_eq!(
        find(packs, "ducati.zip", Format::RangeDat).ranges[0].file,
        "audio.rpf"
    );
    assert_eq!(find(packs, "hazey", Format::AutoPak).replaces, ["comet7"]);
    assert_eq!(find(packs, "saveiro", Format::XorDelta).support, ready);
    assert_eq!(
        find(packs, "trailblazer", Format::XorDelta).ranges[0].file,
        "packs.rpf"
    );
    assert_eq!(
        find(packs, "m1000rr", Format::BeforeAfter).ranges[0].offset,
        1280
    );
    assert_eq!(
        find(packs, "m1000rr", Format::LooseModels).replaces,
        ["alvinov1"]
    );
}

/// The packs of models are read as their formats, the OASIS add-on as one component.
fn models_are_recognised(packs: &[Pack]) {
    let ready = Support::Ready;
    assert_eq!(find(packs, "celta", Format::ViseStream).support, ready);
    assert!(matches!(
        find(packs, "bmw320", Format::ViseStream).support,
        Support::Planned(_)
    ));
    assert_eq!(
        find(packs, "laferrari", Format::LooseModels).replaces,
        ["furia"]
    );
    assert_eq!(
        find(packs, "laferrari", Format::ViseTextures).support,
        ready
    );
    assert_eq!(find(packs, "czft", Format::CzftReplace).support, ready);
    assert!(matches!(
        &find(packs, "charger", Format::CzftReplace).support,
        Support::Refused(why) if why.to_string().contains("texture pools")
    ));
    assert!(matches!(
        find(packs, "bugatti", Format::CzftReplace).support,
        Support::Planned(_)
    ));
    assert_eq!(
        find(packs, "carsvi", Format::CzftReplace).replaces,
        ["baller2"]
    );
    assert_eq!(find(packs, "carsvi", Format::CzftReplace).support, ready);
    assert_eq!(find(packs, "oasisrep", Format::ViseStream).support, ready);
    let oasis = find(packs, "oasisadd", Format::OasisAddon);
    assert_eq!(oasis.adds, ["aeone"]);
    // a car copy of the donor its vehicleinfostr names, made at start; the fixture has no game
    assert!(
        matches!(&oasis.support, Support::Refused(why) if why.to_string().contains("not found in the game folder")),
        "{:?}",
        oasis.support
    );
    let copy = oasis.copy.as_ref().unwrap();
    assert_eq!((copy.name.as_str(), copy.donor.as_deref()), ("aeone", None));
    assert_eq!(
        packs
            .iter()
            .find(|p| p.id == "oasisadd")
            .unwrap()
            .components
            .len(),
        1,
        "the add-on's resources are not read again as loose models"
    );
}

/// The add-ons, s21 cars, vicerpf mods and recipes are read as their formats.
fn addons_are_recognised(packs: &[Pack]) {
    let vm = find(packs, "vmods", Format::VmPatch);
    assert_eq!(
        (vm.label.as_str(), vm.replaces.as_slice()),
        ("mycar", ["coquette_hatch".to_owned()].as_slice())
    );
    assert!(matches!(&vm.support, Support::Refused(why) if why.to_string().contains("PS5")));
    assert_eq!(find(packs, "fusion", Format::CzftAddon).adds, ["fusion16"]);
    assert_eq!(find(packs, "nr750", Format::BikePack).adds, ["h750"]);
    assert_eq!(find(packs, "golf", Format::S21).adds, ["golfgti"]);
    let bullet = find(packs, "bullet", Format::S21Dll);
    assert_eq!(
        (&bullet.adds[..], &bullet.tables[..]),
        (&["bullet350".to_owned()][..], &["lights".to_owned()][..])
    );
    assert!(!find(packs, "vida", Format::PatchesTxt).ranges[0].raw);
    let leon = find(packs, "leon", Format::Vicerpf);
    assert_eq!(
        (leon.label.as_str(), &leon.adds[..]),
        ("Made-up Leon", &["leon".to_owned()][..])
    );
    assert_eq!(leon.tables, ["vehiclecontent"]);
    // car copy reads the game's tables, which the stand-in game does not have
    assert!(
        matches!(&leon.support, Support::Refused(_)),
        "{:?}",
        leon.support
    );
    assert_eq!(
        find(packs, "vicestock", Format::ViseStream).replaces,
        ["banshee"]
    );
    let valoria = find(packs, "valoria", Format::Recipe);
    assert!(
        matches!(&valoria.support, Support::Refused(why) if why.to_string().contains("not the stock")),
        "{:?}",
        valoria.support
    );
    let multivia = find(packs, "multivia", Format::BuildRecipe);
    assert_eq!(multivia.adds, ["multivia"]);
    // built with `car copy`, as the Leon above: the stand-in game has no tables to copy from
    assert!(
        matches!(&multivia.support, Support::Refused(_)),
        "{:?}",
        multivia.support
    );
}

/// The tools' projects and the nested packs are found, and no pack has an error.
fn projects_are_recognised(packs: &[Pack]) {
    find(packs, "forge", Format::VehicleForge);
    for id in ["oasisproj", "oasisopen"] {
        let project = find(packs, id, Format::OasisProject);
        assert_eq!(project.adds, ["tushek_aeon_e"]);
        assert!(matches!(project.support, Support::Planned(_)));
    }
    for id in ["vadd", "vaddopen"] {
        let forge = find(packs, id, Format::VehicleForge);
        assert_eq!(
            (forge.adds.as_slice(), &forge.support),
            (
                ["forge_kestrel".to_owned()].as_slice(),
                &Support::Planned("needs Vehicle Forge's compiler")
            )
        );
    }
    assert!(
        packs
            .iter()
            .find(|p| p.id == "celta")
            .unwrap()
            .components
            .iter()
            .all(|c| !matches!(c.format, Format::VehicleForge | Format::OasisProject))
    );
    find(packs, "download-folder/the-car.zip", Format::ViseStream);
    find(
        packs,
        "zip-in-zip.zip/inner/the-car.zip",
        Format::ViseStream,
    );
    assert!(
        packs.iter().all(|p| p.errors.is_empty()),
        "{:?}",
        packs.iter().map(|p| (&p.id, &p.errors)).collect::<Vec<_>>()
    );
}

/// Checked against the stand-in game: every ready range component serves the pack's bytes, and a game that is not the stock one stops it.
fn ranges_are_served(w: &World, packs: &[Pack], plan: &Plan) {
    let ready = Support::Ready;
    // Checked against the stand-in game: every ready range component serves the pack's bytes.
    let cache = w.dir.join("cache");
    let mut served = Vec::new();
    for at in &plan.kept {
        let c = &packs[at.pack].components[at.component];
        if c.support != ready || c.ranges.is_empty() {
            continue;
        }
        let p = apply::prepare(&Disk, plan.raw(*at), &w.game, Cache(&cache))
            .unwrap_or_else(|e| panic!("{}: {e}", c.label));
        served.extend(p.serve.into_iter().map(|s| (s.file, s.offset, s.bytes)));
    }
    served.sort();
    let at = |file: &str, off: u64| {
        served
            .iter()
            .find(|s| s.0 == file && s.1 == off)
            .map(|s| s.2.clone())
    };
    assert_eq!(at("levels.rpf", 0x100).as_deref(), Some(&b"m4-a"[..]));
    assert_eq!(at("audio.rpf", 0x40).as_deref(), Some(&b"sound"[..]));
    assert_eq!(at("levels.rpf", 0x300).as_deref(), Some(&b"gt3"[..]));
    let xor: Vec<u8> = w.levels[0x400..0x404]
        .iter()
        .zip([0x11, 0x22, 0x33, 0x44])
        .map(|(a, b)| a ^ b)
        .collect();
    assert_eq!(at("levels.rpf", 0x400).as_deref(), Some(&xor[..]));
    let pxor: Vec<u8> = w.packs_rpf[512..520].iter().map(|a| a ^ 1).collect();
    assert_eq!(at("packs.rpf", 512).as_deref(), Some(&pxor[..]));
    assert_eq!(at("levels.rpf", 1280).as_deref(), Some(&b"0123456789"[..]));
    assert_eq!(served.len(), 7);

    // A game that is not the stock one stops the component.
    let mut changed = w.levels.clone();
    changed[0x100] ^= 0xff;
    assert!(
        apply::prepare(
            &Disk,
            &find(packs, "kagasaki", Format::RangeDat).ranges,
            &game_with(w, "levels.rpf", &changed),
            Cache(&cache)
        )
        .is_err()
    );
    let mut other = w.packs_rpf.clone();
    other[0] ^= 1;
    assert!(
        apply::prepare(
            &Disk,
            &find(packs, "trailblazer", Format::XorDelta).ranges,
            &game_with(w, "packs.rpf", &other),
            Cache(&cache)
        )
        .is_err()
    );
}

/// The VISE package of the plan's kept cars.
fn package_is_written(w: &World, packs: &[Pack], plan: &Plan) {
    // The VISE package: stream files by pack, textures apart, nothing that waits.
    let staged = package::stage(&assets::cars(&Disk, packs, plan));
    let names: Vec<&str> = staged
        .iter()
        .map(|s| s.rel.rsplit('/').next().unwrap())
        .collect();
    for want in [
        "akane_hi.zft",
        "furia_hi.zft",
        "laferrari_inside.dgtex",
        "ganado_mid.zft",
        "alvinov1_hi.zft",
        "zorrusso_hi.zft",
        "ruiner_hi.zft",
        "banshee_hi.zft",
    ] {
        assert!(names.contains(&want), "{want} not staged: {names:?}");
    }
    for never in [
        "bmw320d_hi.zft",
        "buffalo6_hi.zft",
        "leon_hi.zft",
        "setup.ps1",
        "golfgti_hi.zft",
    ] {
        assert!(!names.contains(&never), "{never} staged");
    }
    assert!(
        staged
            .iter()
            .all(|s| s.rel.starts_with("stream/") || s.rel.starts_with("textures/"))
    );
    assert!(
        staged
            .iter()
            .filter(|s| Path::new(&s.rel)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("dgtex")))
            .all(|s| s.rel.starts_with("textures/"))
    );
    let vise = w.dir.join("vise").join("packages");
    fs::create_dir_all(&vise).unwrap();
    let written = package::write(&Disk, &vise, &staged, None, &package::Packs::default()).unwrap();
    // the packs' packages: stream and textures are theirs, so there is no shared one
    assert!(written.packages[0].starts_with("autoport-"));
    for id in &written.packages {
        assert!(id.starts_with("autoport-"), "{id}");
        assert!(vise.join(id).join("vise.mod.json").is_file());
    }
}

/// `cars-metadata.json` of the plan.
fn metadata_lists_the_cars(plan: &Plan) {
    // cars-metadata.json: the stock cars replaced, once each.
    let doc: serde_json::Value =
        serde_json::from_str(&metadata::render(&plan.listed(&plan.kept))).unwrap();
    let models: Vec<&str> = doc["cars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["model"].as_str().unwrap())
        .collect();
    for want in ["cypher", "comet7", "akane", "furia"] {
        assert!(models.contains(&want), "{want} not listed: {models:?}");
    }
}

#[test]
fn every_layout_end_to_end() {
    let w = world("all");
    build(&w);
    let mut packs = load_packs(&Disk, &w.packs, Cache(&w.dir.join("cache")));

    // patches.txt resources are rebuilt from the game's archives: the stand-in game has no
    // executable to read them with, so the component is refused, saying why.
    assert!(matches!(
        find(&packs, "vida", Format::PatchesTxt).support,
        Support::Planned(_)
    ));
    let log = rebuild_decoded(&Disk, &mut packs, &w.game, Cache(&w.dir.join("cache")));
    assert!(
        matches!(&find(&packs, "vida", Format::PatchesTxt).support,
            Support::Refused(why) if why.to_string().contains("game_scarlett_master.exe")),
        "{log:?}"
    );

    ranges_are_recognised(&packs);
    models_are_recognised(&packs);
    addons_are_recognised(&packs);
    projects_are_recognised(&packs);
    // The plan: everything loads together except the clash.
    let plan = plan(&packs);
    assert_eq!(plan.clashes.len(), 1, "{:?}", plan.clashes);
    let clash = &plan.clashes[0];
    assert_eq!(packs[clash.skipped.pack].id, "zz-clash");

    ranges_are_served(&w, &packs, &plan);
    package_is_written(&w, &packs, &plan);
    metadata_lists_the_cars(&plan);
    fs::remove_dir_all(&w.dir).ok();
}

/// A 64-bit PE image (40 KiB) whose one section holds `files`, each name followed by its data, then
/// the `(name VA, length, data VA, length)` table an s21 car DLL has.
fn car_dll(files: &[(&str, &[u8])]) -> Vec<u8> {
    const BASE: u64 = 0x1_8000_0000;
    const VA: u64 = 0x1000;
    const RAW: usize = 0x200;
    let mut data = Vec::new();
    let mut table = Vec::new();
    for (name, bytes) in files {
        let at = BASE + VA + data.len() as u64;
        table.extend([
            at,
            name.len() as u64,
            at + name.len() as u64,
            bytes.len() as u64,
        ]);
        data.extend(name.as_bytes());
        data.extend(*bytes);
    }
    data.resize(data.len().next_multiple_of(8), 0);
    data.extend(table.iter().flat_map(|v| v.to_le_bytes()));
    let mut dll = vec![0u8; RAW];
    dll[..2].copy_from_slice(b"MZ");
    dll[0x3c] = 0x40;
    dll[0x40..0x44].copy_from_slice(b"PE\0\0");
    dll[0x46] = 1; // one section
    dll[0x54] = 0xf0; // optional header size
    dll[0x58..0x5a].copy_from_slice(&0x20bu16.to_le_bytes());
    dll[0x70..0x78].copy_from_slice(&BASE.to_le_bytes());
    let s = 0x40 + 24 + 0xf0;
    let len = u32::try_from(data.len()).unwrap();
    dll[s..s + 6].copy_from_slice(b".rdata");
    dll[s + 8..s + 12].copy_from_slice(&len.to_le_bytes());
    dll[s + 12..s + 16].copy_from_slice(&u32::try_from(VA).unwrap().to_le_bytes());
    dll[s + 16..s + 20].copy_from_slice(&len.to_le_bytes());
    dll[s + 20..s + 24].copy_from_slice(&u32::try_from(RAW).unwrap().to_le_bytes());
    dll.extend(data);
    dll.resize(40 << 10, 0);
    dll
}
