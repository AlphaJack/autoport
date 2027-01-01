use super::*;
use crate::files::Memory;
use crate::ir::{Format, Named};
use crate::model::{Component, Pack, Support};
use crate::plan::assets::cars;
use crate::plan::plan;

/// Whole files staged by their place, the first car's kept; parts and zip entries left out.
#[test]
fn cars_whole_files_staged_once() {
    let file = |name: &str, path: &str, offset: u64| Named {
        name: name.into(),
        asset: Asset::File {
            path: path.into(),
            offset,
            len: 1,
        },
    };
    let c = Component::new(Format::ViseStream, "p".into(), "P");
    let mut high = Car::of(&c).remove(0);
    high.assets = vec![file("stream/a/x.zft", "high", 0)];
    let mut low = high.clone();
    low.assets = vec![
        file("stream/a/x.zft", "low", 0),
        file("stream/a/part.zft", "low", 1),
        Named {
            name: "stream/a/zip.zft".into(),
            asset: Asset::Zip {
                zip: "p.zip".into(),
                entry: "zip.zft".into(),
            },
        },
        file("stream/a/y.zft", "low", 0),
    ];
    let staged = stage(&[high, low]);
    let got: Vec<(&str, &Path)> = staged
        .iter()
        .map(|s| (s.rel.as_str(), s.src.as_path()))
        .collect();
    assert_eq!(
        got,
        [
            ("stream/a/x.zft", Path::new("high")),
            ("stream/a/y.zft", Path::new("low"))
        ]
    );
}

#[test]
fn knows_the_supported_vise() {
    assert_eq!(vise_supported("1.2.6"), Some(true));
    assert_eq!(vise_supported("1.2.6-pengvin.1"), Some(true));
    assert_eq!(vise_supported("1.2.6-pengvin.1+build.7"), Some(true));
    assert_eq!(vise_supported("1.2.7-pengvin.2"), Some(true));
    assert_eq!(vise_supported("1.10.0"), Some(true));
    assert_eq!(vise_supported("1.2.5"), Some(false));
    assert_eq!(vise_supported("1.2.5-pengvin.4"), Some(false));
    assert_eq!(vise_supported("1.2.4"), Some(false));
    assert_eq!(vise_supported("1.2.4-pengvin.1"), Some(false));
    assert_eq!(vise_supported("1.2.2"), Some(false));
    assert_eq!(vise_supported("dev"), None);
    assert_eq!(vise_supported("1.2"), None);
}

#[test]
fn writes_swaps_and_removes() {
    let host = Memory::new();
    let car = Path::new("cars").join("celta");
    let stream = car.join("mods").join("stream");
    host.put(&stream.join("celta.zft"), b"m".as_slice());
    host.put(&stream.join("addon").join("new.zft"), b"n".as_slice());
    let mut pack = crate::read::scan::scan(&host, "celta.zip", &car);
    // A replace-only stream folder is ready; this one also adds, so make it ready by hand.
    for c in &mut pack.components {
        c.support = Support::Ready;
    }
    let packs = vec![pack];
    let files = stage(&cars(&host, &packs, &plan(&packs)));
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.rel.starts_with("stream/celta_zip_")));
    assert!(files.iter().any(|f| f.rel.ends_with("/addon/new.zft")));

    let packages = Path::new("vise").join("packages");
    host.put_dir(&packages.join("someone_else"));
    let w = write(&host, &packages, &files, None, None).unwrap();
    assert_eq!((w.linked, w.copied, w.link_error), (files.len(), 0, None));
    let root = packages.join(ID);
    let json: serde_json::Value =
        serde_json::from_slice(&host.get(&root.join("vise.mod.json")).unwrap()).unwrap();
    assert_eq!(json["schema"], "vise.mod.v1");
    assert_eq!(json["id"], ID);
    assert_eq!(host.get(&root.join(&files[0].rel)).unwrap().len(), 1);
    // every file is a link to the pack's own file
    let p = package(&host, Path::new("elsewhere"), &files, None, None);
    assert!(
        p.changes
            .ops
            .iter()
            .any(|op| matches!(op, Op::Link { from, .. } if *from == files[0].src))
    );

    // Nothing changed: nothing written. A file gone from the package: rebuilt.
    assert!(
        write(&host, &packages, &files, None, None)
            .unwrap()
            .unchanged
    );
    // a script: the package's entry and its module, and a change
    let luau = Luau {
        entry: "--".into(),
        modules: vec![(crate::write::runtime::PATH.into(), "-- module".into())],
    };
    assert!(
        !write(&host, &packages, &files, None, Some(&luau))
            .unwrap()
            .unchanged
    );
    assert_eq!(
        host.get(&root.join(crate::write::runtime::PATH)).unwrap(),
        b"-- module"
    );
    let json: serde_json::Value =
        serde_json::from_slice(&host.get(&root.join("vise.mod.json")).unwrap()).unwrap();
    assert_eq!(json["entry"], spawn_menu::ENTRY);
    assert_eq!(host.get(&root.join(spawn_menu::ENTRY)).unwrap(), b"--");
    host.apply(&Changes {
        ops: vec![Op::Remove(root.join(&files[0].rel))],
        undo: Vec::new(),
    })
    .unwrap();
    let w = write(&host, &packages, &files, None, None).unwrap();
    assert!(!w.unchanged && host.is_file(&root.join(&files[0].rel)));

    write(&host, &packages, &files[..1], None, None).unwrap();
    assert!(!host.exists(&root.join(&files[1].rel)) || files[0].rel == files[1].rel);
    write(&host, &packages, &[], None, None).unwrap();
    assert!(!host.exists(&root));
    assert!(host.is_dir(&packages.join("someone_else")));
}

