use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use autoport_converter::fit::body::Fitting;
use autoport_converter::fit::{lods, place as fit};
use autoport_converter::read::archive;
use autoport_converter::write::s21::car::package::package;
use autoport_converter::write::s21::car::{Entry, Game, check_name, make, model_entry};
use autoport_converter::write::s21::donors::{Donor, donor, donors};
use autoport_converter::write::s21::model::Model;
use autoport_converter::write::s21::switch::switch;
use autoport_converter::write::s21::{Refused, SUFFIXES};
use autoport_converter::{Error as Refusal, convert};
use autoport_core::files::Files as _;
use autoport_core::game::{Archives, Error as GameError, OpenError, loose};
use autoport_core::ir::Renaming;
use autoport_core::ir::vise::handling_set;
use autoport_core::ir::{self, Asset, Body, Car, ModelName, Named, Origin};
use autoport_core::read::v_meta;
use autoport_core::write::s21cars;
use autoport_core::write::{carcopy, catalogue};
use bytes::Bytes;
use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser as _};
use clap::{Args, ValueEnum};

/// The light points' grain, LCK Car Maker's first try.
const GRAIN: u32 = 128;
const MANIFEST: &str = "vise.mod.json";

#[derive(Debug, Args)]
pub(super) struct ConvertArgs {
    /// The V models (`.yft`): `<name>_hi` for the donor's `_hi` file, `<name>` for the others; or a
    /// mod's archive (`dlc.rpf`), whose models and their `.ytd` files are taken.
    #[arg(long = "source-file", required = true)]
    source: Vec<PathBuf>,
    /// The car to take from an archive holding several (`<name>` of `<name>.yft`).
    #[arg(long)]
    model: Option<String>,
    /// V texture dictionaries (`.ytd`) the models draw with.
    #[arg(long = "texture-file")]
    ytd: Vec<PathBuf>,
    /// The mod's V metadata files (`handling.meta`, `vehicles.meta`, ...) when its models are given
    /// loose; an archive's are taken from it.
    #[arg(long = "meta-file")]
    meta: Vec<PathBuf>,
    /// The stock car written over (replacement) or copied (add-on).
    #[arg(long, value_parser = donor_parser())]
    donor: String,
    /// The game's folder, the one with `game_scarlett_master.exe`: the donor's files are read from it.
    #[arg(long)]
    game_folder: PathBuf,
    /// What is made.
    #[arg(long = "type", value_enum, default_value_t = Kind::Replacement)]
    kind: Kind,
    /// The add-on's short name (default: `--model`): small letters, digits and `_`, no longer than
    /// the donor's.
    #[arg(long)]
    name: Option<String>,
    /// The folder written: a VISE package, whose id is the folder's name (a folder holding
    /// `mods/` for `s21-addon`).
    #[arg(long)]
    output_folder: PathBuf,
    /// How the body is placed over the donor.
    #[arg(long, value_enum, default_value_t = fit::Mode::Wheels)]
    fit: fit::Mode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Kind {
    /// The donor's models replaced: `vise.mod.json` and `stream/<donor>*.zft`.
    Replacement,
    /// A new car next to the donor: `vise.mod.json`, `stream/<name>*.zft`, `tables/` and
    /// `entries/`, which VISE 1.3.0 loads alone.
    Addon,
    /// The add-on as an s21carloader car: `mods/<name>/` and `mods/<name>.dll`.
    #[value(name = "s21-addon")]
    S21Addon,
}

/// The donors, each with its class, doors and size.
fn donor_parser() -> impl clap::builder::TypedValueParser<Value = String> {
    PossibleValuesParser::new(
        donors()
            .into_iter()
            .map(|d| PossibleValue::new(d.name).help(d.hint())),
    )
    .map(|s| s)
}

#[derive(Debug)]
enum Failure {
    File(PathBuf, std::io::Error),
    Convert(Refusal),
    Car(Refused),
    /// An archive holds several cars, or none.
    Choose(PathBuf, Vec<String>),
    /// The game in the game folder does not open.
    Archives(PathBuf, OpenError),
    /// The donor's copy, for an add-on's own handling row, is not made.
    Copy(PathBuf, carcopy::Error),
    /// The add-on's own handling row is not made.
    Handling(PathBuf, s21cars::Error),
    /// The game's vehicle register, which an add-on's rows are cloned from, does not read.
    Register(PathBuf, catalogue::Error),
    /// `--output-folder`'s folder name is no VISE package id.
    PackageId(PathBuf),
    /// The V metadata does not read.
    Meta(v_meta::Error),
    /// The V model (`model`), a `body` by its metadata, over a donor of the other kind.
    Body {
        model: String,
        body: Body,
        donor: Donor,
    },
    /// `--donor` names no donor.
    NoDonor(String),
    /// An add-on without `--name` or `--model`.
    NeedsName,
    /// A car of the IR is neither a replacement nor an add-on over a donor (its id).
    NoCar(String),
}

/// Why an entry of the game does not read.
#[derive(Debug)]
enum EntryError {
    Archives(GameError),
    Absent,
    /// More than one entry has its name.
    Twice,
}

impl std::fmt::Display for EntryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Archives(e) => write!(f, "{e}"),
            Self::Absent => f.write_str("not in the game"),
            Self::Twice => f.write_str("in the game more than once"),
        }
    }
}

