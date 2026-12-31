//! Valet's `valet.ini` beside an s21 car, put in the game's tables where what it asks is data.
//!
//! Valet does each in the game's memory as it runs; Autoport stages the rows a table can hold, with
//! the car's own (`s21cars.rs`), and says in the log what it leaves out and why:
//! - `[names]`: the texts, as labels of every language's `global` text table;
//! - `[gauges]`: the donor's row of the live displays' table (`data.rpf`, entry `aa7997c3187b98b9`),
//!   copied under the car's 64-bit name code, as a patch of that table;
//! - `[roof]`: the convertible roofs' pool of `data/gameconfig` raised to 64 (`copies.rs`);
//! - `[sound] like`: the engine sound, which the hosts set in the game's memory (`crate::sound`);
//! - `[dents]` and `[keep]`: the car's [`Runtime`] node, which a Luau script of the package applies
//!   with VISE alone (`write/runtime.rs`), approximately: one dent scale for the whole car, and all
//!   its pieces kept on rather than the joints named ([`runtimes`]);
//! - `valet_glow.txt`: the car's [`Glow`](crate::ir::glow::Glow) node, its points of light,
//!   which the s21 writer puts in the car's model item of its models fragment
//!   (`s21build/glow.rs`), as Valet puts them in the game's memory;
//! - the rest needs Valet's own code in the game: the catalogue item and mod shop parts (the
//!   game's item, price and unlock lists in memory), the moving spoiler, and `valet_lights.txt`.
//!
//! An s21 car's `"live_dials"` (zVipeer's cars, which his `0-zvipeer-cars.dll` lists at start) gets
//! the same row as `[gauges]`: its main model's donor's, under its main model's key.
//!
//! FORMATS.md -> "Valet (`valet.ini`)". After Valet's `src/loader/features.c` (`f_listed`,
//! `f_roofs`, `f_check_register`, `f_dents`, `f_keep`, `f_glow_file`; `dents.h` `dn_share`; H4zeyaf,
//! <https://github.com/H4zeyaf/Valet>, `d5a3df0`).

use std::fmt;
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar;

use crate::files::Files;
use crate::hash::name_hash;
use crate::ir::runtime::{Keep, Runtime};
use crate::ir::{Base, Car, RowSet, TableId, TableRows};
use crate::model::{Component, Format, Pack};
use crate::names::PatchKey;
use crate::plan::Plan;
use crate::read::formats::s21;
use crate::read::formats::text::hex64;
use crate::read::formats::valet::{self, Ask, FILE, GLOW, Item, LIGHTS, Shares, Valet};
use crate::read::game;
use crate::read::table_diff::{self, List};
use crate::write::carcopy::{self, Game, Keyed};
use crate::write::gameconfig::{self, Pool};
use crate::xml::{self, element};

/// The live displays' table: an entry of `data.rpf` known by key, its root's list of rows, and
/// the field that keys each row, a model's 64-bit name code as its bytes are stored.
pub const DIALS: u64 = 0xaa79_97c3_187b_98b9;
const DIALS_FILE: &str = "data.rpf";
const DIALS_LIST: &str = "_0x311423E5";
const DIAL_MODEL: &str = "_0x0B939623";
/// The convertible roofs' pool of `data/gameconfig` (11 in 1.0.2.1), and the room Valet makes.
pub const ROOF_POOL: u32 = 0xf9e0_c186;
pub const ROOFS: u32 = 64;
/// What ends the name of an s21 car's main model file, `<car>.zft`.
const MODEL_FILE: &str = ".zft";
/// The text table and language whose labels stand for every language's.
const TEXTS: &str = "global";
const ENGLISH: &str = "american";
/// What ends a player's file beside the car's switch, `<car>.ini`.
const INI: &str = ".ini";
/// Valet's rows of soft-body corners along the car (`dents.h` `dn_share`): about 2.4, 1.5 and 0.5 m
/// from the middle, the outer two taking the share of the ends and the inner one the middle's. One
/// dent scale for the car is their mean.
const ROWS: f32 = 3.0;
const ROWS_AT_ENDS: f32 = 2.0;

