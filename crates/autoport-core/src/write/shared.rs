//! The shared tables with every kept car's rows: one merge of [`Car`]s into the game's edits.
//!
//! Each table takes its cars' rows in priority order by its own rule (s21build `main.rs`): the
//! register every `S21REG01` fragment, the car list every name, the lists built from s21 parts
//! their fragments or items, and entries replaced whole the first car's. vicerpf patches, entries
//! replaced whole by their path and labels go with them, applied after them by `carcopy::install`,
//! and rows cloned from a donor by `catalogue::extend` over them. A car's points of light
//! ([`Car::glow`]) go in its model item, in its models fragment, before that is merged.
//!
//! The new cars' tables ([`tables`]): those edits installed in the game's tables with the car
//! copies', the tables vise-vfs merges handed to it, the vehicle model pool raised, and the
//! changed entries as byte ranges of the game's files or game files rebuilt whole ([`ranges`]),
//! kept in the cache ([`cache_ops`]). FORMATS.md -> "New cars (vicerpf's car copy)".

use std::collections::BTreeMap;
use std::path::Path;

use vicerpf_cars::newcar;
use vicerpf_core::rpf::Entry;

use crate::files::Op;
use crate::game;
use crate::hash::name_hash;
use crate::ir::glow::Glow;
use crate::ir::parts::Merge;
use crate::ir::s21::{Append, Fragment};
use crate::ir::vise::{self, Located};
use crate::ir::{Car, RowSet, TableId, TableRows};
use crate::names::{PartKind, STREAM};
use crate::vise::Staged;
use crate::write::apply::Serve;
use crate::write::carcopy::{self, Apply, Edit, Game, Merged, Target, Virt};
use crate::write::czft;
use crate::write::gameconfig;
use crate::write::s21build::psin_diff::{Against, psin_fragment};
use crate::write::s21build::{self, glow, lists, register};
use crate::write::{catalogue, valet};

/// The vehicle metadata archive of `packs.rpf` (the cars' sheets), its register and car list
/// (s21build `main.rs` `SHEETS`, `MERGED`, `CONTENT`).
pub(crate) const PACKS: &str = "packs.rpf";
pub(crate) const SHEETS: u64 = 0x323d_f7ea_46ec_4c21;
pub(crate) const REGISTER: u64 = 0x6c51_5f36_5f7b_df08;
const CONTENT: u64 = 0xfbdb_cf41_2c1e_487f;
const SHEETS_PATH: &str = "packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf";

/// A list built from the cars' parts (s21build `main.rs` `SHARED`).
#[derive(Debug)]
pub struct SharedList {
    /// The s21 part kind whose items it takes.
    pub kind: PartKind,
    pub file: &'static str,
    /// The nested archive's key (0: none).
    archive: u64,
    /// Its entry's key.
    pub key: u64,
    resource: bool,
    /// Its path when its name is known.
    path: Option<&'static str>,
}

/// The list of `kind`: the entry `key` of `file`, a plain entry with no known path.
const fn list_of(kind: PartKind, file: &'static str, key: u64) -> SharedList {
    SharedList {
        kind,
        file,
        archive: 0,
        key,
        resource: false,
        path: None,
    }
}

impl SharedList {
    /// The list in the nested archive `archive` of its file.
    const fn inside(mut self, archive: u64) -> Self {
        self.archive = archive;
        self
    }

    /// The list as a resource: its virtual block is the whole entry.
    const fn resource(mut self) -> Self {
        self.resource = true;
        self
    }

    const fn at(mut self, path: &'static str) -> Self {
        self.path = Some(path);
        self
    }
}

/// The lists built from s21 parts, in the order they are edited.
pub static SHARED: [SharedList; 6] = [
    list_of(PartKind::Models, "levels.rpf", 0x9276_9c31_50ab_96c9).inside(0x3a60_648d_1ead_df1e),
    list_of(PartKind::Walk, "navmeshes.rpf", 0x9cb6_b7b0_81fc_d2d2)
        .inside(0xf657_f298_53e6_56af)
        .resource(),
    list_of(PartKind::Tints, "common.rpf", 0x2479_39e0_c7e0_3c72),
    list_of(PartKind::Rig, "anim.rpf", 0x27b4_0c11_f3f0_4259),
    list_of(PartKind::Rims, "levels.rpf", 0xa95e_3468_b8ac_9fca).inside(0xa823_0400_7614_c489),
    list_of(PartKind::Handling, "data.rpf", 0xffa8_4d3f_6db6_3be3)
        .at("data.rpf/data/vehiclehandling.zmt"),
];