impl std::error::Error for EntryError {}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::File(p, e) => write!(f, "{}: {e}", p.display()),
            Self::Convert(e) => write!(f, "{e}"),
            Self::Car(e) => write!(f, "{e}"),
            Self::Choose(p, cars) if cars.is_empty() => {
                write!(f, "{}: no car model in it", p.display())
            }
            Self::Choose(p, cars) => write!(
                f,
                "{}: it holds several cars ({}); pick one with --model",
                p.display(),
                cars.join(", ")
            ),
            Self::Archives(p, e) => write!(f, "{}: {e}", p.display()),
            Self::Copy(p, e) => write!(f, "{}: {e}", p.display()),
            Self::Handling(p, e) => write!(f, "{}: {e}", p.display()),
            Self::Register(p, e) => write!(f, "{}: the vehicle register: {e}", p.display()),
            Self::Meta(e) => write!(f, "{e}"),
            Self::Body { model, body, donor } => {
                let choice = if donors().iter().any(|d| d.body == *body) {
                    format!("pick a {body} donor (--help lists the donors)")
                } else {
                    format!("no stock {body} is in the donors table yet")
                };
                write!(
                    f,
                    "{model}: a {body} by its vehicles.meta; --donor {} is a {}, and a {body} is made only over a {body}: {choice}",
                    donor.name, donor.body
                )
            }
            Self::NoDonor(d) => write!(f, "{d} is no donor"),
            Self::NeedsName => f.write_str("an add-on needs --name or --model"),
            Self::NoCar(id) => write!(f, "{id}: names no car to write"),
            Self::PackageId(p) => write!(
                f,
                "--output-folder {}: VISE takes the folder's name as the package id: a letter or digit, then up to 63 letters, digits, `.`, `_` or `-`, not reserved (lib, examples, a Windows device name), no `..`, not ending in `.`",
                p.display()
            ),
        }
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the command line reads the files it is given"
)]
fn read(p: &Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(p).map_err(|e| Failure::File(p.to_path_buf(), e))
}

/// What `convert` reads.
struct Inputs {
    /// The models (by their file names) and texture dictionaries (`.ytd`), where their bytes are:
    /// the car's [`Car::assets`].
    assets: Vec<Named>,
    /// The V metadata files, by their path.
    metas: Vec<(String, Bytes)>,
    /// The V car's model name (`<name>` of `<name>.yft`).
    car: String,
}