#[test]
fn rebuilt_resources_staged() {
    let host = Memory::new();
    let dir = Path::new("r34");
    let built = dir.join("rebuilt");
    host.put(&built.join("elegy_hi.zft"), b"m".as_slice());
    host.put(&built.join(".inputs"), b"i".as_slice());
    let mut c = Component::new(Format::PatchesTxt, dir.join("patches.txt"), "r34");
    c.replaces.push("elegy".into());
    c.support = Support::Planned("needs the game");
    let mut packs = vec![Pack {
        id: "r34.zip".into(),
        root: dir.to_path_buf(),
        components: vec![c],
        skipped: Vec::new(),
        errors: Vec::new(),
    }];
    assert_eq!(stage(&cars(&host, &packs, &plan(&packs))), []);
    packs[0].components[0].support = Support::Ready;
    packs[0].components[0].built = Some(built);
    let files = stage(&cars(&host, &packs, &plan(&packs)));
    assert_eq!(files.len(), 1);
    assert!(files[0].rel.starts_with("stream/") && files[0].rel.ends_with("/elegy_hi.zft"));
}

/// A Czft folder's models and the other game files its loader serves by name (the Impala 1967's
/// class sheet), not its add-ons' `new/` folder nor other files.
#[test]
fn carloader_models_and_game_files() {
    let host = Memory::new();
    let car = Path::new("cars").join("comet");
    let loader = car.join("mods").join("carloader");
    host.put(&loader.join("comet7_hi.zft"), b"m".as_slice());
    host.put(&loader.join("vehicles_cars_muscle.zmt"), b"t".as_slice());
    host.put(&loader.join("readme.txt"), b"r".as_slice());
    host.put(
        &loader.join("with-vehicles_cars_muscle.zmt"),
        b"w".as_slice(),
    );
    host.put(
        &loader.join("new").join("mine").join("mine.zft"),
        b"n".as_slice(),
    );
    host.put(&loader.join("new").join("merged.zmt"), b"n".as_slice());
    let packs = vec![crate::read::scan::scan(&host, "comet.zip", &car)];
    let c = packs[0]
        .components
        .iter()
        .find(|c| c.format == Format::CzftReplace)
        .unwrap();
    assert_eq!(
        (c.replaces.as_slice(), &c.support),
        (["comet7".to_owned()].as_slice(), &Support::Ready)
    );
    assert!(
        c.notes
            .iter()
            .any(|n| n.contains("1 other game file(s)") && n.contains("vehicles_cars_muscle.zmt")),
        "{:?}",
        c.notes
    );
    let files = stage(&cars(&host, &packs, &plan(&packs)));
    let rels: Vec<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    assert_eq!(rels.len(), 2, "{rels:?}");
    assert!(rels.iter().any(|r| r.ends_with("/comet7_hi.zft")));
    assert!(
        rels.iter()
            .any(|r| r.starts_with("stream/") && r.ends_with("/vehicles_cars_muscle.zmt"))
    );

    // a class sheet alone still goes in, as Czft serves it
    let sheet = Path::new("cars").join("sheet");
    let only = sheet.join("mods").join("carloader");
    host.put(&only.join("vehicles_cars_muscle.zmt"), b"t".as_slice());
    let packs = vec![crate::read::scan::scan(&host, "sheet.zip", &sheet)];
    let files = stage(&cars(&host, &packs, &plan(&packs)));
    assert_eq!(files.len(), 1);
    assert!(files[0].rel.ends_with("/vehicles_cars_muscle.zmt"));

    host.put(&loader.join("comet7.ctex"), b"t".as_slice());
    let packs = vec![crate::read::scan::scan(&host, "comet.zip", &car)];
    assert_eq!(stage(&cars(&host, &packs, &plan(&packs))), []);
}