/// Why the gauges' row is not made.
#[derive(Debug)]
pub enum Error {
    Game(carcopy::Error),
    Archives(game::Error),
    /// The table does not read as vicerpf shows it.
    Vicerpf(anyhow::Error),
    Table(table_diff::Error),
    Xml(xml::Error),
    /// The table has no row of the donor.
    NoDonor(u64),
    /// The donor's row has no model code.
    NoCode,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Game(e) => write!(f, "{e}"),
            Self::Archives(e) => write!(f, "{e}"),
            Self::Vicerpf(e) => write!(f, "{e:#}"),
            Self::Table(e) => write!(f, "{e}"),
            Self::Xml(e) => write!(f, "{e}"),
            Self::NoDonor(d) => write!(f, "the table has no row of the donor {d:016x}"),
            Self::NoCode => write!(f, "the donor's row has no {DIAL_MODEL}"),
        }
    }
}

impl std::error::Error for Error {}

/// A `valet.ini` read, and which of Valet's own files are beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub valet: Valet,
    pub lights: bool,
    /// The text of `valet_glow.txt`, when it is there.
    pub glow: Option<String>,
}

/// The file of `dir` named `name` in any case.
fn named(fs: &dyn Files, dir: &Path, name: &str) -> Option<PathBuf> {
    fs.list(dir).ok()?.into_iter().find(|p| {
        p.file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    })
}

/// The `valet.ini` of the s21 car `c` (a folder: Valet reads none from a DLL), with the player's
/// `<car>.ini` beside the car's folder; `None` when it has none, an error when it names no car.
pub(crate) fn find(fs: &dyn Files, c: &Component) -> Option<Result<Found, valet::Error>> {
    if c.format != Format::S21 {
        return None;
    }
    let dir = c.path.as_path();
    let text = fs.read_string(&named(fs, dir, FILE)?).ok()?;
    let players = dir.parent().zip(dir.file_name()).and_then(|(up, car)| {
        let file = named(fs, up, &format!("{}{INI}", car.to_string_lossy()))?;
        fs.read_string(&file).ok()
    });
    Some(valet::read(&text, players.as_deref()).map(|valet| Found {
        valet,
        lights: named(fs, dir, LIGHTS).is_some(),
        glow: named(fs, dir, GLOW).and_then(|p| fs.read_string(&p).ok()),
    }))
}

/// Whether one of the s21 cars `s21` asks for room for more convertible roofs.
pub(crate) fn roofs(fs: &dyn Files, s21: &[&Component]) -> bool {
    s21.iter()
        .any(|c| matches!(find(fs, c), Some(Ok(f)) if f.valet.wants(Ask::Roof)))
}

/// The convertible roofs' pool of `data/gameconfig` (`table`) raised for Valet's `[roof]`, for the
/// log.
pub fn raise_roofs(table: &mut [u8]) -> String {
    let to = Pool {
        key: ROOF_POOL,
        size: ROOFS,
    };
    match gameconfig::raise_pool(table, to) {
        Ok(old) => format!(
            "{}: convertible roof pool {old} -> {}, for {FILE} [roof]",
            gameconfig::NAME,
            old.max(ROOFS)
        ),
        Err(e) => format!("{FILE} [roof]: left out; {e}"),
    }
}

/// A car's 64-bit name code and its donor's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Codes {
    pub car: u64,
    pub donor: u64,
}

/// A model code as the table's XML shows it: its bytes as stored, in hex.
fn shown(code: u64) -> String {
    format!("{:016x}", code.swap_bytes())
}