/// A whole file as an asset, by its file name.
fn file_asset(p: &Path) -> Result<Named, Failure> {
    let len = autoport_io::Disk
        .meta(p)
        .map_err(|e| Failure::File(p.to_path_buf(), e))?
        .len;
    let name = p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    Ok(Named {
        name,
        asset: Asset::File {
            path: p.to_path_buf(),
            offset: 0,
            len,
        },
    })
}

/// The models, texture dictionaries and metadata files `args` names, the models and dictionaries
/// as assets; an archive's models those of its one car, or of `--model`, with that car's
/// dictionaries and the archive's metadata files.
fn inputs(args: &ConvertArgs) -> Result<Inputs, Failure> {
    let mut models = Vec::new();
    let mut dictionaries: Vec<Named> = args
        .ytd
        .iter()
        .map(|p| file_asset(p))
        .collect::<Result<_, _>>()?;
    let mut metas = Vec::new();
    for p in &args.meta {
        metas.push((p.display().to_string(), Bytes::from(read(p)?)));
    }
    let mut chosen = args.model.as_ref().map(|m| m.to_ascii_lowercase());
    for path in &args.source {
        if !path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("rpf"))
        {
            if chosen.is_none() {
                let file = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_ascii_lowercase());
                chosen = file.map(|f| archive::car(&f).to_owned());
            }
            models.push(file_asset(path)?);
            continue;
        }
        let found = archive::files(read(path)?).map_err(Failure::Convert)?;
        let mut cars: Vec<String> = (found.iter())
            .filter_map(|f| match &f.kind {
                archive::Kind::Model { car } => Some(car.clone()),
                _ => None,
            })
            .collect();
        cars.sort();
        cars.dedup();
        let car = match &args.model {
            Some(m) => m.to_ascii_lowercase(),
            None if cars.len() == 1 => cars.remove(0),
            None => return Err(Failure::Choose(path.clone(), cars)),
        };
        for archive::Found { name, kind, bytes } in found {
            let wanted = match &kind {
                archive::Kind::Model { car: c } | archive::Kind::Dictionary { car: c } => *c == car,
                archive::Kind::Meta => true,
                _ => false,
            };
            let at = format!("{}:{name}", path.display());
            let entry = || Named {
                name: name.clone(),
                asset: Asset::Entry {
                    archive: path.clone(),
                    entry: name.clone(),
                },
            };
            match (kind, bytes) {
                (_, Err(e)) if wanted => eprintln!("{at}: not read: {e}"),
                (archive::Kind::Model { .. }, Ok(_)) if wanted => models.push(entry()),
                (archive::Kind::Dictionary { .. }, Ok(_)) if wanted => dictionaries.push(entry()),
                (archive::Kind::Meta, Ok(b)) => metas.push((at, b)),
                _ => {}
            }
        }
        chosen.get_or_insert(car);
    }
    models.append(&mut dictionaries);
    Ok(Inputs {
        assets: models,
        metas,
        car: chosen.unwrap_or_default(),
    })
}

/// The car `args` makes as the IR: a replacement of the donor or an add-on over it, with the rows
/// its V metadata gives. Lines for the log: what is left out.
fn ir_car(
    args: &ConvertArgs,
    d: &Donor,
    name: Option<&String>,
    i: &Inputs,
) -> Result<(Car, Vec<String>), Failure> {
    let (id, kind) = match args.kind {
        Kind::Replacement => (
            d.name,
            ir::Kind::Replace {
                stock: ModelName::new(d.name),
            },
        ),
        Kind::Addon | Kind::S21Addon => (
            name.map_or(d.name, String::as_str),
            ir::Kind::AddOn {
                donor: Some(ModelName::new(d.name)),
            },
        ),
    };
    let from = Origin {
        format: None,
        path: args.source.first().cloned().unwrap_or_default(),
        label: i.car.clone(),
        pack: String::new(),
    };
    let mut car = Car::new(id, kind, from);
    car.assets.clone_from(&i.assets);
    let left = v_meta::read(&mut car, &i.car, &i.metas).map_err(Failure::Meta)?;
    Ok((car, left))
}