#[test]
fn addon_sets_declared() {
    let host = Memory::new();
    let addon = Path::new("src").join("addon");
    let files: Vec<Staged> = [
        "mycar.zft",
        "mycar_hi.zft",
        "mycar_mid.zft",
        "mycar_vehicleinfostr.zmt",
    ]
    .iter()
    .map(|n| {
        host.put(&addon.join(n), n.as_bytes());
        Staged {
            src: addon.join(n),
            rel: format!("stream/p_1/addon/{n}"),
        }
    })
    .collect();
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, None, None).unwrap();
    assert_eq!(w.linked, 8);
    let root = packages.join(ID);
    assert_eq!(
        host.get(
            &root
                .join("overrides")
                .join("common")
                .join("sdk_addons")
                .join("mycar_hi.zft")
        )
        .unwrap(),
        b"mycar_hi.zft"
    );
    let patch = host
        .read_string(&root.join(crate::vise::changeset::PATCH))
        .unwrap();
    assert!(patch.contains("common:/sdk_addons/mycar_mid.zft"));
}

#[test]
fn addon_catalogue_staged() {
    let host = Memory::new();
    let addon = Path::new("src").join("addon");
    let mut files = Vec::new();
    for stem in ["mycar", "lonely"] {
        for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
            let n = format!("{stem}{s}");
            host.put(&addon.join(&n), n.as_bytes());
            files.push(Staged {
                src: addon.join(&n),
                rel: format!("stream/p_1/addon/{n}"),
            });
        }
    }
    // s21's table at the same path: the catalogue takes its place, and its source stays
    let s21 = Path::new("src").join("s21_table");
    host.put(&s21, b"s21".as_slice());
    files.push(Staged {
        src: s21.clone(),
        rel: CATALOGUE.to_owned(),
    });
    let stock = crate::write::catalogue::Stock::synthetic(&[("mycar", "donor1")]);
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, Some(&stock), None).unwrap();
    assert_eq!(host.get(&s21).unwrap(), b"s21");
    assert_eq!(w.addons, ["mycar"]);
    assert!(
        w.refused.iter().any(|r| r.starts_with("lonely:")),
        "{:?}",
        w.refused
    );
    let root = packages.join(ID);
    let table = host.get(&root.join(CATALOGUE)).unwrap();
    assert_eq!(&table[..4], b"RSC8");
    assert!(
        crate::write::catalogue::vehicle(&table[16..], "mycar")
            .unwrap()
            .registered
    );
    let patch = host
        .read_string(&root.join(crate::vise::changeset::PATCH))
        .unwrap();
    assert!(patch.contains("common:/sdk_addons/mycar.zft") && !patch.contains("lonely"));
    let lonely = root
        .join("overrides")
        .join("common")
        .join("sdk_addons")
        .join("lonely.zft");
    assert!(!host.exists(&lonely));
    let staged = root.join("stream").join("p_1").join("addon");
    assert!(!host.exists(&staged.join("lonely.zft")));
    assert!(host.exists(&staged.join("mycar.zft")));
    assert!(
        write(&host, packages, &files, Some(&stock), None)
            .unwrap()
            .unchanged
    );
}

/// Without s21's table staged whole, an add-on's catalogue rows go in the register fragment
/// vise-vfs merges, after the cars' one, and the manifest names it.
/// A loose resource (`RSC8`) of `decoded`, all virtual, as vicerpf reads one.
fn loose_of(mut decoded: Vec<u8>) -> Vec<u8> {
    decoded.resize(decoded.len().next_multiple_of(16), 0);
    let virt = u32::try_from(decoded.len()).unwrap();
    let mut out = b"RSC8\x01\0\0\0".to_vec();
    out.extend(virt.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend(decoded);
    out
}

/// An add-on set in `stream/p_1/addon/` and, beside it, the whole vehicle catalogue `catalogue`
/// its pack ships.
fn pack_with_catalogue(host: &Memory, catalogue: &[u8]) -> Vec<Staged> {
    let src = Path::new("src");
    let mut files = Vec::new();
    for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
        let n = format!("mycar{s}");
        host.put(&src.join(&n), n.as_bytes());
        files.push(Staged {
            src: src.join(&n),
            rel: format!("stream/p_1/addon/{n}"),
        });
    }
    host.put(&src.join(vise::REGISTER_FILE), catalogue);
    files.push(Staged {
        src: src.join(vise::REGISTER_FILE),
        rel: format!("stream/p_1/{}", vise::REGISTER_FILE),
    });
    files
}

