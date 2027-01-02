use std::collections::BTreeMap;
use std::path::PathBuf;

use autoport_testkit::register::fragment;
use autoport_testkit::s21build::diff;
use autoport_testkit::valet_lamps::{LIGHT_SIZE, a, lamps, lights, presets};

use super::*;
use autoport_ir::files::{Files, Memory};
use autoport_ir::game;
use autoport_ir::hash::name_hash;
use autoport_ir::ir::lamps::ENTRY;
use autoport_ir::ir::s21car::Graft;
use autoport_ir::ir::{Renaming, RowSet, TableId};
use autoport_read::read::formats::s21;
use autoport_read::read::s21cars::{JSON, car_of, graft_files};
use autoport_testkit::fixture::{self, TestGame as _};
use autoport_write::write::s21build::{lists, register};
use autoport_write::write::s21cars::{
    Addons, Lamped, Like, addons, entry_name, handling_rows, lamp_files, loose_graft, own_lamps,
};
use autoport_write::write::valet_lamps::Presets;
use vicerpf_cars::write::read_loose;
use vicerpf_core::hash::joaat;
use vicerpf_core::rpf::Entry;

fn hex_of(name: &str) -> String {
    format!("{:016x}", name_hash(name))
}

/// The s21 car `bcps` in `dir`: a model like `fast_hi`, its vehicleinfo changed from `fast`'s,
/// `data/dials` replaced whole (`dials` the change), a register fragment.
pub(crate) fn write_car(host: &Memory, dir: &Path, dials: &[u8]) {
    let json = serde_json::json!({
        "name": "bcps",
        "grafts": [
            { "file": "levels.rpf", "archive": hex_of("levels/vehicles/fast"),
              "name": hex_of("bcps_hi"), "ty": fixture::MODEL, "like": hex_of("fast_hi"),
              "virt": 0, "needs": [hex_of("bcps_badge")], "path": "bcps_hi.zft" },
            { "file": "packs.rpf", "archive": hex_of("packs/base/data/vehicles/vehicle_metadata"),
              "name": hex_of("bcps/vehicleinfo"), "ty": fixture::TABLE,
              "like": hex_of("fast/vehicleinfo"), "path": "vehicleinfo.s21diff" },
            { "file": "data.rpf", "name": hex_of("data/dials"), "ty": fixture::TABLE,
              "from": hex_of("data/dials"), "path": "dials.s21diff" }
        ],
        "register": "bcps.s21reg",
        "parts": [],
        "patches": ["livery.s21patch"]
    });
    host.put(&dir.join(JSON), json.to_string());
    host.put(&dir.join("bcps_hi.zft"), [7u8; 32]);
    let info = diff(
        fixture::S21_INFO,
        0,
        &joaat("bcps/vehicleinfostr").to_le_bytes(),
    );
    host.put(&dir.join("vehicleinfo.s21diff"), info);
    host.put(&dir.join("dials.s21diff"), diff(fixture::DIALS, 0, dials));
    host.put(&dir.join("bcps.s21reg"), fragment(0x55).encode());
}

fn component(format: Format, path: PathBuf, label: &str) -> Component {
    let mut c = Component::new(format, path.clone(), label);
    c.built = Some(path);
    c
}

#[test]
fn a_car_s_new_entries_are_loose_files_by_name() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_addons").unwrap();
    let car_dir = dir.join("packs").join("bcps");
    write_car(&host, &car_dir, b"AB");
    let mut game = Game::fixture(&host, &dir);
    let c = component(Format::S21, car_dir, "bcps");
    let (car, src) = car_of(&host, &c).unwrap();
    let Addons {
        files,
        notes,
        requests,
    } = addons(
        &mut game,
        &car,
        graft_files(&car, &src, Over::Tables).unwrap(),
        Over::Tables,
    )
    .unwrap();
    // the texture its list would add, in a `.needs` sidecar instead
    assert_eq!(requests, [name_hash("bcps_badge")]);
    assert_eq!(
        files.keys().collect::<Vec<_>>(),
        ["bcps_hi.zft", "bcps_hi.zft.like", "bcps_vehicleinfo.zmt"]
    );
    // the fixture's donor is no stock model: named by its key
    assert_eq!(
        files["bcps_hi.zft.like"],
        format!("0x{}\n", hex_of("fast_hi")).into_bytes()
    );
    // the stock vehicleinfo with the change, its own sheet's key under its loose name
    let info = &files["bcps_vehicleinfo.zmt"];
    assert_eq!(&info[..4], &joaat("bcps_vehicleinfostr").to_le_bytes());
    assert_eq!(&info[4..], &fixture::S21_INFO[4..]);
    assert!(!notes.iter().any(|n| n.contains("S21PTCH1")));
    assert!(matches!(src.read("../x"), Err(read::Error::NotInCar(_))));
}