/// An add-on's handling values as its own handling row (s21 part `handling`): the donor's row
/// cloned under its name with them set, in place of the values.
fn own_handling(args: &ConvertArgs, car: &mut Car) -> Result<(), Failure> {
    let ir::Kind::AddOn { donor: Some(donor) } = &car.kind else {
        return Ok(());
    };
    let at = || args.game_folder.clone();
    let mut game = carcopy::Game::open(&autoport_io::Disk, &args.game_folder)
        .map_err(|e| Failure::Copy(at(), e))?;
    let rows = s21cars::handling_rows(
        &mut game,
        Renaming {
            donor,
            name: &car.id,
        },
        &car.handling.fields,
    )
    .map_err(|e| Failure::Handling(at(), e))?;
    println!(
        "{}: {} handling values in a row of its own",
        car.id,
        car.handling.fields.len()
    );
    car.shared.push(rows);
    car.handling.fields.clear();
    Ok(())
}

/// Whether the V model `model`, a `body` by its metadata (`None`: its skeleton tells, as it is
/// converted), can be made over the donor `d`: a car over a car, a bike over a bike.
fn matched(model: &str, body: Option<Body>, d: &Donor) -> Result<(), Failure> {
    match body {
        Some(b) if b != d.body => Err(Failure::Body {
            model: model.to_owned(),
            body: b,
            donor: *d,
        }),
        _ => Ok(()),
    }
}

/// What of `car` the output of `kind` leaves out, for the log. An add-on's model values go in the
/// register written for it (`make`), the rest as `ir::s21::parts` says.
fn unwritten(kind: Kind, car: &Car) -> Vec<String> {
    match kind {
        Kind::Addon => {
            let mut rest = car.clone();
            rest.catalogue.fields.clear();
            if handling_set(&rest.handling.fields).is_some() {
                rest.handling.fields.clear();
            }
            let mut left = ir::s21::parts(&rest).left;
            if let Some(s) = &car.sound {
                left.push(format!(
                    "engine sound ({s}): a VISE package has no engine sound of another car yet"
                ));
            }
            left
        }
        Kind::S21Addon => {
            let mut rest = car.clone();
            rest.catalogue
                .fields
                .retain(|s| s.rows != catalogue::Rows::Model);
            ir::s21::parts(&rest).left
        }
        Kind::Replacement => {
            let unplaced = ir::vise::unplaced(car);
            if unplaced.is_empty() {
                Vec::new()
            } else {
                vec![format!(
                    "shared tables: no place in vise-vfs's merge for {}",
                    unplaced.join(", ")
                )]
            }
        }
    }
}

struct Read(Archives);

/// How an entry is read from the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// As the game holds it.
    Decoded,
    /// As a loose file.
    Loose,
}

impl Read {
    /// The one entry `at` (its archive 0: any), in the form `form`.
    fn entry(&mut self, at: Entry<'_>, form: Form) -> Result<Vec<u8>, EntryError> {
        let label = format!("/{:016x}", at.archive);
        let all = self.0.entries(at.file).map_err(EntryError::Archives)?;
        let mut hits = all.into_iter().filter(|(a, e)| {
            e.name == at.entry && (at.archive == 0 || self.0.label(*a).ends_with(&label))
        });
        let (a, e) = match (hits.next(), hits.next()) {
            (Some(hit), None) => hit,
            (None, _) => return Err(EntryError::Absent),
            (Some(_), Some(_)) => return Err(EntryError::Twice),
        };
        let data = self.0.read_entry(a, &e).map_err(EntryError::Archives)?;
        if form == Form::Loose {
            loose(&e, &data).map_err(EntryError::Archives)
        } else {
            Ok(data)
        }
    }
}