/// The whole catalogue a pack ships (the V Cars packs'): the records it adds go in the register
/// fragment, its add-ons go in with no donor, and it is not staged whole.
#[test]
fn a_pack_s_catalogue_gives_its_add_ons_their_rows() {
    use crate::write::s21build::register::{combine, merge, tests as made_up};
    let host = Memory::new();
    let piece = made_up::fragment(0x33);
    let stock = made_up::synthetic();
    let pack = merge(&stock, std::slice::from_ref(&piece)).unwrap();
    let files = pack_with_catalogue(&host, &loose_of(pack));
    let mut game = crate::write::catalogue::Stock::synthetic(&[]);
    game.decoded = stock;
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, Some(&game), None).unwrap();
    assert_eq!(w.addons, ["mycar"]);
    assert_eq!(w.refused, Vec::<String>::new());
    let at = format!("stream/p_1/{}", vise::REGISTER_FILE);
    assert_eq!(w.catalogues, [format!("{at}: 1 records of its own")]);
    let root = packages.join(ID);
    assert!(!host.exists(&root.join("stream").join("p_1").join(vise::REGISTER_FILE)));
    assert!(
        host.exists(
            &root
                .join("stream")
                .join("p_1")
                .join("addon")
                .join("mycar.zft")
        )
    );
    let tables = root.join("tables");
    let fragment = host.get(&tables.join("register.s21reg")).unwrap();
    assert_eq!(fragment, combine(&[piece]).unwrap().encode());
    let manifest: serde_json::Value =
        serde_json::from_slice(&host.get(&tables.join("tables.json")).unwrap()).unwrap();
    assert_eq!(manifest["register"], "register.s21reg");
}

/// A pack's catalogue that changes the game's records (the Golf R Mk7.5's), with a register
/// fragment staged for vise-vfs, whose merged register would replace it: the register is built
/// over it with the fragments and staged in its place; the fragment and the manifest's
/// `register` are taken out.
#[test]
fn the_register_is_built_over_a_pack_s_catalogue_that_changes_the_game_s() {
    use crate::write::s21build::register::{merge, tests as made_up};
    let host = Memory::new();
    let src = Path::new("src");
    let base = src.join(vise::REGISTER_FILE);
    host.put(&base, loose_of(made_up::synthetic()));
    let at = format!("stream/p_1/{}", vise::REGISTER_FILE);
    let mut files = vec![Staged {
        src: base.clone(),
        rel: at.clone(),
    }];
    let cars = made_up::fragment(0x44);
    let manifest =
        br#"{"schema":"vise.table_merge.v1","register":"register.s21reg","vehicles":["s21car"]}"#
            .to_vec();
    for (name, bytes) in [
        ("register.s21reg", cars.encode()),
        ("tables.json", manifest),
    ] {
        host.put(&src.join(name), bytes);
        files.push(Staged {
            src: src.join(name),
            rel: format!("tables/{name}"),
        });
    }
    let changing = |piece| Changing {
        file: files[0].clone(),
        piece,
    };
    let mut own = OwnRows::default();
    let added = made_up::fragment(0x33);
    let both = Registers {
        staged: Some(&cars),
        fragments: vec![added.clone()],
    };
    let writes = over_changed(&host, &files, changing(None), both, &mut own).unwrap();
    let merged = merge(&made_up::synthetic(), &[cars.clone(), added]).unwrap();
    assert_eq!(writes[0].0, at);
    assert_eq!(&writes[0].1[16..], &merged[..]);
    assert_eq!(writes[1].0, "tables/tables.json");
    let json: serde_json::Value = serde_json::from_slice(&writes[1].1).unwrap();
    assert_eq!(json.get("register"), None);
    assert_eq!(json["vehicles"], serde_json::json!(["s21car"]));
    assert_eq!(own.taken, ["tables/register.s21reg"]);
    // nothing to merge: nothing written, the pack's catalogue loads as it is
    let mut own = OwnRows::default();
    let nothing = Registers {
        staged: None,
        fragments: Vec::new(),
    };
    let none = over_changed(&host, &files[..1], changing(None), nothing, &mut own).unwrap();
    assert_eq!(none, Writes::new());
    // no register: it stays whole, and its own records go to vise-vfs with the fragments
    host.put(&base, b"not a resource".as_slice());
    let mut own = OwnRows::default();
    let piece = Some(made_up::fragment(0x55));
    let staged = Registers {
        staged: Some(&cars),
        fragments: Vec::new(),
    };
    let writes = over_changed(&host, &files, changing(piece), staged, &mut own).unwrap();
    let rels: Vec<&str> = writes.iter().map(|(r, _)| r.as_str()).collect();
    assert_eq!(rels, ["tables/register.s21reg", "tables/tables.json"]);
    assert_eq!(own.taken, Vec::<String>::new());
    assert!(own.log[0].starts_with(&format!("{at}: vise-vfs's merged register replaces it;")));
}