/// An entry a car replaces whole, by (file, archive, key): its rows (the whole entry, or a diff of
/// the stock one), the car.
type Whole = BTreeMap<(String, u64, u64), (RowSet, String)>;

/// What the cars give the shared tables, gathered.
#[derive(Default)]
struct Given {
    frags: Vec<Fragment>,
    names: Vec<String>,
    /// Rows appended to the car list's other lists (an OASIS independent car's startup records).
    content: Vec<Append>,
    /// Rows appended to class sheets, by the sheet's name (`vehicles_cars_coupe`).
    sheets: BTreeMap<String, Vec<Append>>,
    parts: BTreeMap<PartKind, Vec<RowSet>>,
    whole: Whole,
}

/// `x` put at the end of `l`, unless `l` has it already.
fn once<T: PartialEq + Clone>(l: &mut Vec<T>, x: &T) {
    if !l.contains(x) {
        l.push(x.clone());
    }
}

impl Given {
    fn add(&mut self, car: &Car, log: &mut Vec<String>) {
        // the rows s21 has an encoding for: its register and parts
        let mut own = crate::ir::s21::parts(car);
        if let Some(g) = &car.glow {
            log.push(format!("{}: {}", car.id, with_glow(g, &mut own.parts)));
        }
        self.frags.extend(own.register);
        for (kind, b) in own.parts {
            let l = self.parts.entry(kind).or_default();
            if !l.contains(&b) {
                l.push(b);
            }
        }
        for t in &car.shared {
            match (&t.table, &t.rows) {
                (TableId::Content, RowSet::Names(n)) => self.names.extend(n.iter().cloned()),
                (TableId::Content, RowSet::PsinAppend(a)) => once(&mut self.content, a),
                (TableId::ClassSheet(sheet), RowSet::PsinAppend(a)) => {
                    once(self.sheets.entry(sheet.clone()).or_default(), a);
                }
                (
                    TableId::Entry { file, archive, key },
                    rows @ (RowSet::Whole { .. } | RowSet::Diff { .. }),
                ) => {
                    let at = (file.clone(), *archive, *key);
                    match self.whole.get(&at) {
                        Some((r, first)) if r != rows => log.push(format!(
                            "{file}/{key:016x}: {} gives it otherwise than {first}, which is kept",
                            car.id
                        )),
                        Some(_) => {}
                        None => {
                            self.whole.insert(at, (rows.clone(), car.id.to_string()));
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// The car's models fragments (in `parts`) with the points of light `g` in its model item; the
/// line for the log.
fn with_glow(g: &Glow, parts: &mut [(PartKind, RowSet)]) -> String {
    let models = (parts.iter_mut()).filter_map(|(k, rows)| match rows {
        RowSet::PsinAppend(a) if *k == PartKind::Models => Some(a),
        _ => None,
    });
    for a in models {
        match glow::apply(a, g) {
            Ok(Some(with)) => {
                *a = with;
                return format!(
                    "points of light: {} added for {} lamps in the car's model item",
                    g.points.len(),
                    g.bars.len()
                );
            }
            Ok(None) => {}
            Err(e) => return format!("points of light: left out, nothing touched; {e}"),
        }
    }
    format!(
        "points of light: left out; no models part of the car holds the item of the model {:016x}",
        g.model
    )
}

/// The edits of the game's shared tables with `cars`' rows (priority order).
///
/// The register with every car's records, the car list with their names, the lists with their
/// parts, the entries they replace whole or change by a diff (the first car's, when two differ).
/// Rows of other encodings are not edits: vicerpf patches, entries replaced whole by their path
/// and labels go with them ([`Merged::add`]). Lines for the log.
#[must_use]
pub fn merge(cars: &[Car], log: &mut Vec<String>) -> Merged {
    let mut given = Given::default();
    for car in cars {
        given.add(car, log);
    }
    let Given {
        frags,
        names,
        content,
        sheets,
        parts,
        whole,
    } = given;
    let mut out = Vec::new();
    if !frags.is_empty() || !names.is_empty() {
        out.push(register_edit(frags));
    }
    if !names.is_empty() || !content.is_empty() {
        out.push(content_edit(names, content));
    }
    out.extend(
        sheets
            .into_iter()
            .map(|(sheet, rows)| sheet_edit(&sheet, rows)),
    );
    out.extend(list_edits(&parts));
    out.extend(
        whole
            .into_iter()
            .filter_map(|((file, archive, key), (rows, _))| {
                let at = Target {
                    file,
                    archive,
                    key,
                    path: None,
                };
                whole_edit(at, rows)
            }),
    );
    let mut merged = Merged {
        edits: out,
        ..Merged::default()
    };
    for car in cars {
        merged.add(&car.shared);
    }
    merged
}

/// The edit of the car list: the rows appended to its lists (`appends`), then the cars' `names`.
fn content_edit(names: Vec<String>, appends: Vec<Append>) -> Edit {
    Edit {
        at: Target {
            file: PACKS.to_owned(),
            archive: SHEETS,
            key: CONTENT,
            path: Some(format!("{SHEETS_PATH}/vehiclecontent.zmt")),
        },
        virt: Virt::Same,
        apply: Box::new(move |b: &[u8]| {
            // the appends first: each wants its list's items at their block's end, where the
            // names' merge moves the lists it grows
            if appends.is_empty() {
                lists::merge(b, &names)
            } else {
                let appended = lists::psin_append(b, &appends)?;
                lists::merge(&appended, &names)
            }
        }),
    }
}

/// The edit appending `rows` to the class sheet `sheet` (`vehicles_cars_coupe`): found by its
/// name, in whichever archive of the game holds it.
fn sheet_edit(sheet: &str, rows: Vec<Append>) -> Edit {
    Edit {
        at: Target {
            file: String::new(),
            archive: 0,
            key: name_hash(sheet),
            path: Some(format!("{STREAM}{sheet}.zmt")),
        },
        virt: Virt::Same,
        apply: Box::new(move |b: &[u8]| lists::psin_append(b, &rows)),
    }
}

/// The edit putting `rows` in the entry `at`: the whole entry, or a diff applied to the stock one.
/// `None` for rows of another encoding.
fn whole_edit(at: Target, rows: RowSet) -> Option<Edit> {
    let (apply, virt) = match rows {
        RowSet::Whole { bytes, virt } => {
            let apply: Apply = Box::new(move |_: &[u8]| Ok(bytes.to_vec()));
            (apply, virt)
        }
        RowSet::Diff { diff, virt } => {
            let apply: Apply = Box::new(move |stock: &[u8]| s21build::apply_diff(&diff, stock));
            (apply, virt)
        }
        _ => return None,
    };
    Some(Edit {
        at,
        virt: if virt > 0 {
            Virt::Given(virt)
        } else {
            Virt::Same
        },
        apply,
    })
}

/// The edit adding `frags` (`S21REG01` fragments, priority order) to the game's register.
#[must_use]
fn register_edit(frags: Vec<Fragment>) -> Edit {
    Edit {
        at: Target {
            file: PACKS.to_owned(),
            archive: SHEETS,
            key: REGISTER,
            path: Some(format!("{SHEETS_PATH}/{}.zmt", catalogue::NAME)),
        },
        virt: Virt::All,
        apply: Box::new(move |b: &[u8]| register::merge(b, &frags)),
    }
}

/// The tints with the cars' items (s21build `main.rs`): the stock lines without their
/// indentation, the cars' items after the last. Of another size than the game's, they go in
/// `common.rpf` rebuilt whole (`copies.rs`).
fn tints(own: &[u8], parts: &[String]) -> Result<Vec<u8>, s21build::Error> {
    lists::tints_merge(&lists::tints_unindented(own), parts)
}

/// The rows of `rows` `get` takes, in their order.
fn of<T>(rows: &[RowSet], get: impl Fn(&RowSet) -> Option<T>) -> Vec<T> {
    rows.iter().filter_map(get).collect()
}

/// The shared lists with the cars' parts (s21build `main.rs`): each list the parts of its kind.
fn list_edits(parts: &BTreeMap<PartKind, Vec<RowSet>>) -> Vec<Edit> {
    let mut out = Vec::new();
    for s in &SHARED {
        let Some(l) = parts.get(&s.kind) else {
            continue;
        };
        let apply: Apply = match s.kind.how() {
            Merge::Walk => {
                let l = of(l, |r| {
                    if let RowSet::Walk(w) = r {
                        Some(*w)
                    } else {
                        None
                    }
                });
                Box::new(move |b: &[u8]| register::walk_merge(b, &l))
            }
            Merge::Rig => {
                let l = of(l, |r| {
                    if let RowSet::RigItems(i) = r {
                        Some(i.clone())
                    } else {
                        None
                    }
                });
                Box::new(move |b: &[u8]| lists::rig_merge(b, &l))
            }
            Merge::Psin => {
                let l = of(l, |r| {
                    if let RowSet::PsinAppend(a) = r {
                        Some(a.clone())
                    } else {
                        None
                    }
                });
                Box::new(move |b: &[u8]| lists::psin_append(b, &l))
            }
            Merge::Tints => {
                let l = of(l, |r| {
                    if let RowSet::Tints(t) = r {
                        Some(t.clone())
                    } else {
                        None
                    }
                });
                Box::new(move |b: &[u8]| tints(b, &l))
            }
        };
        out.push(Edit {
            at: Target {
                file: s.file.to_owned(),
                archive: s.archive,
                key: s.key,
                path: s.path.map(str::to_owned),
            },
            virt: if s.resource { Virt::All } else { Virt::Same },
            apply,
        });
    }
    out
}

/// What every kept new car shares: the game's tables with all of them, and the room for them.
#[derive(Debug, Default)]
pub struct Shared {
    /// Files for the VISE package.
    pub staged: Vec<Staged>,
    /// The same tables as byte ranges of the game's files (only tables whose decoded size stays
    /// the same; `rechunk.rs`), for the package's `ranges/` (`Session::ranges_in_package`): no
    /// game file is staged whole with them.
    pub serve: Vec<Serve>,
    pub log: Vec<String>,
    /// The vehicle catalogue decoded, when s21 cars changed it: the package builds car copies'
    /// rows over it, so both go in one table ([`crate::write::catalogue::Stock::over`]).
    pub catalogue: Option<Vec<u8>>,
    /// Game files rebuilt whole, their table changed: staged in place of their byte ranges only
    /// when the host turned the game's signature check off (`Session::unsigned`).
    pub unsigned: Vec<Unsigned>,
    /// The add-ons whose catalogue rows these tables hold: the s21 cars'.
    pub rows: Vec<String>,
}

/// A game file rebuilt whole ([`crate::game::Archives::rebuild_file`]).
#[derive(Debug, Clone)]
pub struct Unsigned {
    /// The game file (`common.rpf`).
    pub file: String,
    /// Where it is, and its path in the package (`overrides/g/common.rpf`).
    pub staged: Staged,
}

/// Errors of the new cars' shared tables.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Car(#[from] carcopy::Error),
    #[error("{0}")]
    Archives(#[from] game::Error),
    #[error("{0}")]
    Pool(#[from] gameconfig::Error),
    #[error("{0}")]
    Czft(#[source] czft::Error),
    /// The game's table a pack's copy grows does not read.
    #[error("the game's: {0}")]
    Stock(#[source] carcopy::Error),
    /// A pack's copy of a table is not the game's with rows appended.
    #[error("{0}")]
    Rows(#[source] s21build::Error),
}

type R<T> = Result<T, Error>;

/// Files by their path in the package.
pub type Files = BTreeMap<String, Vec<u8>>;

/// The package folder the shared files go in.
const FOLDER: &str = "_shared";
/// Largest game file rebuilt whole when entries in it outgrow their room (`common.rpf`, with the
/// tints list that has no name to stage it by, is 6.6 MB).
const WHOLE_MAX: u64 = 64 << 20;
/// The game folder's mount under vise-vfs `overrides/` (`g:/common.rpf`).
const GAME_MOUNT: &str = "g";
/// Where the shared tables' cache keeps the stamp of their inputs.
pub const STAMP: &str = ".inputs";
/// Where it keeps the byte ranges (`<file>@<offset hex>`) and its log lines.
pub const SERVE: &str = ".serve";
pub const LOG: &str = ".log";
/// Where it keeps the game files rebuilt whole ([`Shared::unsigned`]), by their path in the
/// package.
pub const UNSIGNED: &str = ".unsigned";
/// Where it keeps [`Shared::catalogue`].
pub const CATALOGUE: &str = ".catalogue";

/// The game file a package path stages whole, rebuilt (`overrides/g/common.rpf`: `common.rpf`).
#[must_use]
pub fn whole_file(rel: &str) -> Option<&str> {
    rel.strip_prefix(crate::write::package::OVERRIDES)?
        .strip_prefix('/')?
        .strip_prefix(GAME_MOUNT)?
        .strip_prefix('/')
}

/// A game entry changed: (archive, entry, new decoded bytes).
pub type Changed = (usize, Entry, Vec<u8>);

/// The room the new cars need in the vehicle model pool.
#[derive(Debug, Clone, Copy)]
pub struct Room {
    /// The models they add.
    pub added: usize,
    /// Whether a car's `valet.ini` adds roofs (`valet::raise_roofs`).
    pub roofs: bool,
}

/// The shared files by their path in the package, and the game entries they change.
///
/// `cars` (the s21 cars', a pack's staged handling rows, the car copies', in that order) merged
/// into the game's tables, those vise-vfs merges handed to it, and the vehicle model pool raised
/// for the `room` they need. Lines for the log.
///
/// # Errors
/// The tables or the pool can't be changed.
pub fn tables(
    game: &mut Game,
    cars: &[Car],
    room: Room,
    log: &mut Vec<String>,
) -> R<(Files, Vec<Changed>)> {
    let mut files = BTreeMap::new();
    let mut changed = if cars.is_empty() {
        Vec::new()
    } else {
        let merged = merge(cars, log);
        let i = carcopy::install_merged(game, cars, merged)?;
        log.extend(i.left_out);
        let mut handed = to_vise(game, cars, log);
        for (name, b) in i.tables {
            if !handed.serves(&name) {
                files.insert(staged_path(&name), b);
            }
        }
        files.append(&mut handed.files);
        files.append(&mut by_path(&handed, i.overrides, log));
        i.changed
    };
    let Room { added, roofs } = room;
    if added > 0 || roofs {
        let (path, a, e, mut raised, from) = pool(game, added)?;
        if added > 0 {
            log.push(format!(
                "{}: {} pool {from} -> {}, for {added} added models",
                gameconfig::NAME,
                gameconfig::VEHICLE_POOL,
                from.saturating_add(u32::try_from(added).unwrap_or(u32::MAX)),
            ));
            log.push(gameconfig::raise_fragments(&mut raised));
        }
        if roofs {
            log.push(valet::raise_roofs(&mut raised));
        }
        let loose = game::loose(&e, &raised)?;
        let name = path.rsplit('/').next().unwrap_or(&path);
        files.insert(staged_path(name), loose.clone());
        files.insert(
            format!("{}/platform/{path}", crate::write::package::OVERRIDES),
            loose,
        );
        changed.push((a, e, raised));
    }
    Ok((files, changed))
}

/// The handling rows of a pack's copy of the game's handling list, as an `S21PSIN1` fragment.
///
/// The copy (`pack`) is the one its plugin puts in place: the V Cars packs', the game's with every
/// car of the packs appended; the fragment appends those rows.
///
/// # Errors
/// The game's handling list does not read, or `pack` is not it with rows appended.
pub fn staged_rows(game: &mut Game, pack: &[u8]) -> R<TableRows> {
    let (_, stock) = game.stock_forms(newcar::HANDLING)?;
    let table = Against {
        stock: &stock,
        pack,
    };
    czft::handling_rows(table).map_err(Error::Czft)
}

/// The rows a pack's copy of the game's table at `path` (`pack`, the game's with rows appended:
/// an OASIS independent car's content list, handling table and class sheet) appends, as the
/// `S21PSIN1` fragment that appends them.
///
/// # Errors
/// The game's table does not read, or `pack` is not it with rows appended.
pub fn appended_rows(game: &mut Game, path: &str, pack: &[u8]) -> R<Append> {
    let (_, stock) = game.stock_forms(path).map_err(Error::Stock)?;
    let table = Against {
        stock: &stock,
        pack,
    };
    psin_fragment(table).map_err(Error::Rows)
}

/// The path in the package of a file `name` staged with the shared tables.
#[must_use]
pub fn staged_path(name: &str) -> String {
    format!("stream/{FOLDER}/{name}")
}

/// The tables vise-vfs merges at its start, as rows rather than whole; the register as one fragment.
fn to_vise(game: &mut Game, cars: &[Car], log: &mut Vec<String>) -> vise::Tables {
    let mut handed = vise::tables(cars, &mut |at: Located<'_>| entry_ext(game, at));
    log.append(&mut handed.left);
    if let Some(frags) = handed.register.take() {
        let one = if frags.is_empty() {
            Ok(None)
        } else {
            register::combine(&frags).map(Some)
        };
        match one {
            Ok(fragment) => handed.hand_register(fragment.as_ref()),
            Err(e) => log.push(format!(
                "shared tables: register not merged by vise-vfs; {e}"
            )),
        }
    }
    if !handed.merged.is_empty() {
        log.push(format!(
            "shared tables: {} merged by vise-vfs from {}/{}",
            handed.merged.join(", "),
            vise::DIR,
            vise::MANIFEST
        ));
    }
    handed
}

/// The tables staged by their path under the package's `overrides/`, but for those vise-vfs merges.
///
/// It serves its merged table at the same path (`handling`: `platform/data/vehiclehandling.zmt`,
/// from `mods/.vise_cache/table-paths/`, the first `overrides/` root; VISE 1.2.5, #686), so a
/// whole copy there is not shipped.
///
/// The language tables (`<language>_final.rpf/global`) stay whole, with one log line: VISE has no
/// merge of text labels (`VISE::_SET_TEXT_LABEL` changes only labels a table has), so of two
/// packages' copies of one, one is read.
pub fn by_path(handed: &vise::Tables, overrides: Files, log: &mut Vec<String>) -> Files {
    let mut out = Files::new();
    let mut languages = 0;
    for (rel, b) in overrides {
        let nested = rel.contains(".rpf/");
        languages += usize::from(nested);
        if !nested && handed.serves(&rel) {
            log.push(format!(
                "{rel}: not staged whole by its path; vise-vfs serves its merge there"
            ));
        } else {
            out.insert(format!("{}/{rel}", crate::write::package::OVERRIDES), b);
        }
    }
    if languages > 0 {
        log.push(format!(
            "text tables of {languages} languages: staged whole; VISE merges no text labels, so another package's copy of one replaces these names"
        ));
    }
    out
}

/// The type (extension) of the game's entry `at`, when its file has one entry by that key and it is
/// in the nested archive `at` names.
fn entry_ext(game: &mut Game, at: Located<'_>) -> Option<String> {
    let t = game.archives_mut();
    let (a, e) = t.find(at.file, at.key).ok()?;
    let label = t.label(a);
    let inside = if at.archive == 0 {
        !label.contains('/')
    } else {
        label.ends_with(&format!("/{:016x}", at.archive))
    };
    if !inside {
        return None;
    }
    let ty = e.ty?;
    t.ext(ty).map(str::to_owned)
}

/// The game's `data/gameconfig` with the vehicle model pool raised by `added`: (its path in
/// `data.rpf` with the extension, archive, entry, raised bytes, stock size).
fn pool(game: &mut Game, added: usize) -> R<(String, usize, Entry, Vec<u8>, u32)> {
    let t = game.archives_mut();
    let (a, e) = t.find(gameconfig::ARCHIVE, name_hash(gameconfig::NAME))?;
    let ext = e.ty.and_then(|ty| t.ext(ty)).unwrap_or("zmt").to_owned();
    let mut bytes = t.read_entry(a, &e)?;
    let (_, stock) = gameconfig::vehicle_pool(&bytes)?;
    let size = stock.saturating_add(u32::try_from(added).unwrap_or(u32::MAX));
    gameconfig::raise_vehicle_pool(&mut bytes, size)?;
    Ok((format!("{}.{ext}", gameconfig::NAME), a, e, bytes, stock))
}

/// The vehicle catalogue among `changed`, decoded.
#[must_use]
pub fn catalogue_of(changed: &[Changed]) -> Option<Vec<u8>> {
    let key = name_hash(catalogue::NAME);
    changed
        .iter()
        .find(|(_, e, _)| e.name == key)
        .map(|(_, _, b)| b.clone())
}

/// `changed` as byte ranges into `out`, or a log line why not.
///
/// The ranges go to vise-vfs `ranges/`, over the stock bytes: no game file is staged whole with
/// them. Returns the game files, up to `WHOLE_MAX`, with an entry that does not fit its room
/// rebuilt whole with all of theirs, by their path in the package ([`Shared::unsigned`]).
pub fn ranges(game: &Game, game_dir: &Path, changed: Vec<Changed>, out: &mut Shared) -> Files {
    // each top-level archive's changes, and whether one of them does not fit its room
    let mut by_archive = ByArchive::new();
    // files with a change in a nested archive, which a rebuild of the top one would lose
    let mut nested = Vec::new();
    for (a, e, bytes) in changed {
        let rewritten = game.archives().rewrite_entry(a, &e, &bytes);
        if let Some((file, _)) = game.archives().label(a).split_once('/') {
            nested.push(file.to_owned());
        } else {
            let (all, outgrown) = by_archive.entry(a).or_default();
            *outgrown |= rewritten.is_err();
            all.push((e.clone(), bytes));
        }
        match rewritten {
            Ok((file, patches)) => {
                out.log.push(format!(
                    "{}/{:016x}: {} byte ranges",
                    game.archives().label(a),
                    e.name,
                    patches.len()
                ));
                out.serve
                    .extend(patches.into_iter().map(|(offset, bytes)| Serve {
                        file: file.clone(),
                        offset,
                        bytes: bytes.into(),
                    }));
            }
            Err(err) => out.log.push(format!("not served as byte ranges: {err}")),
        }
    }
    by_archive.retain(|a, (_, outgrown)| {
        let file = game.archives().label(*a);
        let keep = !*outgrown || !nested.iter().any(|n| n == file);
        if !keep {
            out.log.push(format!(
                "{file}: not rebuilt whole: a nested archive of it changes too"
            ));
        }
        keep
    });
    rebuilt(game, game_dir, by_archive, &mut out.log)
}

/// Each top-level archive's changed entries with their new bytes, and whether one of them does
/// not fit its room.
type ByArchive = BTreeMap<usize, (Vec<(Entry, Vec<u8>)>, bool)>;

/// The game files of the archives in `by_archive` with a change that does not fit its room, up to
/// [`WHOLE_MAX`], rebuilt whole with all their changes, by their path in the package.
fn rebuilt(game: &Game, game_dir: &Path, by_archive: ByArchive, log: &mut Vec<String>) -> Files {
    let mut out = Files::new();
    for (a, (all, outgrown)) in by_archive {
        let file = game.archives().label(a).to_owned();
        let small = game
            .files()
            .meta(&game_dir.join(&file))
            .is_ok_and(|m| m.len <= WHOLE_MAX);
        if !outgrown || !small {
            continue;
        }
        let n = all.len();
        match game.archives().rebuild_file(a, all) {
            Ok((file, bytes)) => {
                log.push(format!(
                    "{file}: rebuilt whole with {n} changed entries, loaded only with the game's signature check off"
                ));
                out.insert(
                    format!("{}/{GAME_MOUNT}/{file}", crate::write::package::OVERRIDES),
                    bytes,
                );
            }
            Err(e) => log.push(format!("{file}: not rebuilt whole: {e}")),
        }
    }
    out
}

/// `files` written under `root`, by their path in it.
pub fn write_files<'a>(root: &'a Path, files: &'a Files) -> impl Iterator<Item = Op> + 'a {
    files.iter().map(|(rel, bytes)| Op::Write {
        at: root.join(rel),
        bytes: bytes.clone().into(),
    })
}

/// The shared tables' cache into `dir`, in place of what was there: the `[tables, rebuilt]` files
/// (by their path in the package), `out`'s byte ranges, log and catalogue, and the stamp of their
/// `inputs` last.
#[must_use]
pub fn cache_ops(
    dir: &Path,
    [tables, rebuilt]: [&Files; 2],
    out: &Shared,
    inputs: &str,
) -> Vec<Op> {
    let ranges: Files = out
        .serve
        .iter()
        .map(|s| (format!("{}@{:x}", s.file, s.offset), s.bytes.to_vec()))
        .collect();
    let mut ops = vec![Op::Remove(dir.to_path_buf())];
    ops.extend(write_files(dir, tables));
    ops.extend(write_files(&dir.join(UNSIGNED), rebuilt));
    ops.extend(write_files(&dir.join(SERVE), &ranges));
    ops.push(Op::Write {
        at: dir.join(LOG),
        bytes: out.log.join("\n").into_bytes().into(),
    });
    if let Some(b) = &out.catalogue {
        ops.push(Op::Write {
            at: dir.join(CATALOGUE),
            bytes: b.clone().into(),
        });
    }
    ops.push(Op::Write {
        at: dir.join(STAMP),
        bytes: bytes::Bytes::copy_from_slice(inputs.as_bytes()),
    });
    ops
}

/// The shared `files` cached in `dir`, staged by their path in the package.
#[must_use]
pub fn staged_in(dir: &Path, files: &Files) -> Vec<Staged> {
    files
        .keys()
        .map(|rel| Staged {
            src: dir.join(rel),
            rel: rel.clone(),
        })
        .collect()
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: a car's appended rows, for the golden scenario"
)]
pub(crate) mod tests {
    use super::*;
    use crate::read::formats::s21::diff as s21_diff;

    #[test]
    fn a_diff_changes_the_stock_entry_and_a_whole_entry_takes_its_place() {
        let at = || Target {
            file: "a.rpf".into(),
            archive: 0,
            key: 1,
            path: None,
        };
        let stock = b"0123".to_vec();
        let bytes = s21build::tests::diff(&stock, 1, b"ab");
        let e = whole_edit(
            at(),
            RowSet::Diff {
                diff: s21_diff(&bytes).unwrap(),
                virt: 0,
            },
        )
        .unwrap();
        assert_eq!(e.virt, Virt::Same);
        assert_eq!((e.apply)(&stock).unwrap(), b"0ab3");
        let bytes = b"x".to_vec();
        let e = whole_edit(
            at(),
            RowSet::Whole {
                bytes: bytes.into(),
                virt: 2,
            },
        )
        .unwrap();
        assert_eq!(e.virt, Virt::Given(2));
        assert_eq!((e.apply)(&stock).unwrap(), b"x");
        assert!(whole_edit(at(), RowSet::Names(Vec::new())).is_none());
    }

    /// A car's points of light go in the models part that holds its model item, and the log says
    /// how many, or why not.
    #[test]
    fn points_of_light_go_in_the_car_s_models_part() {
        use crate::write::s21build::glow::tests::{ADDED, HEAD, OWN, bar, fragment, glow};
        let stock = crate::read::formats::s21::append(&fragment(&OWN, &[(HEAD, 0, 1)], 0)).unwrap();
        let g = glow(ADDED.to_vec(), vec![bar(HEAD, 1, 2)]);
        let mut parts = vec![
            (PartKind::Handling, RowSet::PsinAppend(stock.clone())),
            (PartKind::Models, RowSet::PsinAppend(stock.clone())),
        ];
        let line = with_glow(&g, &mut parts);
        assert!(line.contains("3 added for 1 lamps"), "{line}");
        assert_eq!(parts[0].1, RowSet::PsinAppend(stock.clone()));
        let with = glow::apply(&stock, &g).unwrap().unwrap();
        assert_eq!(parts[1].1, RowSet::PsinAppend(with));
        let other = Glow { model: 1, ..g };
        let line = with_glow(&other, &mut parts);
        assert!(line.contains("no models part"), "{line}");
        let mut refused = vec![(PartKind::Models, RowSet::PsinAppend(stock.clone()))];
        let line = with_glow(&glow(ADDED.to_vec(), vec![bar(7, 0, 1)]), &mut refused);
        assert!(line.contains("nothing touched"), "{line}");
        assert_eq!(refused[0].1, RowSet::PsinAppend(stock));
    }

    /// An `S21PSIN1` append of one more car, `bcps`, to the made-up car list's cars (block 4 at
    /// 64), as `psin_diff`'s tests build it.
    pub(crate) fn one_more() -> Append {
        let mut f = crate::ir::s21::APPEND_MAGIC.to_vec();
        for v in [1u32, 1, 1, 0, 0, 8] {
            f.extend(v.to_le_bytes());
        }
        f.extend([0u8; 8]);
        for v in [0u32, 0, 0, 0, 4, 64, 16, 1] {
            f.extend(v.to_le_bytes());
        }
        f.extend(b"bcps\0\0\0\0\0\0\0\0\0\0\0\x84");
        f.extend(0u32.to_le_bytes());
        crate::read::formats::s21::append(&f).unwrap()
    }

    /// Rows a car appends to the car list go in before the cars' names; those of a class sheet in
    /// that sheet, found by its name.
    #[test]
    fn appended_rows_of_the_car_list_and_a_class_sheet() {
        use crate::ir::{Kind, Origin, TableRows};
        use crate::write::s21build::lists::tests::car_list;
        let stock = car_list();
        let edit = content_edit(vec!["zed".to_owned()], vec![one_more()]);
        let out = (edit.apply)(&stock).unwrap();
        assert_eq!(lists::names(&out).unwrap(), ["fast", "bcps", "zed"]);
        let mut car = Car::new(
            "wrx",
            Kind::AddOn { donor: None },
            Origin {
                format: None,
                path: "p".into(),
                label: "wrx".into(),
                pack: String::new(),
            },
        );
        for table in [
            TableId::Content,
            TableId::ClassSheet("vehicles_cars_coupe".into()),
        ] {
            car.shared.push(TableRows {
                table,
                rows: RowSet::PsinAppend(one_more()),
            });
        }
        let merged = merge(&[car.clone(), car], &mut Vec::new());
        let paths: Vec<Option<&str>> = (merged.edits.iter())
            .map(|e| e.at.path.as_deref())
            .collect();
        assert_eq!(
            paths,
            [
                Some(format!("{SHEETS_PATH}/vehiclecontent.zmt").as_str()),
                Some("stream/vehicles_cars_coupe.zmt"),
            ]
        );
        let mut edits = merged.edits.into_iter();
        let content = edits.next().unwrap();
        // the same rows of two cars go in once
        let out = (content.apply)(&stock).unwrap();
        assert_eq!(lists::names(&out).unwrap(), ["fast", "bcps"]);
        let sheet = edits.next().unwrap();
        assert_eq!(sheet.at.key, name_hash("vehicles_cars_coupe"));
        let out = (sheet.apply)(&stock).unwrap();
        assert_eq!(lists::names(&out).unwrap(), ["fast", "bcps"]);
    }

    #[test]
    fn tints_take_any_size() {
        let own = b"<x>\r\n  <data>\r\n    <Item><a /></Item>\r\n  </data>\r\n</x>";
        let big = "z".repeat(own.len());
        let out = String::from_utf8(tints(own, &["<Item/>".to_owned(), big]).unwrap()).unwrap();
        assert!(out.len() > own.len());
        assert!(out.contains("<Item/>") && out.contains("\n<Item><a /></Item>"));
    }
}