impl Game for Read {
    fn get(&mut self, at: Entry<'_>, what: &str) -> Result<Vec<u8>, Refused> {
        self.entry(at, Form::Decoded).map_err(|e| Refused::Unread {
            what: what.to_owned(),
            error: e.into(),
        })
    }
}

/// The donor's three models from the game, each converted from its source and fitted as `fitting`
/// says, by suffix; logged under `written`, the name they are written as.
fn converted(
    fitting: Fitting,
    game: &mut Read,
    d: &Donor,
    written: &str,
    sources: &[(String, Bytes)],
    dictionaries: &[Bytes],
) -> Result<BTreeMap<&'static str, Vec<u8>>, Failure> {
    let names: Vec<&str> = sources.iter().map(|(n, _)| n.as_str()).collect();
    let mut out = BTreeMap::new();
    for s in SUFFIXES {
        let label = format!("{}{s}.zft", d.name);
        let Some(at) = lods::source_for(&label, &names) else {
            continue;
        };
        println!("{written}{s}.zft: converting from {}", names[at]);
        let stock = game.entry(model_entry(d, s), Form::Loose).map_err(|e| {
            Failure::Car(Refused::Unread {
                what: label.clone(),
                error: e.into(),
            })
        })?;
        let started = Instant::now();
        let progress =
            |step: &str| println!("  [{:6.1} s] {step}", started.elapsed().as_secs_f64());
        let c = convert(
            &sources[at].1,
            dictionaries,
            &stock,
            fitting,
            lods::detail(&label),
            &progress,
        )
        .map_err(Failure::Convert)?;
        for line in &c.report {
            println!("  {line}");
        }
        out.insert(s, c.bytes);
    }
    Ok(out)
}

/// `files` written under `dir`, which must not exist yet.
#[expect(
    clippy::disallowed_methods,
    reason = "the command line writes the converted car"
)]
fn write_new(dir: &Path, files: &BTreeMap<PathBuf, Vec<u8>>) -> Result<(), Failure> {
    for f in files.keys() {
        let p = dir.join(f);
        if p.exists() {
            let e = std::io::Error::new(std::io::ErrorKind::AlreadyExists, "already there");
            return Err(Failure::File(p, e));
        }
    }
    for (f, b) in files {
        let p = dir.join(f);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| Failure::File(parent.to_path_buf(), e))?;
        }
        std::fs::write(&p, b).map_err(|e| Failure::File(p.clone(), e))?;
        println!("{}: written", p.display());
    }
    Ok(())
}

