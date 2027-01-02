//! s21carloader cars built as s21build builds them, from what `read/s21cars.rs` decodes.
//!
//! Each car's new entries (its grafts with a `like`, `S21DIFF1` files applied to the game's
//! entries) as loose add-on files, with their `.like` sidecars and the texture names they need; its
//! own light preset (`valet_lights.txt`); the names of its register records; its own handling row;
//! and the rows of the entries it replaces whole. The combining logic is s21build's
//! (`s21build.rs`). FORMATS.md -> "s21carloader car".

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;
use vicerpf_cars::write::read_loose;
use vicerpf_core::rpf::Entry;

use crate::write::bikepack::{patch_path, set_handling};
use crate::write::carcopy::{self, Game, Keyed};
use crate::write::s21build::psin_diff::{Against, psin_fragment};
use crate::write::s21build::{self, register};
use crate::write::shared::{PACKS, REGISTER, SHEETS};
use crate::write::valet_lamps::{self, Presets, Request};
use autoport_ir::error::HandlingError;
use autoport_ir::files::Op;
use autoport_ir::game;
use autoport_ir::hash::name_hash;
use autoport_ir::ir::Renaming;
use autoport_ir::ir::parts::SHARED;
use autoport_ir::ir::s21::{Diff, Fragment};
use autoport_ir::ir::s21car::{self as s21, Graft, GraftFile, Over, Whole};
use autoport_ir::ir::valet::LIGHTS;
use autoport_ir::ir::{HandlingField, RowSet, TableId, TableRows};
use autoport_ir::names::PartKind;
use autoport_ir::vise::changeset::{CAR_FILES, CarFile, rename_paths};