/// A catalogue a pack ships that does not read stays whole; its add-ons, with no donor, stay out.
#[test]
fn a_pack_s_catalogue_that_does_not_read_stays_whole() {
    let host = Memory::new();
    let files = pack_with_catalogue(&host, b"not a resource");
    let game = crate::write::catalogue::Stock::synthetic(&[]);
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, Some(&game), None).unwrap();
    assert_eq!(w.addons, Vec::<String>::new());
    let at = format!("stream/p_1/{}", vise::REGISTER_FILE);
    assert!(
        w.catalogues
            .iter()
            .any(|l| l.starts_with(&format!("{at}: staged whole; "))),
        "{:?}",
        w.catalogues
    );
    let root = packages.join(ID);
    assert!(host.exists(&root.join("stream").join("p_1").join(vise::REGISTER_FILE)));
    assert!(
        !host.exists(
            &root
                .join("stream")
                .join("p_1")
                .join("addon")
                .join("mycar.zft")
        )
    );
}

#[test]
fn addon_rows_go_in_the_register_fragment() {
    let host = Memory::new();
    let src = Path::new("src");
    let mut files = Vec::new();
    for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
        let n = format!("mycar{s}");
        host.put(&src.join(&n), n.as_bytes());
        files.push(Staged {
            src: src.join(&n),
            rel: format!("stream/p_1/addon/{n}"),
        });
    }
    // the cars' fragment (no blocks) and the manifest, as the shared tables stage them
    let cars = Fragment::default().encode();
    let manifest = br#"{"schema":"vise.table_merge.v1","vehicles":["s21car"]}"#.to_vec();
    for (name, bytes) in [("register.s21reg", cars), ("tables.json", manifest)] {
        host.put(&src.join(name), bytes);
        files.push(Staged {
            src: src.join(name),
            rel: format!("tables/{name}"),
        });
    }
    let mut stock = crate::write::catalogue::Stock::synthetic(&[("mycar", "donor1")]);
    stock.staged = Some(Fragment::default());
    // a value a clone does not take: the rows go in the fragment
    stock.sets.insert(
        "mycar".into(),
        vec![crate::ir::catalogue::Set {
            rows: crate::ir::catalogue::Rows::Model,
            field: "layout".into(),
            value: crate::ir::catalogue::Value::SameAs("other".into()),
        }],
    );
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, Some(&stock), None).unwrap();
    assert_eq!(w.addons, ["mycar"]);
    assert!(
        w.catalogues
            .iter()
            .any(|l| l.starts_with("mycar: catalogue rows in the register fragment")),
        "{:?}",
        w.catalogues
    );
    let root = packages.join(ID);
    assert!(!host.exists(&root.join(CATALOGUE)));
    let tables = root.join("tables");
    let fragment = host.get(&tables.join("register.s21reg")).unwrap();
    assert!(fragment.starts_with(b"S21REG01") && fragment.len() > 24);
    let manifest: serde_json::Value =
        serde_json::from_slice(&host.get(&tables.join("tables.json")).unwrap()).unwrap();
    assert_eq!(manifest["register"], "register.s21reg");
    assert_eq!(manifest["vehicles"], serde_json::json!(["s21car"]));
    assert_eq!(manifest.get("clone"), None);
    // the staged sources stay as they were
    assert_eq!(host.get(&src.join("register.s21reg")).unwrap().len(), 24);
    let patch = host
        .read_string(&root.join(crate::vise::changeset::PATCH))
        .unwrap();
    assert!(patch.contains("common:/sdk_addons/mycar.zft"));
}

/// An add-on cloned as the fragment would have it is a `clone` row of the manifest, after the
/// cars' fragment, which stays as it is; with no fragment of the cars the manifest names none.
#[test]
fn addon_rows_are_clone_rows() {
    let host = Memory::new();
    let src = Path::new("src");
    let mut files = Vec::new();
    for s in [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"] {
        let n = format!("mycar{s}");
        host.put(&src.join(&n), n.as_bytes());
        files.push(Staged {
            src: src.join(&n),
            rel: format!("stream/p_1/addon/{n}"),
        });
    }
    let mut stock = crate::write::catalogue::Stock::synthetic(&[("mycar", "donor1")]);
    stock.sets.insert(
        "mycar".into(),
        vec![crate::ir::catalogue::Set {
            rows: crate::ir::catalogue::Rows::Model,
            field: "vehicleClass".into(),
            value: crate::ir::catalogue::Value::Enum("VC_SPORT".into()),
        }],
    );
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, Some(&stock), None).unwrap();
    assert_eq!(w.addons, ["mycar"]);
    assert_eq!(
        w.catalogues,
        [
            "mycar: catalogue rows cloned from donor1 by vise-vfs at its start (`clone` of tables/tables.json)"
        ]
    );
    let tables = packages.join(ID).join("tables");
    assert!(!host.exists(&tables.join("register.s21reg")));
    let manifest: serde_json::Value =
        serde_json::from_slice(&host.get(&tables.join("tables.json")).unwrap()).unwrap();
    assert_eq!(manifest.get("register"), None);
    let clone = serde_json::json!([{
        "table": "register", "from": "donor1", "as": "mycar",
        "set": { "vehicleClass": "VC_SPORT" }, "sheets": ["vehicleinfostr"]
    }]);
    assert_eq!(manifest["clone"], clone);

    // the cars' fragment and manifest staged: both kept, the clone after the fragment
    let cars = Fragment::default().encode();
    let staged =
        br#"{"schema":"vise.table_merge.v1","vehicles":["s21car"],"register":"register.s21reg"}"#;
    for (name, bytes) in [
        ("register.s21reg", cars.clone()),
        ("tables.json", staged.to_vec()),
    ] {
        host.put(&src.join(name), bytes);
        files.push(Staged {
            src: src.join(name),
            rel: format!("tables/{name}"),
        });
    }
    stock.staged = Some(Fragment::default());
    write(&host, packages, &files, Some(&stock), None).unwrap();
    let fragment = host.get(&tables.join("register.s21reg")).unwrap();
    assert!(fragment.starts_with(b"S21REG01") && fragment.len() == cars.len());
    let manifest: serde_json::Value =
        serde_json::from_slice(&host.get(&tables.join("tables.json")).unwrap()).unwrap();
    assert_eq!(manifest["register"], "register.s21reg");
    assert_eq!(manifest["vehicles"], serde_json::json!(["s21car"]));
    assert_eq!(manifest["clone"], clone);
    assert!(
        write(&host, packages, &files, Some(&stock), None)
            .unwrap()
            .unchanged
    );
}