fn made(args: &ConvertArgs) -> Result<BTreeMap<PathBuf, Vec<u8>>, Failure> {
    let d = donor(&args.donor).ok_or_else(|| Failure::NoDonor(args.donor.clone()))?;
    let name = args.name.as_ref().or(args.model.as_ref());
    let addon = matches!(args.kind, Kind::Addon | Kind::S21Addon);
    if addon && name.is_none() {
        return Err(Failure::NeedsName);
    }
    if let (true, Some(name)) = (addon, name)
        && let Some(why) = check_name(Renaming {
            donor: d.name,
            name: name.as_str(),
        })
    {
        return Err(Failure::Car(Refused::Name(why)));
    }
    let id = match args.kind {
        Kind::Replacement | Kind::Addon => Some(package_id(&args.output_folder)?),
        Kind::S21Addon => None,
    };
    let i = inputs(args)?;
    let told = v_meta::body(&i.car, &i.metas).map_err(Failure::Meta)?;
    matched(&i.car, told, &d)?;
    let (mut car, mut left) = ir_car(args, &d, name, &i)?;
    // a VISE package sets the values in a clone of the donor's handling row when it can
    let cloned = args.kind == Kind::Addon && handling_set(&car.handling.fields).is_some();
    if addon && !car.handling.fields.is_empty() && !cloned {
        own_handling(args, &mut car)?;
    }
    if cloned && !car.handling.fields.is_empty() {
        println!(
            "{}: {} handling values set in a clone of {}'s handling row",
            car.id,
            car.handling.fields.len(),
            d.name
        );
    }
    left.extend(unwritten(args.kind, &car));
    for line in &left {
        println!("left out: {line}");
    }
    let game = Archives::open(&autoport_io::Disk, &args.game_folder)
        .map_err(|e| Failure::Archives(args.game_folder.clone(), e))?;
    let mut game = Read(game);
    let fitting = Fitting {
        mode: args.fit,
        donor: d.body,
        source: told,
    };
    let stock = if args.kind == Kind::Addon {
        Some(
            catalogue::Stock::from_game(&autoport_io::Disk, &args.game_folder)
                .map_err(|e| Failure::Register(args.game_folder.clone(), e))?,
        )
    } else {
        None
    };
    let mut files = written(
        fitting,
        &mut game,
        &d,
        std::slice::from_ref(&car),
        stock.as_ref(),
    )?;
    if let Some(id) = id {
        let what = match args.kind {
            Kind::Addon => format!("{} (new car over {})", car.id, d.name),
            _ => format!("{} (replaced)", d.name),
        };
        let manifest = format!(
            "{{\"schema\": \"vise.mod.v1\", \"id\": \"{id}\", \"name\": \"{what}\", \"version\": \"1.0.0\"}}\n"
        );
        files.insert(PathBuf::from(MANIFEST), manifest.into_bytes());
    }
    Ok(files)
}

/// The bytes of `assets` by their names, in their order: files read, archive entries taken from
/// their archives (each archive read once). An entry that does not read is left out and said.
fn read_assets(assets: &[Named]) -> Result<Vec<(String, Bytes)>, Failure> {
    let mut archives: BTreeMap<&Path, Vec<archive::Found>> = BTreeMap::new();
    let mut out = Vec::new();
    for n in assets {
        match &n.asset {
            Asset::File { path, offset, len } => {
                let all = Bytes::from(read(path)?);
                let part = usize::try_from(*offset)
                    .ok()
                    .zip(usize::try_from(*len).ok())
                    .and_then(|(o, l)| {
                        let end = o.checked_add(l).filter(|e| *e <= all.len())?;
                        Some(all.slice(o..end))
                    });
                match part {
                    Some(b) => out.push((n.name.clone(), b)),
                    None => eprintln!("{}: shorter than its asset {}", path.display(), n.name),
                }
            }
            Asset::Entry { archive: at, entry } => {
                let found = match archives.entry(at.as_path()) {
                    std::collections::btree_map::Entry::Occupied(o) => o.into_mut(),
                    std::collections::btree_map::Entry::Vacant(v) => {
                        let bytes = read(at)?;
                        v.insert(archive::files(bytes).map_err(Failure::Convert)?)
                    }
                };
                match found.iter().find(|f| f.name == *entry).map(|f| &f.bytes) {
                    Some(Ok(b)) => out.push((n.name.clone(), b.clone())),
                    Some(Err(e)) => eprintln!("{}:{entry}: not read: {e}", at.display()),
                    None => eprintln!("{}:{entry}: not in the archive", at.display()),
                }
            }
            Asset::Zip { zip, entry } => {
                eprintln!("{}:{entry}: a zip entry, not read", zip.display());
            }
        }
    }
    Ok(out)
}

/// Whether an asset named `name` is a texture dictionary, not a model.
fn is_dictionary(name: &str) -> bool {
    matches!(
        archive::Kind::of(&name.to_ascii_lowercase()),
        Some(archive::Kind::Dictionary { .. })
    )
}

