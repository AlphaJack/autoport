//! `convert`'s choices and refusals before any model is converted, on files in a scratch folder:
//! no game and no donor model are read.
#![expect(
    clippy::disallowed_methods,
    reason = "tests write their fixtures to the disk"
)]

use autoport_converter::write::s21::Name;
use autoport_core::game::EXE;

use super::*;

#[test]
fn a_bike_goes_only_over_a_bike_and_a_car_over_a_car() {
    let car = donor("futo").unwrap();
    let bike = Donor {
        name: "bike1",
        class: "vehicles_bikes_sport",
        body: Body::Bike,
        doors: 0,
        size: (2.0, 0.8, 1.4),
    };
    assert!(matched("hsp217", Some(Body::Bike), &bike).is_ok());
    assert!(matched("fusion", Some(Body::Car), &car).is_ok());
    // without metadata saying, the skeleton tells as the model is converted
    assert!(matched("hsp217", None, &car).is_ok());
    let e = matched("hsp217", Some(Body::Bike), &car)
        .unwrap_err()
        .to_string();
    assert!(
        e.starts_with("hsp217: a bike by its vehicles.meta; --donor futo is a car, and a bike is made only over a bike: "),
        "{e}"
    );
    let e = matched("fusion", Some(Body::Car), &bike)
        .unwrap_err()
        .to_string();
    assert!(
        e.ends_with("a car is made only over a car: pick a car donor (--help lists the donors)"),
        "{e}"
    );
}

#[test]
fn the_package_id_is_the_out_folder_s_name() {
    let id = |p: &Path| package_id(p).ok();
    assert_eq!(
        id(&Path::new("a").join("my-elegy")).as_deref(),
        Some("my-elegy")
    );
    assert_eq!(id(Path::new("My.Elegy_2")).as_deref(), Some("My.Elegy_2"));
    let long = "a".repeat(65);
    for name in [
        "_elegy", "my elegy", "lib", "COM1", "nul.txt", "a..b", "elegy.", "", &long,
    ] {
        assert_eq!(id(Path::new(name)), None, "{name}");
    }
}

/// An empty scratch folder of its own for test `name`.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("autoport-convert-{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `convert` of the V model `elegy.yft` in `dir` over the Futo, of `kind`, into `dir/out`, the
/// game in `dir/game` (which has none).
fn args(dir: &Path, kind: Kind) -> ConvertArgs {
    ConvertArgs {
        source: vec![dir.join("elegy.yft")],
        model: None,
        ytd: Vec::new(),
        meta: Vec::new(),
        donor: "futo".into(),
        game_folder: dir.join("game"),
        kind,
        name: None,
        output_folder: dir.join("out"),
        fit: fit::Mode::Wheels,
    }
}

fn refused(args: &ConvertArgs) -> String {
    made(args).unwrap_err().to_string()
}

/// What is refused before reading anything: no such donor, an add-on with no name or one the
/// game can't take, an output folder VISE takes no package id from, a model that is not there.
#[test]
fn convert_refuses_what_it_can_t_make_before_reading_it() {
    let dir = scratch("refused");
    let mut a = args(&dir, Kind::Replacement);
    a.donor = "nope".into();
    assert_eq!(refused(&a), "nope is no donor");
    assert_eq!(format!("{:?}", run(&a)), format!("{:?}", ExitCode::FAILURE));
    let mut a = args(&dir, Kind::Addon);
    assert_eq!(refused(&a), "an add-on needs --name or --model");
    a.name = Some("Elegy".into());
    assert_eq!(refused(&a), Refused::Name(Name::Start).to_string());
    // a replacement and an add-on are VISE packages, named by their folder; an s21 car is not
    for kind in [Kind::Replacement, Kind::Addon] {
        let mut a = args(&dir, kind);
        a.name = Some("myfu".into());
        a.output_folder = dir.join("lib");
        assert!(
            refused(&a).starts_with("--output-folder "),
            "{}",
            refused(&a)
        );
    }
    let mut a = args(&dir, Kind::S21Addon);
    a.name = Some("myfu".into());
    a.output_folder = dir.join("lib");
    assert!(!refused(&a).starts_with("--output-folder "));
    let a = args(&dir, Kind::Replacement);
    let e = refused(&a);
    assert!(
        e.starts_with(&format!("{}: ", dir.join("elegy.yft").display())),
        "{e}"
    );
}

/// A loose model read as the car its file names, as a replacement of the donor or an add-on
/// over it; then the game is opened, and one that is not there is refused with its folder.
#[test]
fn a_loose_model_is_the_car_its_file_names_up_to_the_game() {
    let dir = scratch("loose");
    std::fs::write(dir.join("elegy.yft"), b"a V model").unwrap();
    let a = args(&dir, Kind::Replacement);
    let i = inputs(&a).unwrap();
    assert_eq!(i.car, "elegy");
    let names: Vec<&str> = i.assets.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["elegy.yft"]);
    let d = donor("futo").unwrap();
    let (car, left) = ir_car(&a, &d, None, &i).unwrap();
    assert_eq!(car.id.to_string(), "futo");
    assert!(matches!(car.kind, ir::Kind::Replace { .. }));
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(unwritten(Kind::Replacement, &car), Vec::<String>::new());
    let game = format!("{}: ", dir.join("game").display());
    let e = refused(&a);
    assert!(e.starts_with(&game) && e.contains(EXE), "{e}");
    let mut a = args(&dir, Kind::Addon);
    a.name = Some("myfu".into());
    let name = a.name.clone();
    let (car, _) = ir_car(&a, &d, name.as_ref(), &i).unwrap();
    assert_eq!(car.id.to_string(), "myfu");
    assert!(matches!(car.kind, ir::Kind::AddOn { donor: Some(_) }));
    let e = refused(&a);
    assert!(e.starts_with(&game), "{e}");
}