/// The patch of the live displays' table (`table`, as vicerpf shows it) that adds the donor's row
/// under the car's code; `None` when the car has a row already (Valet's `f_listed`).
///
/// # Errors
/// The table does not read, or has no row of the donor.
pub fn dial_patch(table: &str, codes: Codes) -> Result<Option<String>, Error> {
    let of = List {
        name: DIALS_LIST,
        key: DIAL_MODEL,
    };
    let rows = table_diff::rows(table, of).map_err(Error::Table)?;
    let (car, donor) = (shown(codes.car), shown(codes.donor));
    if rows.iter().any(|r| r.key.eq_ignore_ascii_case(&car)) {
        return Ok(None);
    }
    let row = rows
        .iter()
        .find(|r| r.key.eq_ignore_ascii_case(&donor))
        .ok_or(Error::NoDonor(codes.donor))?;
    let doc = xml::parse(row.xml).map_err(Error::Xml)?;
    let at = element(doc.root_element(), DIAL_MODEL)
        .and_then(|k| k.first_child())
        .filter(xml::Node::is_text)
        .map(|t| t.range())
        .ok_or(Error::NoCode)?;
    let mut item = row.xml.to_owned();
    item.replace_range(at, &car);
    let patch = serde_json::json!({
        (PatchKey::Patches.as_str()): [{
            (PatchKey::Xpath.as_str()): format!("/*/{DIALS_LIST}"),
            (PatchKey::Add.as_str()): item,
        }]
    });
    Ok(Some(patch.to_string()))
}

/// The game's live displays' table, as vicerpf shows it.
fn dials_xml(game: &mut Game) -> Result<String, Error> {
    let at = Keyed {
        file: DIALS_FILE,
        archive: 0,
        key: DIALS,
    };
    let (a, e) = game.keyed(at, None).map_err(Error::Game)?;
    let stock = game.archives().read_entry(a, &e).map_err(Error::Archives)?;
    newcar::xml(&stock).map_err(Error::Vicerpf)
}

/// Whether the s21 car gives its own row of the live displays' table (a `dials.s21diff`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnDials(pub bool);

/// The donor's row of the live displays' table under the car's code, for its rows; the log line.
fn dial_row(game: &mut Game, codes: Codes, own: OwnDials, out: &mut Vec<TableRows>) -> String {
    if own.0 {
        return "left out; the car's own dials table gives its row".to_owned();
    }
    match dials_xml(game).and_then(|x| dial_patch(&x, codes)) {
        Ok(Some(patch)) => {
            out.push(TableRows {
                table: TableId::Path(format!("{DIALS_FILE}/{DIALS:016x}.zmt")),
                rows: RowSet::XmlPatch(patch),
            });
            "the donor's row of the live displays copied under the car's code".to_owned()
        }
        Ok(None) => "the car has a row of the live displays already".to_owned(),
        Err(e) => format!("left out; {e}"),
    }
}

/// `[gauges]`: the row the car gets, for its rows; the log line.
fn gauges(game: &mut Game, v: &Valet, own: OwnDials, out: &mut Vec<TableRows>) -> String {
    let codes = Codes {
        car: v.code,
        donor: v.donor,
    };
    format!("[gauges]: {}", dial_row(game, codes, own, out))
}

/// The s21 car's main model key and its donor's: its model graft `<car>.zft` and that graft's
/// `like` (zVipeer's Gol G4: `94f2b19acf97833e`, like `81c17fd1616d25f4`).
fn model_codes(s: &s21::Car) -> Option<Codes> {
    let file = format!("{}{MODEL_FILE}", s.name);
    let g = s
        .grafts
        .iter()
        .find(|g| g.ty == Some(s21::MODEL_TYPE) && g.path.eq_ignore_ascii_case(&file))?;
    let like = g.like.as_deref()?;
    Some(Codes {
        car: hex64(&g.name)?,
        donor: hex64(like)?,
    })
}

/// `"live_dials"` of the s21 car `s`: the row its main model gets, for its rows; the log line.
fn live_dials(game: &mut Game, s: &s21::Car, own: OwnDials, out: &mut Vec<TableRows>) -> String {
    model_codes(s).map_or_else(
        || {
            format!(
                "left out; no model graft {}{MODEL_FILE} with a like names the car's model and its donor",
                s.name
            )
        },
        |codes| dial_row(game, codes, own, out),
    )
}