/// A loader's shared grafts replace stock entries by their names, made like themselves; a new
/// entry among them has no car to add it.
#[test]
fn shared_grafts_replace_stock_entries_by_name() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_grafts").unwrap();
    let shared = dir.join("packs").join("LNcarLoader").join("shared");
    let archive = hex_of("levels/vehicles/fast");
    let json = serde_json::json!({ "grafts": [
        { "file": "levels.rpf", "archive": archive, "name": hex_of("fast_hi"),
          "ty": fixture::MODEL, "like": null, "virt": 0, "needs": [hex_of("wheel_badge")],
          "path": "fast_hi.zft" },
        { "file": "levels.rpf", "archive": archive, "name": hex_of("new_hi"),
          "ty": fixture::MODEL, "like": hex_of("fast_hi"), "path": "new_hi.zft" }
    ]});
    host.put(&shared.join(s21::SHARED_JSON), json.to_string());
    host.put(&shared.join("fast_hi.zft"), [7u8; 32]);
    host.put(&shared.join("new_hi.zft"), [7u8; 32]);
    let mut game = Game::fixture(&host, &dir);
    let c = component(Format::S21Grafts, shared, "wheel");
    let (car, src) = car_of(&host, &c).unwrap();
    let Addons {
        files,
        notes,
        requests,
    } = addons(
        &mut game,
        &car,
        graft_files(&car, &src, Over::Loose).unwrap(),
        Over::Loose,
    )
    .unwrap();
    assert_eq!(files.keys().collect::<Vec<_>>(), ["fast_hi.zft"]);
    assert!(requests.contains(&name_hash("wheel_badge")));
    assert!(notes.iter().any(|n| n.starts_with("new_hi.zft: left out")));
}

#[test]
fn shared_tables_take_every_car_and_the_shared_lists_win() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_shared").unwrap();
    let car_dir = dir.join("packs").join("one").join("bcps");
    write_car(&host, &car_dir, b"AB");
    // another pack's newer lists for bcps
    let lists = dir.join("packs").join("two").join("bcps");
    host.put(&lists.join("dials.s21diff"), diff(fixture::DIALS, 0, b"ZZ"));
    let mut game = Game::fixture(&host, &dir);
    let kept = [
        component(Format::S21Shared, lists, "bcps (shared lists)"),
        component(Format::S21, car_dir, "bcps"),
    ];
    let kept: Vec<&Component> = kept.iter().collect();
    let mut log = Vec::new();
    let e = edits(&mut game, &kept, &mut log).unwrap();
    let i = carcopy::install(&mut game, &[], &[], e).unwrap();
    let reg = &i.tables["lights_and_vehicleinfo.zmt"];
    assert_eq!(register::count(reg).unwrap(), 3);
    let content = &i.tables["vehiclecontent.zmt"];
    assert_eq!(lists::names(content).unwrap(), ["fast", "bcps"]);
    let dials = &i.tables[&format!("0x{:016x}.zmt", name_hash("data/dials"))];
    assert_eq!(&dials[..2], b"ZZ");
    // by key only: no loose-mount path
    assert!(i.overrides.is_empty());
    assert_eq!(i.changed.len(), 3);
}

/// A whole graft into an archive with no types: an audio metadata file, staged by its path.
#[test]
fn an_untyped_audio_file_goes_by_its_path() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_untyped").unwrap();
    let car_dir = dir.join("packs").join("bcps");
    let json = serde_json::json!({
        "name": "bcps",
        "grafts": [ { "file": "audio.rpf", "name": hex_of(fixture::REL),
                      "from": hex_of(fixture::REL), "path": "game_common.s21diff" } ],
        "parts": []
    });
    host.put(&car_dir.join(JSON), json.to_string());
    let mut game = Game::fixture(&host, &dir);
    let stock = {
        let t = game.archives_mut();
        let (a, e) = t.find("audio.rpf", name_hash(fixture::REL)).unwrap();
        t.read_entry(a, &e).unwrap()
    };
    host.put(
        &car_dir.join("game_common.s21diff"),
        diff(&stock, u32::try_from(stock.len() - 2).unwrap(), b"CK"),
    );
    let kept = [component(Format::S21, car_dir, "bcps")];
    let mut log = Vec::new();
    let e = edits(&mut game, &kept.iter().collect::<Vec<_>>(), &mut log).unwrap();
    let i = carcopy::install(&mut game, &[], &[], e).unwrap();
    assert_eq!(
        i.overrides.keys().collect::<Vec<_>>(),
        [&format!("audio/{}", fixture::REL)]
    );
    assert!(i.left_out.is_empty(), "{:?}", i.left_out);
}

