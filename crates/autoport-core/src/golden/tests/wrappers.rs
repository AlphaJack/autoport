//! Mods around a vicerpf mod or laid out for another loader, as their tools write them: VI Car
//! Studio's one-file mods, Keystone's data mods, Vice City Studio's mods, mod-loader-ext's mods and
//! `CarsVIMod`'s showroom list.

use std::path::Path;

use autoport_testkit::one_file::{Loader, one_file};
use autoport_testkit::unpack::zip;

use super::cars;
use super::packs::{car_copy, put_all, resource};
use autoport_ir::files::Memory;
use autoport_write::write;

/// `files` (path in the mod, bytes) below `mod/`, as a one-file mod holds them.
fn below_mod(files: &[(&str, Vec<u8>)]) -> Vec<(String, Vec<u8>)> {
    (files.iter())
        .map(|(rel, b)| (format!("mod/{rel}"), b.clone()))
        .collect()
}

/// A `.dll` one-file mod adding a car (`car copy` output) and a `.so` one of a stock model by
/// name; the loaders' own entries (vicerpf, a licence, a readme) are read past.
pub(super) fn one_file_mods(host: &Memory, game: &Path) {
    let made = car_copy(host, game, ("vics", Some("VICS Car")));
    let manifest =
        br#"{"name": "vics", "build": "1.0.2.1", "cars": [{"name": "vics", "shown": "VICS Car"}]}"#;
    let mut entries = vec![("LICENSE.vicerpf".to_owned(), b"MIT".to_vec())];
    entries.extend(below_mod(&[("vicerpf-mod.json", manifest.to_vec())]));
    let copied: Vec<(&str, Vec<u8>)> = (made.files.iter())
        .map(|(rel, b)| (rel.as_str(), b.clone()))
        .collect();
    entries.extend(below_mod(&copied));
    let refs: Vec<(&str, &[u8])> = (entries.iter())
        .map(|(n, b)| (n.as_str(), b.as_slice()))
        .collect();
    host.put(
        &cars().join("vics-car.dll"),
        one_file(Loader::Dll, &refs).unwrap(),
    );
    let hi = resource(b"vics hi");
    let so: [(&str, &[u8]); 4] = [
        ("vicerpf-0.4.0", b"\x7fELF vicerpf"),
        ("README.md", b"# vics-m2\n"),
        ("mod/vicerpf-mod.json", br#"{"name": "vics-m2"}"#),
        ("mod/stream/akane_hi.zft", hi.as_slice()),
    ];
    host.put(
        &cars().join("vics-m2.so"),
        one_file(Loader::So, &so).unwrap(),
    );
}

/// Keystone's `mod.json` of a data mod for vicerpf named `id`, its package at `entry`.
fn keystone_data(id: &str, entry: &str) -> String {
    serde_json::json!({"spec": 1, "id": id, "name": id, "version": "1.0.0", "authors": ["me"],
        "license": "MIT", "kind": "data", "framework": {"id": "vicerpf", "version": ">=0.8"},
        "entry": entry, "builds": ["xbox-1.0.2.1"]})
    .to_string()
}

/// Keystone's mods folder: a data mod whose entry is a folder (a vicerpf mod with no new car), one
/// whose entry is a `.zip` of a vicerpf mod of a stock model by name (a pack of its own), one
/// turned off, and a script mod, left to the readers of its files.
pub(super) fn keystone(host: &Memory, game: &Path) {
    let mods = cars().join("keystone").join("mods");
    let folder = mods.join("me.e46");
    host.put(&folder.join("mod.json"), keystone_data("me.e46", "package"));
    let made = car_copy(host, game, ("nocarx", None));
    let patch = write::bikepack::patch_path();
    put_all(
        host,
        &folder.join("package"),
        &[
            ("vicerpf-mod.json", br#"{"name": "ks-e46"}"#.to_vec()),
            (patch.as_str(), made.files[&patch].clone()),
        ],
    );
    let zipped = mods.join("me.m2");
    host.put(&zipped.join("mod.json"), keystone_data("me.m2", "m2.zip"));
    let hi = resource(b"keystone hi");
    let package = zip(&[
        (b"m2/vicerpf-mod.json", br#"{"name": "ks-m2"}"#),
        (b"m2/stream/akane_hi.zft", hi.as_slice()),
    ]);
    host.put(&zipped.join("m2.zip"), package.unwrap());
    let off = mods.join(".disabled").join("me.off");
    host.put(&off.join("mod.json"), keystone_data("me.off", "package"));
    put_all(
        host,
        &off.join("package"),
        &[
            ("vicerpf-mod.json", br#"{"name": "ks-off"}"#.to_vec()),
            ("stream/akane.zft", resource(b"keystone off")),
        ],
    );
    let horn = mods.join("me.horn");
    host.put(
        &horn.join("mod.json"),
        r#"{"spec": 1, "id": "me.horn", "kind": "script", "framework": {"id": "vise"}, "entry": "main.luau"}"#,
    );
    host.put(&horn.join("main.luau"), "-- horn\n");
}

/// Vice City Studio's mods: one of vicerpf's own files with the studio's `vcs/` folder (loads,
/// `vcs/` left out), one made with the studio's additions (refused), and one with no manifest, as
/// some downloads are (found by the studio's rule).
pub(super) fn vice_city_studio(host: &Memory, game: &Path) {
    let made = car_copy(host, game, ("vcsx", None));
    let patch = write::bikepack::patch_path();
    let root = cars().join("vcs");
    let manifest = |name: &str, files: &[&str]| {
        serde_json::json!({"author": "", "build": "1.0.2.1", "description": "", "files": files,
            "name": name, "version": "1.0"})
        .to_string()
        .into_bytes()
    };
    put_all(
        host,
        &root.join("plain"),
        &[
            ("vicerpf-mod.json", manifest("plain", &[patch.as_str()])),
            (patch.as_str(), made.files[&patch].clone()),
            ("vcs/cars.txt", b"plain\tfast\n".to_vec()),
            ("vcs/scripts/plain.lua", b"-- a button\n".to_vec()),
        ],
    );
    let vcsadd =
        "packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/vehiclecontent.zmt.vcsadd";
    put_all(
        host,
        &root.join("added"),
        &[
            ("vicerpf-mod.json", manifest("added", &[vcsadd])),
            (vcsadd, br#"{"root_files": []}"#.to_vec()),
        ],
    );
    put_all(
        host,
        &root.join("bare"),
        &[
            ("stream/akane_mid.zft", resource(b"vcs mid")),
            ("data.rpf/data/nothing.zmt", b"no such entry".to_vec()),
            (
                "vcs/actions.txt",
                b"Site\turl\thttps://example.com\n".to_vec(),
            ),
        ],
    );
}

/// mod-loader-ext's mods folder: the loader, a mod with its `mod.json`, a whole archive of the game
/// folder and a loose file, and one turned off by its `.disabled` file.
pub(super) fn mod_loader_ext(host: &Memory, _game: &Path) {
    let mods = cars().join("mle").join("mods");
    host.put(&mods.join("mod_loader_ext.dll"), b"MZ stand-in");
    put_all(
        host,
        &mods.join("dualsense"),
        &[
            (
                "mod.json",
                br#"{"name": "dualsense-input", "version": "0.1.0", "requires": {"mod_loader_ext": ">=0.1.0"},
                    "files": ["rpf/data.rpf", "files/data/ttdb/ui/platform.ttpf"]}"#
                    .to_vec(),
            ),
            ("rpf/data.rpf", b"RPF9 a whole archive".to_vec()),
            ("files/data/ttdb/ui/platform.ttpf", b"a loose store".to_vec()),
        ],
    );
    put_all(
        host,
        &mods.join("off"),
        &[
            (".disabled", Vec::new()),
            ("files/common/data/version.txt", b"1".to_vec()),
        ],
    );
}

/// `CarsVIMod`'s showroom list: a car (a `.glb` and its settings), a 3D source.
pub(super) fn showroom(host: &Memory) {
    host.put(
        &cars().join("showroom").join("index.json"),
        r#"{"version": 1, "cars": [{"id": "datsun240k", "title": "Datsun 240K GT 1972",
            "file": "datsun_240k_gt_rims.glb", "license": "CC BY-SA 4.0",
            "made": {"car": "sentinelclassic2", "own": "1", "size": "100", "title": "datsun240k"}}]}"#,
    );
    host.put(
        &cars().join("showroom").join("datsun_240k_gt_rims.glb"),
        b"glTF",
    );
}