/// Whether the car's register fragment names `item`'s code.
fn registered(car: &Car, item: &Item) -> bool {
    let code = item.code.to_le_bytes();
    matches!(&car.catalogue.base, Base::Given(RowSet::Register(r)) if r.windows(code.len()).any(|w| w == code))
}

/// The lines for what needs Valet's own code in the game.
fn left_out(car: &Car, found: &Found) -> Vec<String> {
    let v = &found.valet;
    let code = "needs Valet's own code in the game";
    let mut out = Vec::new();
    if let Some(item) = &v.item {
        let why = item.fault.unwrap_or("Valet adds it to the game's item, price and unlock lists in memory (features.c f_items), which VISE does not merge");
        let check = if registered(car, item) {
            "; the car's register names it: check registering and the mod shop in the game"
        } else {
            ""
        };
        out.push(format!(
            "[item] {} ({:08x}): left out; {why}{check}",
            item.id, item.code
        ));
    }
    for p in &v.parts {
        let why = p.fault.unwrap_or("a mod shop item Valet adds as [item]'s");
        out.push(format!("[{}] {}: left out; {why}", p.section, p.id));
    }
    for (asked, what, how) in [
        (
            v.wants(Ask::Spoiler),
            "[spoiler]",
            "a spoiler turned with the speed (spoiler.h)",
        ),
        (
            found.lights,
            LIGHTS,
            "each light set as the game makes it (features.c f_made)",
        ),
    ] {
        if asked {
            out.push(format!("{what}: left out; {how} {code}"));
        }
    }
    out
}

/// `valet_glow.txt` (`text`, beside the car whose model is `model`) as the car's
/// [`Glow`](crate::ir::glow::Glow) node;
/// the log line.
fn glow(car: &mut Car, text: &str, model: u64) -> String {
    match valet::glow(text, model) {
        Ok(g) => {
            let line = format!(
                "{GLOW}: {} points of light for {} lamps, into the car's model item",
                g.points.len(),
                g.bars.len()
            );
            car.glow = Some(g);
            line
        }
        Err(e) => e.to_string(),
    }
}

/// `[dents]` as one dent scale for the whole car: the mean of Valet's rows of corners.
#[must_use]
pub fn dent_scale(shares: Shares) -> f32 {
    ROWS_AT_ENDS.mul_add(shares.ends, shares.middle) / ROWS
}

/// The [`Runtime`] node of the car `id` that `v` asks for, if any, with lines for the log.
#[must_use]
pub fn runtime(id: &str, v: &Valet) -> (Option<Runtime>, Vec<String>) {
    let mut lines = Vec::new();
    let dents = v.dents.and_then(|shares| {
        let scale = dent_scale(shares);
        let (ends, middle) = (shares.ends, shares.middle);
        if shares.taken() {
            lines.push(format!(
                "[dents]: a dent scale of {scale:.2} for the whole car, by the package's script; \
                 approximated from ends {ends:.2} and middle {middle:.2} as (2 x ends + middle) / 3"
            ));
        } else if ends < 1.0 || middle < 1.0 {
            lines.push(format!(
                "[dents]: left alone; ends {ends:.2} and middle {middle:.2} go from 0 to 1"
            ));
        }
        shares.taken().then_some(scale)
    });
    let keep = if v.wants(Ask::Keep) {
        lines.push(format!(
            "[keep]: every breakable piece of the car stays on, by the package's script; \
             approximated, Valet keeps the parts of joints {:?} only",
            v.joints
        ));
        Keep::All
    } else {
        Keep::Game
    };
    if dents.is_none() && keep == Keep::Game {
        return (None, lines);
    }
    if v.code != name_hash(id) {
        lines.push(format!(
            "[car] code {:016x} is not the name code of the model {id} ({:016x}): the script \
             looks for the vehicles of {:016x}",
            v.code,
            name_hash(id),
            v.code
        ));
    }
    let node = Runtime {
        model: v.code,
        dents,
        keep,
    };
    (Some(node), lines)
}