#[test]
fn a_resource_takes_its_donor_s_words_with_its_own_sizes() {
    let donor = Entry {
        name: 1,
        hash32: None,
        ty: Some(fixture::MODEL),
        offset: 0,
        stored: 0,
        size: 0,
        cipher: None,
        chunks: Vec::new(),
        chunk_fmt: 0,
        digest: None,
        virt: 0x100,
        rsc: Some([0x8000_0102, 0x0000_0402]),
    };
    let bytes = vec![0u8; 0x30];
    let loose = loose_graft(&donor, 0x10, &bytes).unwrap();
    assert_eq!(&loose[..4], b"RSC8");
    assert_eq!(loose[4], 0x22);
    assert_eq!(&loose[8..12], &0x8000_0012u32.to_le_bytes());
    assert_eq!(&loose[12..16], &0x0000_0022u32.to_le_bytes());
    assert_eq!(&loose[16..], &bytes[..]);
    assert!(loose_graft(&donor, 0x40, &bytes).is_err());
}

#[test]
fn a_new_entry_known_only_by_key_is_staged_by_its_key() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_by_key").unwrap();
    let car_dir = dir.join("packs").join("bcps");
    write_car(&host, &car_dir, b"AB");
    let json = car_dir.join(JSON);
    let mut v: serde_json::Value = serde_json::from_slice(&host.read(&json).unwrap()).unwrap();
    let mut wheel = v["grafts"][0].clone();
    wheel["name"] = "00000000DEADBEEF".into();
    wheel["needs"] = serde_json::json!([]);
    wheel["path"] = "wheel.zft".into();
    v["grafts"].as_array_mut().unwrap().push(wheel);
    host.put(&json, v.to_string());
    host.put(&car_dir.join("wheel.zft"), [7u8; 32]);
    let mut game = Game::fixture(&host, &dir);
    let c = component(Format::S21, car_dir, "bcps");
    let (car, src) = car_of(&host, &c).unwrap();
    let Addons { files, notes, .. } = addons(
        &mut game,
        &car,
        graft_files(&car, &src, Over::Tables).unwrap(),
        Over::Tables,
    )
    .unwrap();
    assert!(files.contains_key("0x00000000deadbeef.zft"));
    let by_key: Vec<_> = notes.iter().filter(|n| n.contains("by key")).collect();
    assert_eq!(by_key.len(), 1);
    assert!(by_key[0].starts_with("wheel.zft:"));
}

/// A ray-tracing tree that is its donor's as it is is left out (the game builds one for the
/// model); a tree of the car's own is staged.
#[test]
fn a_donor_s_ray_tracing_tree_is_left_out() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_trees").unwrap();
    fixture::add_trees(&host, &dir).unwrap();
    let car_dir = dir.join("packs").join("bcps");
    write_car(&host, &car_dir, b"AB");
    let json = car_dir.join(JSON);
    let mut v: serde_json::Value = serde_json::from_slice(&host.read(&json).unwrap()).unwrap();
    for (name, path) in [("bcps_hi", "rt_hi.s21diff"), ("bcps", "rt.s21diff")] {
        v["grafts"].as_array_mut().unwrap().push(serde_json::json!({
            "file": fixture::TREES, "archive": hex_of("levels/vehicles/fast_bvh"),
            "name": hex_of(name), "ty": fixture::TREE, "like": hex_of("fast_hi"),
            "virt": 0, "path": path
        }));
    }
    host.put(&json, v.to_string());
    let same = diff(fixture::FAST_TREE, 0, &fixture::FAST_TREE[..1]);
    host.put(&car_dir.join("rt_hi.s21diff"), same);
    host.put(
        &car_dir.join("rt.s21diff"),
        diff(fixture::FAST_TREE, 0, b"X"),
    );
    let mut game = Game::fixture(&host, &dir);
    let c = component(Format::S21, car_dir, "bcps");
    let (car, src) = car_of(&host, &c).unwrap();
    let Addons { files, notes, .. } = addons(
        &mut game,
        &car,
        graft_files(&car, &src, Over::Tables).unwrap(),
        Over::Tables,
    )
    .unwrap();
    assert!(!files.contains_key("bcps_hi.zbft"), "{:?}", files.keys());
    assert!(
        notes
            .iter()
            .any(|n| n.starts_with("rt_hi.s21diff: left out, its donor's ray-tracing tree")),
        "{notes:?}"
    );
    let own = &files["bcps.zbft"];
    assert_eq!(&own[..1], b"X");
    assert_eq!(&own[1..], &fixture::FAST_TREE[1..]);
}