#[test]
fn made_files_staged_from_the_cache() {
    let host = Memory::new();
    let dir = Path::new("cache").join("made");
    host.put(&dir.join("stale"), b"x".as_slice());
    let files = BTreeMap::from([
        ("ranges/ranges.json".to_owned(), b"{}".to_vec()),
        ("stream/p_1/car.zft.needs".to_owned(), b"0a\n".to_vec()),
    ]);
    let (changes, staged) = made(&host, &files, &dir);
    assert!(changes.ops.contains(&Op::Remove(dir.join("stale"))));
    host.apply(&changes).unwrap();
    assert_eq!(staged.len(), 2);
    assert!(
        staged
            .iter()
            .all(|s| host.get(&s.src) == files.get(&s.rel).cloned())
    );
    // the same files again: nothing to write
    assert!(made(&host, &files, &dir).0.is_empty());
    // none: every file goes
    let (changes, staged) = made(&host, &BTreeMap::new(), &dir);
    assert!(staged.is_empty() && changes.ops.len() == 2);
}

#[test]
fn needs_beside_each_model_of_the_pack() {
    let host = Memory::new();
    let car = Path::new("cars").join("comet");
    let loader = car.join("mods").join("carloader");
    host.put(&loader.join("comet7_hi.zft"), b"m".as_slice());
    let mut packs = vec![crate::read::scan::scan(&host, "comet.zip", &car)];
    for c in &mut packs[0].components {
        c.requests = vec![0x24f9, 0x24f9, 1];
    }
    let p = plan(&packs);
    let files = stage(&cars(&host, &packs, &p));
    let got = needs(&cars(&host, &packs, &p), &files);
    assert_eq!(got.len(), 1);
    let (rel, text) = got.iter().next().unwrap();
    assert!(rel.ends_with("/comet7_hi.zft.needs"));
    assert_eq!(text, b"00000000000024f9\n0000000000000001\n");
}

#[test]
fn a_failed_swap_keeps_the_old_package() {
    let host = Memory::new();
    let packages = Path::new("packages");
    host.put(&Path::new("src").join("m.zft"), b"m".as_slice());
    let files = [Staged {
        src: Path::new("src").join("m.zft"),
        rel: "stream/p_1/m.zft".into(),
    }];
    write(&host, packages, &files, None, None).unwrap();
    let gone = [Staged {
        src: Path::new("src").join("gone.zft"),
        rel: "stream/p_1/gone.zft".into(),
    }];
    assert!(write(&host, packages, &gone, None, None).is_err());
    assert!(host.is_file(&packages.join(ID).join(&files[0].rel)));
    assert_eq!(host.list(packages).unwrap(), [packages.join(ID)]);
}

fn staged(rel: &str) -> Staged {
    Staged {
        src: rel.into(),
        rel: rel.into(),
    }
}