/// Gives the kept s21 cars of `packs` with a `valet.ini` that asks for dents or kept parts their
/// [`Runtime`] node, on the first car of each such component in `plan`. Lines for the log, each
/// `<car>: valet.ini ...`.
pub fn runtimes(fs: &dyn Files, packs: &[Pack], plan: &mut Plan) -> Vec<String> {
    let mut log = Vec::new();
    for at in plan.kept.clone() {
        let c = &packs[at.pack].components[at.component];
        let Some(Ok(found)) = find(fs, c) else {
            continue;
        };
        let Some(car) = plan.cars_mut(at).first_mut() else {
            continue;
        };
        let (node, lines) = runtime(&car.id, &found.valet);
        car.runtime = node;
        let id = &car.id;
        log.extend(lines.into_iter().map(|l| format!("{id}: {FILE} {l}")));
    }
    log
}

/// Puts what the `valet.ini` of the s21 car `s` (component `c`) asks that is data in `car`'s rows,
/// as [`add`], and the row of the live displays its `"live_dials"` asks for. Lines for the log;
/// none without either.
pub fn with_car(game: &mut Game, car: &mut Car, s: &s21::Car, c: &Component) -> Vec<String> {
    let own = OwnDials(s.grafts.iter().any(|g| {
        g.like.is_none()
            && g.file.eq_ignore_ascii_case(DIALS_FILE)
            && u64::from_str_radix(&g.name, crate::read::formats::text::HEX)
                .is_ok_and(|k| k == DIALS)
    }));
    let (mut lines, by_valet) = match find(game.files(), c) {
        None => (Vec::new(), false),
        Some(Err(e)) => (vec![format!("{}: {e}", car.id)], false),
        Some(Ok(f)) => (add(game, car, &f, own), f.valet.wants(Ask::Gauges)),
    };
    if s.live_dials {
        let line = if by_valet {
            "left out; valet.ini [gauges] gives the row".to_owned()
        } else {
            live_dials(game, s, own, &mut car.shared)
        };
        lines.push(format!("{}: live dials: {line}", car.id));
    }
    lines
}