type R<T> = Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Car(#[from] carcopy::Error),
    #[error("{0}")]
    Archives(#[from] game::Error),
    #[error("{0}")]
    S21(#[from] s21build::Error),
    /// A key of `s21car.json` is not hex.
    #[error("{0:?} is not a hex key")]
    Hex(String),
    /// An `S21DIFF1` graft names no stock entry it changes.
    #[error("{0}: a change file without the entry it changes")]
    NoStock(String),
    /// A graft's type is not one the game's index stores.
    #[error("type {0} out of range")]
    Type(u32),
    /// The car's handling values do not go in its row.
    #[error("the car's handling row: {0}")]
    Handling(#[source] HandlingError),
    /// The game's handling list did not change with the car's row in it.
    #[error("the game's handling list did not take the car's row")]
    NoHandlingRow,
    /// The game's light presets are not laid out as the car's own preset needs.
    #[error("{0}")]
    Lamps(#[source] valet_lamps::Error),
}

// What a build leaves in a car's folder: `Addons::requests` and its register records' names
// with the stamp of its inputs.
use autoport_ir::cache::s21::RECORDS;
use autoport_ir::cache::s21::REQUESTS;
use autoport_ir::cache::s21::STAMP;
use autoport_ir::ir::lamps::ARCHIVE;
use autoport_ir::ir::lamps::ENTRY;
use autoport_ir::ir::lamps::FILE;
use autoport_ir::text;
use autoport_ir::vise;
/// Where built add-on files go in a car's folder (staged under the pack's `stream/` folder).
const ADDON: &str = "addon";

/// The entry type of a model's ray-tracing tree (`pack/core_bvh4/core_bvh4.rpf`, `.zbft`).
const RAY_TRACING: u8 = 17;

/// A resource's size words: the version nibbles kept, and (system word) its top flag.
const SYS_KEEP: u32 = 0x8000_000F;
const GFX_KEEP: u32 = 0xF;

fn hex(v: &str) -> R<u64> {
    u64::from_str_radix(v, text::HEX).map_err(|_| Error::Hex(v.to_owned()))
}

fn opt_hex(v: Option<&String>) -> R<Option<u64>> {
    v.map(|v| hex(v)).transpose()
}

/// The extension the game names for entry type `ty`.
fn ext_of(game: &Game, ty: Option<u8>) -> Option<&str> {
    ty.and_then(|t| game.archives().ext(t))
}

/// A graft's bytes: its file, or its `S21DIFF1` applied to the game's entry it changes.
fn graft_bytes(game: &mut Game, g: &Graft, file: GraftFile) -> R<Vec<u8>> {
    match file {
        GraftFile::Bytes(b) => Ok(b),
        GraftFile::Diff(diff) => applied(game, g, &diff),
    }
}

/// The `S21DIFF1` `diff` of graft `g` applied to the game's entry it changes (its `from`, else its
/// `like`).
fn applied(game: &mut Game, g: &Graft, diff: &Diff) -> R<Vec<u8>> {
    let like = opt_hex(g.like.as_ref())?;
    let from = opt_hex(g.from.as_ref())?
        .or(like)
        .ok_or_else(|| Error::NoStock(g.path.clone()))?;
    let archive = opt_hex(g.from_archive.as_ref().or(g.archive.as_ref()))?.unwrap_or(0);
    let (a, e) = game.keyed(
        Keyed {
            file: &g.file,
            archive,
            key: from,
        },
        None,
    )?;
    let stock = game.archives().read_entry(a, &e)?;
    Ok(s21build::apply_diff(diff, &stock)?)
}

/// A new entry as a loose file: a resource under the `RSC8` header of its donor's size words with
/// its own sizes (as vicerpf's `graft` sets the index's), else its bytes.
///
/// # Errors
/// Its sizes do not fit the header.
pub fn loose_graft(donor: &Entry, virt: u64, bytes: &[u8]) -> R<Vec<u8>> {
    let Some([sys, gfx]) = donor.rsc else {
        return Ok(bytes.to_vec());
    };
    let len = bytes.len() as u64;
    let phys = len.checked_sub(virt).ok_or(s21build::Error::Size)?;
    let virt = u32::try_from(virt).map_err(|_| s21build::Error::Size)?;
    let phys = u32::try_from(phys).map_err(|_| s21build::Error::Size)?;
    let mut e = donor.clone();
    e.rsc = Some([(sys & SYS_KEEP) | virt, (gfx & GFX_KEEP) | phys]);
    Ok(game::loose(&e, bytes)?)
}

/// The name a new entry is known by: the graft's file stem, the car's models, or one of its sheets
/// (`<car>/<file>`); `None` when none hashes to `key`.
#[must_use]
pub fn entry_name(car: &str, g: &Graft, key: u64) -> Option<String> {
    let file = g.path.rsplit(['/', '\\']).next().unwrap_or(&g.path);
    let stem = file.split('.').next().unwrap_or(file).to_ascii_lowercase();
    let mut tries = vec![
        stem.clone(),
        car.to_owned(),
        format!("{car}_hi"),
        format!("{car}_mid"),
        format!("{car}/{stem}"),
    ];
    tries.extend(CAR_FILES.iter().map(|f| format!("{car}/{f}")));
    tries.into_iter().find(|n| name_hash(n) == key)
}

type Files = BTreeMap<String, Vec<u8>>;

/// The car's new entries.
#[derive(Debug, Default)]
pub struct Addons {
    pub files: Files,
    /// What is left out.
    pub notes: Vec<String>,
    /// The texture names their lists would name: their own `needs`, and their donor's list when no
    /// `.like` names the donor by name. A loose file carries no list, so they go in the package's
    /// `.needs` sidecars (`package::needs`).
    pub requests: Vec<u64>,
}

/// The entry graft `g` is made like: with [`Over::Loose`] its own; `None` for one another writer
/// takes (a car's entry replaced whole goes with the shared tables), or left out (noted).
fn like_of(g: &Graft, over: Over, notes: &mut Vec<String>) -> R<Option<u64>> {
    Ok(match (opt_hex(g.like.as_ref())?, over) {
        (Some(like), Over::Tables) => Some(like),
        (None, Over::Loose) => Some(hex(&g.name)?),
        (None, Over::Tables) => None,
        (Some(_), Over::Loose) => {
            notes.push(format!(
                "{}: left out, a new entry with no car to add it",
                g.path
            ));
            None
        }
    })
}

/// The models whose donor a `.like` may name by key, when its name is not known. vise-vfs finds a
/// donor by key only in a type the game looks up by 64-bit key (`stream_like.hpp`), as it
/// registers `addon/0x<key>` files only of such a type: those s21 cars stage by key.
const LIKE_BY_KEY: [&str; 2] = ["zft", "zdr"];

/// The donor a new model names in its `.like` sidecar (vise-vfs takes the donor's texture list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Like {
    /// A stock model's name.
    Named(String),
    /// Its key, for a donor whose name is not known.
    Keyed(u64),
}

impl Like {
    /// The donor of a new `.<ext>` made like the entry `key`: by name when it is a stock model's,
    /// else by key where vise-vfs takes one (`LIKE_BY_KEY`); `None` for a file no sidecar goes
    /// beside.
    #[must_use]
    pub fn of(key: u64, ext: &str) -> Option<Self> {
        let model = |kinds: &[&str]| kinds.iter().any(|k| ext.eq_ignore_ascii_case(k));
        if !model(&vise::SIDECAR_MODELS) {
            return None;
        }
        game::stock::resource_name(key, [])
            .map(Self::Named)
            .or_else(|| model(&LIKE_BY_KEY).then_some(Self::Keyed(key)))
    }

    /// The sidecar's text.
    #[must_use]
    pub fn text(&self) -> Vec<u8> {
        match self {
            Self::Named(n) => format!("{n}\n"),
            Self::Keyed(k) => format!("0x{k:016x}\n"),
        }
        .into_bytes()
    }
}

/// The name a new entry is staged by: its own ([`entry_name`]), a sheet's loose name (its bytes'
/// paths renamed), or `None` when only its key is known.
fn loose_stem(car: &str, g: &Graft, key: u64, bytes: &mut [u8]) -> Option<String> {
    entry_name(car, g, key).map(|n| {
        if let Some((_, f)) = n.split_once('/') {
            rename_paths(bytes, car);
            CarFile { car, file: f }.loose_name()
        } else {
            n
        }
    })
}

/// Whether `bytes` is the ray-tracing tree `e` of the game's archive `a` as it is: left out, as the
/// game builds a model's tree from the model when it has none, and a tree that does not match the
/// model is no use (vicerpf docs/FORMAT.md, "Ray tracing trees").
fn donor_tree(game: &Game, (a, e): (usize, &Entry), bytes: &[u8]) -> R<bool> {
    Ok(e.ty == Some(RAY_TRACING) && game.archives().read_entry(a, e)? == bytes)
}

/// The car's new entries as loose files ([`Addons`]).
///
/// From its grafts' `files` (in their order, `None` for those not taken:
/// `read::s21cars::graft_files`); with [`Over::Loose`], its stock entries replaced whole instead,
/// each made like itself.
///
/// A new model names its donor in a `.like` sidecar ([`Like`]); named, the donor's texture list
/// comes with it, so only the graft's own `needs` go in [`Addons::requests`].
///
/// # Errors
/// A key is not hex, or the game has no entry a graft is made like or from.
pub fn addons(
    game: &mut Game,
    car: &s21::Car,
    files: Vec<Option<GraftFile>>,
    over: Over,
) -> R<Addons> {
    let name = car.name.to_ascii_lowercase();
    let mut out = Addons::default();
    let mut lists: BTreeMap<usize, game::Lists> = BTreeMap::new();
    let mut by_key = Vec::new();
    for (g, file) in car.grafts.iter().zip(files) {
        let Some(like) = like_of(g, over, &mut out.notes)? else {
            continue;
        };
        let Some(file) = file else {
            continue;
        };
        let mut bytes = graft_bytes(game, g, file)?;
        let ty =
            g.ty.map(|t| u8::try_from(t).map_err(|_| Error::Type(t)))
                .transpose()?;
        let archive = opt_hex(g.archive.as_ref())?.unwrap_or(0);
        let (a, donor) = game.keyed(
            Keyed {
                file: &g.file,
                archive,
                key: like,
            },
            ty,
        )?;
        if donor_tree(game, (a, &donor), &bytes)? {
            out.notes.push(format!(
                "{}: left out, its donor's ray-tracing tree as it is",
                g.path
            ));
            continue;
        }
        let ext = ext_of(game, ty.or(donor.ty)).map(str::to_owned);
        let sidecar = ext
            .as_deref()
            .filter(|_| over == Over::Tables)
            .and_then(|e| Like::of(like, e));
        let listed = match lists.entry(a) {
            std::collections::btree_map::Entry::Occupied(l) => l.into_mut(),
            std::collections::btree_map::Entry::Vacant(v) => v.insert(game.archives().lists(a)?),
        };
        let donor_list = listed
            .get(&(donor.name, donor.ty))
            .filter(|_| !matches!(sidecar, Some(Like::Named(_))));
        let needs = g.needs.iter().map(|n| hex(n)).collect::<R<Vec<u64>>>()?;
        for n in donor_list.into_iter().flatten().chain(&needs) {
            if !out.requests.contains(n) {
                out.requests.push(*n);
            }
        }
        let Some(ext) = ext else {
            out.notes.push(format!(
                "{}: left out, the game names no extension for its type",
                g.path
            ));
            continue;
        };
        let key = hex(&g.name)?;
        let stem = loose_stem(&name, g, key, &mut bytes).unwrap_or_else(|| {
            by_key.push(g.path.as_str());
            format!("0x{key:016x}")
        });
        if let Some(l) = sidecar {
            out.files
                .insert(format!("{stem}.{ext}.{}", vise::LIKE), l.text());
        }
        out.files.insert(
            format!("{stem}.{ext}"),
            loose_graft(&donor, g.virt, &bytes)?,
        );
    }
    if !by_key.is_empty() {
        out.notes.push(format!(
            "{}: names not known, staged by key as `addon/0x<key>`",
            by_key.join(", ")
        ));
    }
    Ok(out)
}

/// The folder of a car built `over` in `out` with its add-on files: a car's new entries are add-ons
/// (`addon/`); shared grafts replace stock entries by name, at the top.
#[must_use]
pub fn addon_dir(out: &Path, over: Over) -> PathBuf {
    match over {
        Over::Loose => out.to_path_buf(),
        Over::Tables => out.join(ADDON),
    }
}

/// A car built `over` into `out`, in place of what was there: its add-on files, the texture names
/// they need, its register records' names, and the stamp of its `inputs` last.
#[must_use]
pub fn built(out: &Path, over: Over, made: &Addons, records: &[u32], inputs: &str) -> Vec<Op> {
    let addon = addon_dir(out, over);
    let mut ops = vec![Op::Remove(out.to_path_buf()), Op::Dir(addon.clone())];
    ops.extend(made.files.iter().map(|(name, bytes)| Op::Write {
        at: addon.join(name),
        bytes: bytes.clone().into(),
    }));
    let requests = made
        .requests
        .iter()
        .map(|n| format!("{n:016x}"))
        .collect::<Vec<_>>()
        .join("\n");
    let names = records
        .iter()
        .map(|n| format!("{n:08x}"))
        .collect::<Vec<_>>()
        .join("\n");
    // the stamp last: a build cut short is made again
    for (file, text) in [
        (REQUESTS, requests),
        (RECORDS, names),
        (STAMP, inputs.to_owned()),
    ] {
        ops.push(Op::Write {
            at: out.join(file),
            bytes: text.into_bytes().into(),
        });
    }
    ops
}

/// The game's light presets and their entry, read once for the cars with lamps.
#[derive(Debug)]
pub struct Lamped {
    pub entry: Entry,
    pub presets: Presets,
}

/// What a build opens once: the game, and its light presets when a car has lamps
/// (`valet_lights.txt`).
#[derive(Debug, Default)]
pub struct Opened {
    pub game: Option<Game>,
    pub presets: Option<R<Lamped>>,
}

/// The car's lights sheet as its loose file is named: `<car>_lights.zmt`.
const LIGHTS_SHEET: &str = "lights";
const SHEET_EXT: &str = "zmt";

/// The game's light presets (`am_lights_proxy.ztyp`), checked.
fn read_presets(game: &mut Game) -> R<Lamped> {
    let at = Keyed {
        file: FILE,
        archive: ARCHIVE,
        key: ENTRY,
    };
    let (a, entry) = game.keyed(at, None)?;
    let bytes = game.archives().read_entry(a, &entry)?;
    let presets = Presets::parse(bytes).map_err(Error::Lamps)?;
    Ok(Lamped { entry, presets })
}

/// Gives the car of `want` its own light preset: the preset file among `made`'s files, the rows
/// of its lights sheet there pointed at it (`write/valet_lamps.rs`). Lines in `made.notes`.
pub fn own_lamps(
    game: &mut Game,
    presets: &mut Option<R<Lamped>>,
    want: Request<'_>,
    made: &mut Addons,
) {
    let said = match presets.get_or_insert_with(|| read_presets(game)) {
        Ok(lamped) => lamp_files(lamped, want, &mut made.files),
        Err(e) => vec![format!(
            "left out; the game's light presets ({}): {e}",
            FILE
        )],
    };
    made.notes
        .extend(said.into_iter().map(|l| format!("{LIGHTS}: {l}")));
}

/// [`own_lamps`] with the presets read: what it did, for the car's notes.
#[must_use]
pub fn lamp_files(lamped: &Lamped, want: Request<'_>, files: &mut Files) -> Vec<String> {
    let car = want.car.to_ascii_lowercase();
    let sheet = format!(
        "{}.{SHEET_EXT}",
        CarFile {
            car: &car,
            file: LIGHTS_SHEET,
        }
        .loose_name()
    );
    let Some(file) = files.get_mut(&sheet) else {
        return vec![format!("left out; the car has no {sheet} of its own")];
    };
    let head = match read_loose(file) {
        Ok((_, body)) => file.len() - body.len(),
        Err(e) => return vec![format!("left out; {sheet}: {e:#}")],
    };
    let made = match valet_lamps::apply(&lamped.presets, want, &mut file[head..]) {
        Ok(m) => m,
        Err(e) => return vec![format!("left out; {sheet}: {e}")],
    };
    let mut said = made.lines;
    if let Some(ztyp) = made.file {
        let virt = ztyp.len() as u64;
        match loose_graft(&lamped.entry, virt, &ztyp) {
            Ok(loose) => {
                let name = valet_lamps::file_name(&car);
                files.insert(format!("{name}.{}", valet_lamps::EXT), loose);
            }
            Err(e) => said = vec![format!("left out; {e}")],
        }
    }
    said
}

/// The names of the records the car's register `fragment` adds, by the game's register schemas;
/// none without one.
///
/// # Errors
/// As [`fragment_names`].
pub fn record_names(game: &mut Game, fragment: Option<&Fragment>) -> R<Vec<u32>> {
    fragment.map_or_else(|| Ok(Vec::new()), |f| fragment_names(game, f))
}

/// The own handling row of `car`: its donor's cloned under its name (`car copy`) with `fields` set,
/// as the `S21PSIN1` fragment that appends it to the game's handling list (s21 part `handling`).
///
/// # Errors
/// The donor can't be copied, a field does not go in, the list does not take the row, or the list
/// with it is not the game's with a row appended.
pub fn handling_rows(game: &mut Game, car: Renaming<'_>, fields: &[HandlingField]) -> R<TableRows> {
    let mut files = carcopy::copy(game, car, None)?.files;
    set_handling(&mut files, fields).map_err(Error::Handling)?;
    // only the handling patch: the rest of the copy is the s21 car's own
    let patch = files.remove(&patch_path()).ok_or(Error::NoHandlingRow)?;
    let row = TableRows {
        table: TableId::at(newcar::HANDLING),
        rows: RowSet::XmlPatch(String::from_utf8_lossy(&patch).into_owned()),
    };
    let installed = carcopy::install(game, &[], &[vec![row]], Vec::new())?;
    let key = SHARED
        .iter()
        .find(|s| s.kind == PartKind::Handling)
        .map(|s| s.key)
        .ok_or(Error::NoHandlingRow)?;
    let (a, e, with) = installed
        .changed
        .into_iter()
        .find(|(_, e, _)| e.name == key)
        .ok_or(Error::NoHandlingRow)?;
    let stock = game.archives().read_entry(a, &e)?;
    Ok(TableRows {
        table: TableId::Handling,
        rows: RowSet::PsinAppend(psin_fragment(Against {
            stock: &stock,
            pack: &with,
        })?),
    })
}

/// The game's vehicle register (`lights_and_vehicleinfo`), decoded.
///
/// # Errors
/// The game does not have it once, or it does not read.
pub fn stock_register(game: &mut Game) -> R<Vec<u8>> {
    let (a, e) = game.keyed(
        Keyed {
            file: PACKS,
            archive: SHEETS,
            key: REGISTER,
        },
        None,
    )?;
    Ok(game.archives().read_entry(a, &e)?)
}

/// The names of the records an `S21REG01` fragment adds, by the game's register schemas.
///
/// # Errors
/// The game's register or the fragment does not read.
pub fn fragment_names(game: &mut Game, fragment: &Fragment) -> R<Vec<u32>> {
    let stock = stock_register(game)?;
    let schemas = register::schemas(&stock)?;
    Ok(register::record_names(&schemas, fragment)?)
}

/// The rows of the entry a car replaces whole (`w`), by its key: a change file over another entry
/// than that one (its `from` and `from_archive`) is made whole from that entry.
///
/// # Errors
/// A key is not hex, or the game has no entry the change file is for, or other bytes.
pub fn whole(game: &mut Game, w: Whole) -> R<TableRows> {
    let Whole { graft: g, rows } = w;
    let archive = opt_hex(g.archive.as_ref())?.unwrap_or(0);
    let key = hex(&g.name)?;
    let rows = match rows {
        RowSet::Diff { diff, .. } if !over_itself(&g)? => RowSet::Whole {
            bytes: applied(game, &g, &diff)?.into(),
            virt: g.virt,
        },
        rows => rows,
    };
    Ok(TableRows {
        table: TableId::Entry {
            file: g.file,
            archive,
            key,
        },
        rows,
    })
}

/// Whether graft `g`, which replaces its entry (`name` of nested archive `archive`) whole, takes
/// its bytes from that entry itself (its `from` and `from_archive`), so its change file is that
/// entry's diff.
fn over_itself(g: &Graft) -> R<bool> {
    let archive = opt_hex(g.archive.as_ref())?.unwrap_or(0);
    let key = hex(&g.name)?;
    let from = opt_hex(g.from.as_ref())?;
    let from_archive = opt_hex(g.from_archive.as_ref())?.unwrap_or(archive);
    Ok(from == Some(key) && from_archive == archive)
}