#[test]
fn fits_vise_caps_in_priority_order() {
    let caps = Caps {
        files: RESERVE_FILES + 4,
        bytes: 100,
        entries: 1000,
    };
    let files = [
        staged("stream/a_1/x.zmt"),
        staged("stream/a_1/y.zmt"),
        staged("stream/b_2/x.zmt"),
        staged("stream/b_2/y.zmt"),
        staged("stream/b_2/z.zmt"),
        staged("overrides/common/z.zmt"),
    ];
    let (kept, out) = fit(&files, caps, 0, |_| 10);
    // b's three files would pass four: left out whole; the lower priority file still fits
    assert_eq!(
        kept.iter().map(|f| f.rel.as_str()).collect::<Vec<_>>(),
        [
            "stream/a_1/x.zmt",
            "stream/a_1/y.zmt",
            "overrides/common/z.zmt"
        ]
    );
    assert_eq!(
        out,
        [LeftOut {
            at: "stream/b_2".into(),
            files: 3,
            bytes: 30
        }]
    );
    assert!(out[0].to_string().contains("4096 files, 2 GiB"));
    // bytes: 2 GiB exactly fits (VISE refuses only past it), with the reserve counted
    let (kept, out) = fit(&files[..1], VISE_CAPS, 1, |_| VISE_CAPS.bytes - 1);
    assert_eq!((kept.len(), out.len()), (1, 0));
    let (kept, out) = fit(&files[..1], VISE_CAPS, 2, |_| VISE_CAPS.bytes - 1);
    assert_eq!((kept.len(), out.len()), (0, 1));
    // an add-on part counts twice (its link under overrides/), folders count as entries
    let addon = [staged("stream/c_3/addon/car.zft")];
    let tight = Caps {
        files: RESERVE_FILES + 1,
        ..caps
    };
    assert_eq!(fit(&addon, tight, 0, |_| 1).1.len(), 1);
    let entries = Caps {
        entries: RESERVE_ENTRIES + 3,
        ..caps
    };
    assert_eq!(fit(&files[..1], entries, 0, |_| 1).1.len(), 0);
    assert_eq!(fit(&files[..2], entries, 0, |_| 1).1.len(), 1);
    // ranges/ is kept or left out whole
    let ranges = [staged("ranges/ranges.json"), staged("ranges/a.bin")];
    let (kept, out) = fit(&ranges, caps, 0, |_| 10);
    assert_eq!((kept.len(), out.len()), (2, 0));
    let (kept, out) = fit(&ranges, caps, 0, |_| 60);
    assert_eq!((kept.len(), out[0].at.as_str()), (0, "ranges"));
    // and so is tables/
    let tables = [staged("tables/tables.json"), staged("tables/parts/a.bin")];
    let (kept, out) = fit(&tables, caps, 0, |_| 60);
    assert_eq!((kept.len(), out[0].at.as_str()), (0, "tables"));
}

#[test]
fn disabled_package_untouched() {
    let host = Memory::new();
    let packages = Path::new("packages");
    host.put_dir(&packages.join(DISABLED).join(ID));
    host.put(Path::new("m.zft"), b"m".as_slice());
    let files = [Staged {
        src: "m.zft".into(),
        rel: "stream/p_1/m.zft".into(),
    }];
    assert!(write(&host, packages, &files, None, None).unwrap().disabled);
    assert!(!host.exists(&packages.join(ID)));
}

#[test]
fn what_does_not_fit_goes_in_the_next_package() {
    let host = Memory::new();
    let packages = Path::new("packages");
    let files: Vec<Staged> = [
        "stream/a_1/x.zmt",
        "stream/a_1/y.zmt",
        "stream/b_2/x.zmt",
        "stream/b_2/y.zmt",
        "stream/c_3/z.zmt",
    ]
    .map(staged)
    .to_vec();
    for f in &files {
        host.put(&f.src, b"m".as_slice());
    }
    let caps = Caps {
        files: RESERVE_FILES + 3,
        bytes: VISE_CAPS.bytes,
        entries: 1000,
    };
    let write_within = |files: &[Staged]| {
        let p = packaged(&host, packages, files, None, None, caps);
        host.apply(&p.changes).unwrap();
        p.written
    };
    // b's two files would pass three in the first: in the second, the files after them still in
    // the first
    let w = write_within(&files);
    assert_eq!((w.packages, w.left_out.len()), (2, 0));
    let second = packages.join(id_of(1));
    for (dir, rel) in [
        (packages.join(ID), "stream/a_1/x.zmt"),
        (packages.join(ID), "stream/c_3/z.zmt"),
        (second.clone(), "stream/b_2/y.zmt"),
    ] {
        assert!(host.is_file(&dir.join(rel)), "{rel}");
    }
    let json: serde_json::Value =
        serde_json::from_slice(&host.get(&second.join("vise.mod.json")).unwrap()).unwrap();
    assert_eq!(
        (json["id"].as_str(), json["name"].as_str()),
        (Some("autoport-2"), Some("Autoport 2"))
    );
    assert!(spread(w.packages).contains("autoport to autoport-2"));
    assert!(write_within(&files).unchanged);
    // all in one again: the second is removed
    let w = write_within(&files[..2]);
    assert_eq!((w.packages, host.exists(&second)), (1, false));
    assert_eq!(spread(w.packages), "");
}