/// Puts what `found` asks that is data in `car`'s rows; `own` says whether the car gives its own
/// row of the live displays' table. Lines for the log, each `<car>: valet.ini ...`.
pub fn add(game: &mut Game, car: &mut Car, found: &Found, own: OwnDials) -> Vec<String> {
    let v = &found.valet;
    let mut lines = Vec::new();
    if !v.texts.is_empty() {
        car.shared.push(TableRows {
            table: TableId::Text {
                language: ENGLISH.to_owned(),
                table: TEXTS.to_owned(),
            },
            rows: RowSet::Labels(v.texts.clone()),
        });
        lines.push(format!(
            "[names]: {} texts in the text tables",
            v.texts.len()
        ));
    }
    if v.wants(Ask::Gauges) {
        let mut rows = Vec::new();
        lines.push(gauges(game, v, own, &mut rows));
        car.shared.extend(rows);
    }
    if v.wants(Ask::Roof) {
        lines.push(format!(
            "[roof]: room for {ROOFS} convertible roofs in {}",
            gameconfig::NAME
        ));
    }
    if let Some(text) = &found.glow {
        lines.push(glow(car, text, v.code));
    }
    lines.extend(left_out(car, found));
    let id = car.id.clone();
    lines
        .into_iter()
        .map(|l| format!("{id}: {FILE} {l}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use vicerpf_core::hash::joaat;

    use super::*;

    /// A live displays' table as vicerpf shows it, with a row of the model `0x1122334455667788`.
    const TABLE: &str = r#"<Root><_0x311423E5><Item type="_0x69D5BF05"><_0x0B939623 hex="1">8877665544332211</_0x0B939623><_0x784A4453>28</_0x784A4453></Item></_0x311423E5></Root>"#;

    #[test]
    fn the_donor_s_dial_row_goes_in_under_the_car_s_code() {
        let codes = Codes {
            car: 0x0102_0304_0506_0708,
            donor: 0x1122_3344_5566_7788,
        };
        let patch = dial_patch(TABLE, codes).unwrap().unwrap();
        let v: serde_json::Value = serde_json::from_str(&patch).unwrap();
        let p = &v["patches"][0];
        assert_eq!(p["xpath"], "/*/_0x311423E5");
        assert_eq!(
            p["add"],
            r#"<Item type="_0x69D5BF05"><_0x0B939623 hex="1">0807060504030201</_0x0B939623><_0x784A4453>28</_0x784A4453></Item>"#
        );
        let there = Codes {
            car: codes.donor,
            donor: codes.donor,
        };
        assert!(dial_patch(TABLE, there).unwrap().is_none());
        let no_donor = Codes { car: 1, donor: 2 };
        assert!(matches!(
            dial_patch(TABLE, no_donor),
            Err(Error::NoDonor(2))
        ));
    }

    /// zVipeer's `"live_dials"` names no codes: the car's main model graft and its `like` give
    /// them; its level-of-detail models and other grafts do not.
    #[test]
    fn live_dials_take_the_main_model_and_its_donor() {
        let car = s21::read(
            r#"{"name":"golg4","live_dials":"yes","grafts":[
            {"file":"levels.rpf","name":"6ebfc6829638ca78","ty":3,"like":"52508ebc70cd3f15","path":"golg4_hi.zft"},
            {"file":"packs.rpf","name":"1a8db524424f5b02","ty":11,"like":"2af21e4cc3c2cdea","path":"golg4.zft"},
            {"file":"levels.rpf","name":"94f2b19acf97833e","ty":3,"like":"81c17fd1616d25f4","path":"GolG4.zft"}]}"#,
        )
        .unwrap();
        let codes = model_codes(&car).unwrap();
        assert_eq!(
            codes,
            Codes {
                car: 0x94f2_b19a_cf97_833e,
                donor: 0x81c1_7fd1_616d_25f4,
            }
        );
        let patch = dial_patch(
            &TABLE.replace("8877665544332211", &shown(codes.donor)),
            codes,
        )
        .unwrap()
        .unwrap();
        assert!(patch.contains(&shown(codes.car)), "{patch}");
        let no_like = s21::read(
            r#"{"name":"c","grafts":[{"file":"levels.rpf","name":"01","ty":3,"path":"c.zft"}]}"#,
        )
        .unwrap();
        assert!(model_codes(&no_like).is_none());
    }

    #[test]
    fn valet_glow_gives_the_car_its_node_or_says_why_not() {
        let c = Component::new(Format::S21, "car".into(), "Car");
        let mut car = Car::added("car", &c);
        let line = glow(&mut car, "bar 1f 0 1\npoint 1 2 3 4\n", 9);
        assert!(line.contains("1 points of light for 1 lamps"), "{line}");
        let node = car.glow.take().unwrap();
        assert_eq!(
            (node.model, node.points.len(), node.bars[0].lamp),
            (9, 1, 0x1f)
        );
        let line = glow(&mut car, "bar 1f 0 2\npoint 1 2 3 4\n", 9);
        assert!(
            car.glow.is_none() && line.contains("1f names points"),
            "{line}"
        );
    }

    #[test]
    fn roofs_raise_their_pool_and_say_so() {
        let mut d = gameconfig::tests::table(&[(ROOF_POOL, 11)]);
        let line = raise_roofs(&mut d);
        assert!(line.contains("11 -> 64"), "{line}");
        assert_eq!(gameconfig::pool(&d, ROOF_POOL).unwrap().1, ROOFS);
        let line = raise_roofs(&mut gameconfig::tests::table(&[(1, 2)]));
        assert!(line.contains("left out"), "{line}");
    }

    #[test]
    fn what_needs_valet_s_code_is_left_out_with_why() {
        let c = Component::new(Format::S21, "car".into(), "Car");
        let mut car = Car::added("car", &c);
        let code = joaat("my_item");
        car.catalogue.base = Base::Given(RowSet::Register(code.to_le_bytes().to_vec()));
        let ini = "[car]\ncode=1\n[sound]\nlike=schafters\n[item]\nid=my_item\nkit=1\ncopy=2\n\
                   [part1]\nid=hood\npart=1\ncopy=2\n[spoiler]\nparent=3\n[dents]\nprint=1\n[keep]\nprint=1";
        let found = Found {
            valet: valet::read(ini, None).unwrap(),
            lights: true,
            glow: None,
        };
        let lines = left_out(&car, &found);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines.iter().all(|l| l.contains("left out")));
        assert!(lines[0].contains("register names it"), "{}", lines[0]);
    }

    /// Valet's sample: 40% of a dent at the ends, 80% at the doors.
    #[test]
    fn dents_and_kept_parts_make_the_car_s_runtime_node() {
        let code = name_hash("sl63");
        let ini = format!(
            "[car]\ncode={code:016x}\n[dents]\nprint=66f3e931\nends=0.4\nmiddle=0.8\n\
             [keep]\nprint=66f3e931\njoints=5 17"
        );
        let (node, lines) = runtime("sl63", &valet::read(&ini, None).unwrap());
        let node = node.unwrap();
        assert_eq!(node.model, code);
        assert!((node.dents.unwrap() - 0.533).abs() < 0.001, "{node:?}");
        assert_eq!(node.keep, Keep::All);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].contains("0.53") && lines[1].contains("[5, 17]"));
        let (other, lines) = runtime("other", &valet::read(&ini, None).unwrap());
        assert!(
            other.is_some() && lines[2].contains("is not the name code"),
            "{lines:?}"
        );
        let (empty, lines) = runtime(
            "sl63",
            &valet::read("[car]\ncode=1\n[dents]\nprint=1", None).unwrap(),
        );
        assert!(empty.is_none() && lines.is_empty());
        let over = "[car]\ncode=1\n[dents]\nprint=1\nends=2\nmiddle=0.5";
        let (alone, lines) = runtime("c", &valet::read(over, None).unwrap());
        assert!(
            alone.is_none() && lines[0].contains("left alone"),
            "{lines:?}"
        );
    }

    #[test]
    fn the_s21_car_in_the_plan_gets_its_node() {
        let host = crate::files::Memory::new();
        let dir = Path::new("mods").join("sl63");
        host.put(
            &dir.join(FILE),
            b"[car]\ncode=1\n[keep]\nprint=1\njoints=5".to_vec(),
        );
        let mut c = Component::new(Format::S21, dir, "sl63");
        c.adds = vec!["sl63".to_owned()];
        let packs = [Pack {
            id: "p".into(),
            root: PathBuf::new(),
            components: vec![c],
            skipped: Vec::new(),
            errors: Vec::new(),
        }];
        let mut plan = crate::plan::plan(&packs);
        let log = runtimes(&host, &packs, &mut plan);
        let node = plan.cars(plan.kept[0])[0].runtime.unwrap();
        assert_eq!((node.model, node.dents, node.keep), (1, None, Keep::All));
        assert_eq!(log.len(), 2, "{log:?}");
        assert!(log[0].starts_with("sl63: valet.ini [keep]"), "{log:?}");
    }

    #[test]
    fn finds_the_file_in_any_case_with_the_player_s_beside_it() {
        let host = crate::files::Memory::new();
        let dir = Path::new("mods").join("mycar");
        host.put(
            &dir.join("Valet.INI"),
            b"[car]\ncode=5\n[gauges]\non=1\n[car]\ndonor=6".to_vec(),
        );
        host.put(&dir.join(LIGHTS), Vec::new());
        host.put(
            &Path::new("mods").join("MyCar.ini"),
            b"[gauges]\non=0".to_vec(),
        );
        let c = Component::new(Format::S21, dir, "mycar");
        let f = find(&host, &c).unwrap().unwrap();
        assert_eq!((f.valet.code, f.lights, f.glow), (5, true, None));
        assert!(!f.valet.wants(Ask::Gauges));
        let dll = Component::new(Format::S21Dll, "x.dll".into(), "x");
        assert!(find(&host, &dll).is_none());
        assert!(!roofs(&host, &[&c]));
    }
}