/// The files that put `cars` in the game, each from its assets (models over the donor `d`'s,
/// fitted as `fitting` says, drawn with its texture dictionaries) and its rows: a replacement's
/// models under the donor's names in `stream/`; an add-on as a VISE package with its rows cloned
/// from the game's register `stock`, else (no `stock`) as an s21 car in `mods/`.
fn written(
    fitting: Fitting,
    game: &mut Read,
    d: &Donor,
    cars: &[Car],
    stock: Option<&catalogue::Stock>,
) -> Result<BTreeMap<PathBuf, Vec<u8>>, Failure> {
    let mut files = BTreeMap::new();
    for car in cars {
        let (dictionaries, sources): (Vec<_>, Vec<_>) = read_assets(&car.assets)?
            .into_iter()
            .partition(|(n, _)| is_dictionary(n));
        let dictionaries: Vec<Bytes> = dictionaries.into_iter().map(|(_, b)| b).collect();
        // the name its models are written under: the stock car's, or the add-on's own
        let written = match &car.kind {
            ir::Kind::Replace { stock } => stock.to_string(),
            _ => car.id.to_string(),
        };
        let models = converted(fitting, game, d, &written, &sources, &dictionaries)?;
        match &car.kind {
            ir::Kind::Replace { stock } => {
                for (s, b) in models {
                    files.insert(PathBuf::from("stream").join(format!("{stock}{s}.zft")), b);
                }
            }
            ir::Kind::AddOn { .. } => {
                let mut taken = BTreeMap::new();
                for (s, b) in &models {
                    taken.insert((*s).to_owned(), Model::loose(b).map_err(Failure::Car)?);
                }
                if let Some(stock) = stock {
                    let p = package(game, car, &taken, Some(d.class), GRAIN, stock)
                        .map_err(Failure::Car)?;
                    for line in &p.left {
                        println!("left out: {line}");
                    }
                    files.extend(p.files.into_iter().map(|(f, b)| (PathBuf::from(f), b)));
                    continue;
                }
                let made = make(game, car, &taken, Some(d.class), GRAIN).map_err(Failure::Car)?;
                let name = car.id.to_string();
                for (f, b) in made.files {
                    files.insert(PathBuf::from(MODS).join(&name).join(f), b);
                }
                let dll = switch().map_err(|e| Failure::Car(e.into()))?;
                files.insert(PathBuf::from(MODS).join(format!("{name}.dll")), dll);
            }
            _ => {
                return Err(Failure::NoCar(car.id.to_string()));
            }
        }
    }
    Ok(files)
}

/// The folder s21carloader reads cars from, which an add-on is written into.
const MODS: &str = "mods";

const MAX_ID: usize = 64;
/// Folder names VISE does not take as a package id (`docs/modding-guide.md`, "One-Folder Packages").
const RESERVED_IDS: [&str; 4] = ["lib", "examples", ".data", ".disabled"];
/// Windows device names, which no folder can have.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];
/// Numbered Windows device names: `com1`..`com9`, `lpt1`..`lpt9`.
const NUMBERED_DEVICES: [&str; 2] = ["com", "lpt"];

/// The VISE package id of the folder `out`: its name, which VISE requires the id to equal
/// (`[A-Za-z0-9][A-Za-z0-9._-]{0,63}`, not reserved, no `..`, not ending in `.`).
fn package_id(out: &Path) -> Result<String, Failure> {
    let name = out.file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or_default();
    let device = DEVICES.contains(&stem)
        || NUMBERED_DEVICES.iter().any(|d| {
            stem.strip_prefix(d)
                .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit() && b != b'0'))
        });
    let allowed = name
        .bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphanumeric())
        && name.len() <= MAX_ID
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !RESERVED_IDS.contains(&lower.as_str())
        && !device
        && !name.ends_with('.')
        && !name.contains("..");
    if allowed {
        Ok(name.to_owned())
    } else {
        Err(Failure::PackageId(out.to_path_buf()))
    }
}

pub(super) fn run(args: &ConvertArgs) -> ExitCode {
    match made(args).and_then(|files| write_new(&args.output_folder, &files)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests;