#[test]
fn a_new_model_names_its_donor() {
    let key = name_hash("comet7_hi");
    assert_eq!(Like::of(key, "ZFT"), Some(Like::Named("comet7_hi".into())));
    assert_eq!(Like::of(key, "zdd").unwrap().text(), b"comet7_hi\n");
    assert_eq!(Like::of(0xdead, "zdr"), Some(Like::Keyed(0xdead)));
    assert_eq!(
        Like::of(0xdead, "zft").unwrap().text(),
        b"0x000000000000dead\n"
    );
    // a donor by key that vise-vfs may not look up, and no model
    assert_eq!(Like::of(0xdead, "zdd"), None);
    assert_eq!(Like::of(key, "zmt"), None);
}

#[test]
fn names_are_found_by_their_keys() {
    let g = |path: &str| Graft {
        file: String::new(),
        archive: None,
        name: String::new(),
        ty: None,
        like: None,
        path: path.to_owned(),
        from: None,
        from_archive: None,
        virt: 0,
        needs: Vec::new(),
    };
    assert_eq!(
        entry_name("bcps", &g("rt_x.s21diff"), name_hash("bcps_mid")).as_deref(),
        Some("bcps_mid")
    );
    assert_eq!(
        entry_name("bcps", &g("hullinfo.s21diff"), name_hash("bcps/hullinfo")).as_deref(),
        Some("bcps/hullinfo")
    );
    assert_eq!(entry_name("bcps", &g("x.zft"), 1), None);
}

#[test]
fn an_add_on_s_own_handling_row_appends_to_the_game_s_list() {
    let host = Memory::new();
    let mut game = Game::fixture(&host, &fixture::game(&host, "s21_handling_row").unwrap());
    let rows = handling_rows(
        &mut game,
        Renaming {
            donor: fixture::CAR,
            name: "ownrow",
        },
        &[],
    )
    .unwrap();
    assert_eq!(rows.table, TableId::Handling);
    assert!(
        matches!(rows.rows, RowSet::PsinAppend(ref f) if f.parts.len() + f.appended.len() + f.moved.len() > 0)
    );
}

/// The preset file of a car with lamps, and its lights rows pointed at it: synthetic presets
/// (`autoport_testkit::valet_lamps`), no game bytes.
#[test]
fn a_car_with_lamps_gets_a_preset_file_of_its_own() {
    let entry = Entry {
        name: ENTRY,
        hash32: None,
        ty: None,
        offset: 0,
        stored: 0,
        size: 0,
        cipher: None,
        chunks: Vec::new(),
        chunk_fmt: 0,
        digest: None,
        virt: 0,
        rsc: Some([0x8000_0002, 0x0000_0002]),
    };
    let lamped = Lamped {
        entry,
        presets: Presets::parse(presets(LIGHT_SIZE)).unwrap(),
    };
    let sheet = lights(0x40);
    let words = [u32::try_from(sheet.len()).unwrap() | 2, 0];
    let mut files = BTreeMap::new();
    files.insert(
        "golf_lights.zmt".to_owned(),
        game::with_loose_head(words, &sheet),
    );
    let set = lamps();
    let want = Request {
        car: "Golf",
        lamps: &set,
    };
    let lines = lamp_files(&lamped, want, &mut files);
    assert!(
        lines.last().unwrap().starts_with("2 lamp rows"),
        "{lines:?}"
    );
    let preset = &files["golf_valet_lamps.ztyp"];
    assert_eq!(&preset[..4], b"RSC8");
    assert_eq!((preset.len() - 16) % 0x1_0000, 0);
    let (_, body) = read_loose(&files["golf_lights.zmt"]).unwrap();
    assert_ne!(body, &sheet[..]);
    let own = name_hash("golf_valet_lamps").to_le_bytes();
    assert!(body.windows(8).any(|w| w == own));
    assert!(body.windows(8).any(|w| w == a().to_le_bytes()));
    files.remove("golf_lights.zmt");
    let lines = lamp_files(&lamped, want, &mut files);
    assert_eq!(
        lines,
        ["left out; the car has no golf_lights.zmt of its own"]
    );
}

/// A game without the presets file: the car's lamps are left out, with why, once read.
#[test]
fn lamps_are_left_out_without_the_game_s_presets() {
    let host = Memory::new();
    let dir = fixture::s21_game(&host, "s21_no_presets").unwrap();
    let mut game = Game::fixture(&host, &dir);
    let mut presets = None;
    let set = lamps();
    let want = Request {
        car: "golf",
        lamps: &set,
    };
    let mut made = Addons::default();
    own_lamps(&mut game, &mut presets, want, &mut made);
    assert!(
        made.notes[0]
            .starts_with("valet_lights.txt: left out; the game's light presets (levels.rpf): "),
        "{:?}",
        made.notes
    );
    assert!(matches!(presets, Some(Err(_))));
}