/// A class from `vehicles.meta` goes in an add-on's register; a replacement keeps the stock car's
/// rows and says it left it out.
#[test]
fn the_class_is_written_for_an_add_on_only() {
    let dir = scratch("class");
    std::fs::write(dir.join("elegy.yft"), b"a V model").unwrap();
    let meta = dir.join("vehicles.meta");
    std::fs::write(
        &meta,
        "<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>elegy</modelName>\
         <vehicleClass>VC_SPORT</vehicleClass></Item></InitDatas></CVehicleModelInfo__InitDataList>",
    )
    .unwrap();
    let mut a = args(&dir, Kind::Addon);
    a.meta = vec![meta];
    let i = inputs(&a).unwrap();
    let d = donor("futo").unwrap();
    let name = Some("myfu".to_owned());
    let (car, left) = ir_car(&a, &d, name.as_ref(), &i).unwrap();
    assert_eq!(left, Vec::<String>::new());
    assert_eq!(car.catalogue.fields.len(), 1);
    assert_eq!(unwritten(Kind::Addon, &car), Vec::<String>::new());
    assert_eq!(unwritten(Kind::S21Addon, &car), Vec::<String>::new());
    let left = unwritten(Kind::Replacement, &car);
    assert!(left[0].contains("myfu: 1 catalogue fields set"), "{left:?}");
}

/// A model its `vehicles.meta` calls a bike is refused over a car donor.
#[test]
fn a_bike_by_its_metadata_is_refused_over_a_car() {
    let dir = scratch("bike");
    std::fs::write(dir.join("elegy.yft"), b"a V model").unwrap();
    let meta = dir.join("vehicles.meta");
    std::fs::write(
        &meta,
        "<CVehicleModelInfo__InitDataList><InitDatas><Item><modelName>elegy</modelName>\
         <type>VEHICLE_TYPE_BIKE</type></Item></InitDatas></CVehicleModelInfo__InitDataList>",
    )
    .unwrap();
    let mut a = args(&dir, Kind::Replacement);
    a.meta = vec![meta];
    let e = refused(&a);
    assert!(
        e.starts_with("elegy: a bike by its vehicles.meta; --donor futo is a car"),
        "{e}"
    );
}

/// An archive that is no RPF is refused; asked for a car among several or none, the message
/// says which there are.
#[test]
fn an_archive_that_does_not_read_or_holds_no_one_car_is_refused() {
    let dir = scratch("archive");
    let rpf = dir.join("dlc.rpf");
    std::fs::write(&rpf, b"not an archive").unwrap();
    let mut a = args(&dir, Kind::Replacement);
    a.source = vec![rpf.clone()];
    assert!(matches!(inputs(&a), Err(Failure::Convert(_))));
    let none = Failure::Choose(rpf.clone(), Vec::new()).to_string();
    assert!(none.ends_with(": no car model in it"), "{none}");
    let several = Failure::Choose(rpf, vec!["a".into(), "b".into()]).to_string();
    assert!(several.ends_with("it holds several cars (a, b); pick one with --model"));
    assert_eq!(
        Failure::NoCar("x".into()).to_string(),
        "x: names no car to write"
    );
}

/// Assets read as their bytes: a file's part, a file shorter than its asset left out, a zip
/// entry left out; an archive that is not there refused. Dictionaries are told by their names.
#[test]
fn assets_are_read_as_their_bytes() {
    let dir = scratch("assets");
    let file = dir.join("elegy.yft");
    std::fs::write(&file, b"0123456789").unwrap();
    let part = |offset, len| Named {
        name: "elegy.yft".into(),
        asset: Asset::File {
            path: file.clone(),
            offset,
            len,
        },
    };
    let zip = Named {
        name: "x.yft".into(),
        asset: Asset::Zip {
            zip: dir.join("pack.zip"),
            entry: "x.yft".into(),
        },
    };
    let read = read_assets(&[part(2, 3), part(8, 5), zip]).unwrap();
    assert_eq!(read, [("elegy.yft".to_owned(), Bytes::from_static(b"234"))]);
    let absent = Named {
        name: "y.yft".into(),
        asset: Asset::Entry {
            archive: dir.join("absent.rpf"),
            entry: "y.yft".into(),
        },
    };
    assert!(matches!(read_assets(&[absent]), Err(Failure::File(..))));
    assert!(is_dictionary("Elegy.YTD"));
    assert!(!is_dictionary("elegy.yft"));
}

/// Files are written into a new folder, and nothing is written over a file already there.
#[test]
fn the_output_is_written_new_and_never_over_a_file() {
    let dir = scratch("write");
    let out = dir.join("out");
    let files = BTreeMap::from([
        (PathBuf::from(MANIFEST), b"{}".to_vec()),
        (PathBuf::from("stream").join("futo.zft"), b"model".to_vec()),
    ]);
    write_new(&out, &files).unwrap();
    assert_eq!(
        std::fs::read(out.join("stream").join("futo.zft")).unwrap(),
        b"model"
    );
    let e = write_new(&out, &files).unwrap_err().to_string();
    assert!(e.ends_with(": already there"), "{e}");
    std::fs::remove_dir_all(&dir).unwrap();
}