/// A pack of add-on cars spreads car by car: each car's files (models, tables, `.zbft`, `.needs`
/// and `.like`) stay together, and the cars that do not fit go to the next package.
#[test]
fn a_pack_of_add_ons_splits_car_by_car() {
    let car = |stem: &str| {
        [
            ".zft",
            "_hi.zft",
            "_mid.zft",
            "_vehicleinfostr.zmt",
            ".zbft",
            ".zft.needs",
            "_hi.zft.like",
        ]
        .map(|s| staged(&format!("stream/v_1/addon/{stem}{s}")))
    };
    let files: Vec<Staged> = car("aaa").into_iter().chain(car("bbb")).collect();
    assert_eq!(unit(&files[5].rel), "stream/v_1/addon/aaa");
    assert_eq!(unit(&files[6].rel), "stream/v_1/addon/aaa");
    assert_eq!(unit(&files[7].rel), "stream/v_1/addon/bbb");
    assert_eq!(unit("stream/v_1/lights_and_vehicleinfo.zmt"), "stream/v_1");
    // room for one car's files, their second links counted
    let caps = Caps {
        files: RESERVE_FILES + 12,
        bytes: VISE_CAPS.bytes,
        entries: 1000,
    };
    let (bins, out) = bins(&files, caps, 0, |_| 1);
    assert_eq!((bins.len(), out.len()), (2, 0));
    assert!(bins[0].iter().all(|f| f.rel.contains("/aaa")));
    assert!(bins[1].iter().all(|f| f.rel.contains("/bbb")));
}

/// An s21 car's rows come with the shared tables: it goes in with no donor, its models staged
/// (with a model's `.like`, no part of the add-on set).
#[test]
fn an_addon_the_shared_tables_cover_goes_in_without_a_donor() {
    let host = Memory::new();
    let addon = Path::new("src").join("addon");
    let mut files = Vec::new();
    for s in [
        ".zft",
        "_hi.zft",
        "_mid.zft",
        "_vehicleinfostr.zmt",
        "_hi.zft.like",
    ] {
        let n = format!("s21car{s}");
        host.put(&addon.join(&n), n.as_bytes());
        files.push(Staged {
            src: addon.join(&n),
            rel: format!("stream/p_1/addon/{n}"),
        });
    }
    let mut stock = crate::write::catalogue::Stock::synthetic(&[]);
    stock.covered.insert("s21car".to_owned());
    let packages = Path::new("packages");
    let w = write(&host, packages, &files, Some(&stock), None).unwrap();
    assert_eq!(
        (w.addons, w.refused),
        (vec!["s21car".to_owned()], Vec::<String>::new())
    );
    let root = packages.join(ID);
    assert!(
        host.exists(
            &root
                .join("stream")
                .join("p_1")
                .join("addon")
                .join("s21car.zft")
        )
    );
    let patch = host
        .read_string(&root.join(crate::vise::changeset::PATCH))
        .unwrap();
    assert!(patch.contains("common:/sdk_addons/s21car.zft"));
}

/// A pack's replacement models split model by model, each with its levels of detail and
/// sidecars; its tables stay together.
#[test]
fn a_pack_of_replacements_splits_model_by_model() {
    for (rel, at) in [
        ("stream/p_1/cypher.zft", "stream/p_1/cypher"),
        ("stream/p_1/cypher_hi.zft", "stream/p_1/cypher"),
        ("stream/p_1/cypher+hi.ztd", "stream/p_1/cypher"),
        ("stream/p_1/cypher.zft.needs", "stream/p_1/cypher"),
        (
            "stream/p_1/0x00000000deadbeef.zft.like",
            "stream/p_1/0x00000000deadbeef",
        ),
        ("stream/p_1/sub/neon_mid.zft", "stream/p_1/sub/neon"),
        ("textures/p_1/neon.dgtex", "textures/p_1/neon"),
        ("stream/p_1/carcols.zmt", "stream/p_1"),
        ("stream/p_1/.hidden", "stream/p_1"),
    ] {
        assert_eq!(unit(rel), at, "{rel}");
    }
}

/// The tables go in the first package whatever their priority, so the rows written into them count
/// against its reserve, not against a later package with none.
#[test]
fn tables_go_in_the_first_package() {
    let files = [
        staged("stream/a_1/x.zmt"),
        staged("stream/b_2/x.zmt"),
        staged("tables/tables.json"),
    ];
    let caps = Caps {
        files: RESERVE_FILES + 2,
        bytes: VISE_CAPS.bytes,
        entries: 1000,
    };
    let (packed, out) = bins(&files, caps, 0, |_| 1);
    assert_eq!(out, []);
    assert!(packed[0].iter().any(|f| f.rel == "tables/tables.json"));
    // and every package keeps a margin
    let (margins, _) = bins(&files[..2], caps, 0, |_| {
        VISE_CAPS.bytes - RESERVE_PATCH_BYTES
    });
    assert_eq!(margins.len(), 2);
}
