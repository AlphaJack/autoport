//! A whole s21carloader car: the folder `mods/<name>/` and its switch `mods/<name>.dll`. Ported
//! from LCK Car Maker (`Maker.Make` in `CarCore.cs`, GPL-3.0); the files match its own.
//!
//! Compared with the Bugatti Chiron Pur Sport (`bcps` over the Vitello, 1.0.2.1), made with
//! another tool: the walk row, `handlinginfo`, `hullinfo`, `lights`, `vehicleinfostr` and the three
//! reflection shapes are byte-identical, and so are the grafts but the models' `virt`. The rest
//! is the pack's own work: its records are named from the donor's names (`BCPS_AMBIENT_STYLE_TUNER`
//! for `VITELLO_AMBIENT_STYLE_TUNER`) where LCK Car Maker 0.2 writes `<name>_<old key>`, it takes
//! another car's identity (the Thrax's name and handling; its register has the same 35 records,
//! with 539 pointer fixes against 353), and its light list is 40 points of its own in place of
//! the donor's 672. The switch differs only in its build stamps.

use std::collections::BTreeMap;

use autoport_core::ir;
use autoport_core::names::PartKind;
use autoport_core::text::lower_alnum;
use autoport_core::vise::valid;
use autoport_core::write::catalogue;

use super::donors::Donor;
use super::model::Model;
use super::register::{self, CAR, HandlingRow, Identity, Reg};
use super::sheet::Sheet;
use super::words::{h32, h64, le32};
use super::{Name, Refused, SUFFIXES, u64_at};
use autoport_core::ir::Renaming;

/// An entry of the game: the entry `entry` of the archive `archive` (0: the file itself) of the
/// game's `file`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry<'a> {
    pub file: &'a str,
    pub archive: u64,
    pub entry: u64,
}

/// Where the game's own files come from.
pub trait Game {
    /// The entry `at`, decoded; `what` names it for messages.
    ///
    /// # Errors
    /// The entry can't be read.
    fn get(&mut self, at: Entry<'_>, what: &str) -> Result<Vec<u8>, Refused>;
}

/// The entry `key` of the car sheets' archive in `packs.rpf`.
pub(super) const fn sheet_entry(key: u64) -> Entry<'static> {
    Entry {
        file: PACKS,
        archive: SHEETS,
        entry: key,
    }
}

/// The car's files, by their name in its folder.
#[derive(Debug)]
pub struct Car {
    /// The short name, the folder's and the switch's.
    pub name: String,
    /// The class the donor was found in.
    pub class: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

const LEVELS: &str = "levels.rpf";
pub(super) const PACKS: &str = "packs.rpf";
pub(super) const SHAPES: &str = "pack/core_bvh4/core_bvh4.rpf";
const NAVMESHES: &str = "navmeshes.rpf";
const COMMON: &str = "common.rpf";
pub(super) const VEHICLES: &str = "levels/americas/vehicles/";
pub(super) const SHAPE_FOLDER: &str = "_bvh";
/// The car sheets' archive in `packs.rpf`, and the game's merged register in it.
pub(super) const SHEETS: u64 = 0x323d_f7ea_46ec_4c21;
pub(super) const MERGED: u64 = 0x6c51_5f36_5f7b_df08;
/// The car files the car's record loads, `vehicleinfo` first.
pub(super) const LOADED: [&str; 5] = [
    "vehicleinfo",
    "handlinginfo",
    "lights",
    "hullinfo",
    "vehicleinfostr",
];
/// `lights` may not name its car.
const UNNAMED: &str = "lights";
/// The walk list and its 16-byte rows (the name first).
const WALK: (u64, u64) = (0xf657_f298_53e6_56af, 0x9cb6_b7b0_81fc_d2d2);
const WALK_ROW: usize = 16;
/// The paint recipes, and the car whose recipes a donor without any takes.
const TINTS: u64 = 0x2479_39e0_c7e0_3c72;
const PLAIN: &str = "blista2";
/// The compact class, whose sheet s21build adds the cars to.
pub(super) const COMPACT: &str = "vehicles_cars_compact";
/// Graft types: model, sheet, reflection shape.
const MODEL_TYPE: u32 = 3;
const SHEET_TYPE: u32 = 11;
const SHAPE_TYPE: u32 = 17;
/// The reflection shapes' virtual bytes, the same for every four-wheeled car LCK Car Maker saw.
pub(super) const SHAPE_VIRT: [usize; 3] = [352, 544, 208];
const VIRTUAL: u64 = 0x5000_0000;
const PHYSICAL: u64 = 0x6000_0000;
/// The diff's magic, and how many equal bytes end a changed run.
const DIFF: &[u8] = b"S21DIFF1";
const RUN_GAP: usize = 8;
const WORD: usize = 8;
const HALF: usize = 4;
/// The longest short name.
pub const LONGEST: usize = 15;
/// The game's class names, four-wheeled, the likeliest first.
const CLASSES: [&str; 27] = [
    "cars_super",
    "cars_sport",
    "cars_hyper",
    "cars_coupe",
    "cars_sedan",
    "cars_compact",
    "cars_muscle",
    "cars_suv",
    "cars_pickup",
    "cars_classic",
    "cars_sport-classic",
    "cars_convertible",
    "cars_luxury",
    "cars_electric",
    "cars_custom",
    "cars_off-road",
    "cars_race",
    "cars_limo",
    "cars_hearse",
    "vans",
    "taxi",
    "police",
    "security",
    "trucks",
    "utility",
    "wyman",
    "no_category",
];

struct Graft {
    file: &'static str,
    archive: u64,
    name: u64,
    ty: u32,
    like: u64,
    h32: Option<u32>,
    virt: usize,
    path: String,
}

/// Where the game keeps the model `<donor><suffix>` of `donor`, for [`Game::get`].
#[must_use]
#[doc(hidden)]
pub fn model_entry(donor: &Donor, suffix: &str) -> Entry<'static> {
    Entry {
        file: LEVELS,
        archive: h64(&format!("{VEHICLES}{}", donor.class)),
        entry: h64(&format!("{}{suffix}", donor.name)),
    }
}

/// Why the new car's name can't name a car made over the donor, if it can't.
#[must_use]
pub fn check_name(car: Renaming<'_>) -> Option<Name> {
    let Renaming { donor, name } = car;
    let first = name.chars().next();
    if !first.is_some_and(lower_alnum) {
        return Some(Name::Start);
    }
    if !name.chars().all(|c| lower_alnum(c) || c == '_') {
        return Some(Name::Letters);
    }
    if name.len() > donor.len() {
        return Some(Name::LongerThan(donor.to_owned()));
    }
    if name.len() > LONGEST {
        return Some(Name::TooLong);
    }
    if name == donor {
        return Some(Name::Donor);
    }
    None
}

pub(super) fn class_sheet(g: &mut dyn Game, class: &str) -> Result<Vec<u8>, Refused> {
    let at = Entry {
        file: LEVELS,
        archive: h64(&format!("{VEHICLES}{class}")),
        entry: h64(class),
    };
    g.get(at, &format!("the class sheet {class}"))
}

/// The class `donor` is in (`vehicles_...`) and its sheet.
///
/// # Errors
/// No class sheet reads, or none has the donor.
pub fn find_class(g: &mut dyn Game, donor: &str) -> Result<(String, Vec<u8>), Refused> {
    let (mut why, mut read) = (None, 0);
    for c in CLASSES.map(|c| format!("vehicles_{c}")) {
        match class_sheet(g, &c) {
            Ok(d) => {
                read += 1;
                if Sheet::new(&d)?.has(donor)? {
                    return Ok((c, d));
                }
            }
            Err(e) => why = why.or(Some(Box::new(e))),
        }
    }
    Err(if read == 0 {
        Refused::NoSheet(why)
    } else {
        Refused::NoClass(donor.to_owned())
    })
}

/// The FNV-1a hash s21build checks a diff's stock bytes with.
#[must_use]
pub fn fnv(b: &[u8]) -> u64 {
    const BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    b.iter()
        .fold(BASIS, |h, x| (h ^ u64::from(*x)).wrapping_mul(PRIME))
}

/// A file of the game, as the game has it and as the car changes it (the same length).
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    pub old: &'a [u8],
    pub now: &'a [u8],
}

/// `change` as an `S21DIFF1`: its new bytes over its old ones.
///
/// # Errors
/// The lengths differ.
#[expect(clippy::many_single_char_names, reason = "LCK Car Maker's names")]
pub fn diff(change: Change<'_>) -> Result<Vec<u8>, Refused> {
    let Change { old, now } = change;
    if old.len() != now.len() {
        return Err(Refused::Length);
    }
    let mut o = DIFF.to_vec();
    o.extend_from_slice(&(old.len() as u64).to_le_bytes());
    o.extend_from_slice(&fnv(old).to_le_bytes());
    let (mut c, mut n) = (Vec::new(), 0);
    let mut i = 0;
    while i < old.len() {
        if old[i] == now[i] {
            i += 1;
            continue;
        }
        let (mut e, mut last) = (i, i);
        while e < old.len() && e - last < RUN_GAP {
            if old[e] != now[e] {
                last = e;
            }
            e += 1;
        }
        let len = last - i + 1;
        c.extend_from_slice(&le32(i));
        c.extend_from_slice(&le32(len));
        c.extend_from_slice(&now[i..=last]);
        n += 1;
        i = last + 1;
    }
    o.extend_from_slice(&le32(n));
    o.extend_from_slice(&le32(0));
    o.extend_from_slice(&c);
    Ok(o)
}

/// The donor's walk row under the new car's name.
fn walk(list: &[u8], car: Renaming<'_>) -> Option<Vec<u8>> {
    let k = h64(car.donor);
    list.as_chunks::<WALK_ROW>()
        .0
        .iter()
        .find(|r| u64_at(r.as_slice(), 0).is_ok_and(|v| v == k))
        .map(|r| {
            let mut r = r.to_vec();
            r[..WORD].copy_from_slice(&h64(car.name).to_le_bytes());
            r
        })
}

/// The donor's paint recipes under the new car's name, its own styles under their new names.
///
/// # Errors
/// The list is not laid out as expected, or the donor shares its recipes.
pub fn tints(
    list: &str,
    car: Renaming<'_>,
    renamed: &BTreeMap<u32, String>,
) -> Result<Option<Vec<u8>>, Refused> {
    const START: &str = "<recipeCombinations>";
    const END: &str = "</tints>";
    const ITEM: (&str, &str) = ("<Item>", "</Item>");
    const VEHICLE: (&str, &str) = ("<vehicleName>", "</vehicleName>");
    let Renaming { donor, name } = car;
    let unlaid = || Refused::TintsUnlaid;
    let want = format!("{}{donor}{}", VEHICLE.0, VEHICLE.1);
    let Some(at) = list.to_ascii_lowercase().find(&want.to_ascii_lowercase()) else {
        return Ok(None);
    };
    let s = list[..=at]
        .rfind(START)
        .and_then(|s| list[..s].rfind(ITEM.0))
        .ok_or_else(unlaid)?;
    let e = list[at..]
        .find(END)
        .map(|e| e + at)
        .and_then(|e| list[e..].find(ITEM.1).map(|i| i + e + ITEM.1.len()))
        .ok_or_else(unlaid)?;
    let (mut o, mut cars) = (String::new(), 0);
    for l in list[s..e].split('\n') {
        let mut x = l.trim().to_owned();
        if x.is_empty() {
            continue;
        }
        if x.starts_with(VEHICLE.0) {
            if !x.eq_ignore_ascii_case(&want) {
                return Err(Refused::SharedTints(donor.to_owned()));
            }
            x = format!("{}{name}{}", VEHICLE.0, VEHICLE.1);
            cars += 1;
        } else if let Some(inner) = x
            .strip_prefix(ITEM.0)
            .and_then(|v| v.strip_suffix(ITEM.1))
            .filter(|v| !v.is_empty())
            && let Some(to) = renamed.get(&h32(inner))
        {
            x = format!("{}{to}{}", ITEM.0, ITEM.1);
        }
        o.push_str(&x);
        o.push_str("\r\n");
    }
    if cars == 0 {
        return Err(unlaid());
    }
    Ok(Some(
        o.chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect(),
    ))
}

/// `d` with every 64-bit hash of the donor's name on a 4-byte line made the new car's, and how
/// many.
pub(super) fn swapped(d: &mut [u8], car: Renaming<'_>) -> usize {
    let (was, now) = (h64(car.donor), h64(car.name));
    let mut hits = 0;
    let mut i = 0;
    while i + WORD <= d.len() {
        if u64_at(d, i).is_ok_and(|v| v == was) {
            d[i..i + WORD].copy_from_slice(&now.to_le_bytes());
            hits += 1;
            i += HALF;
        }
        i += HALF;
    }
    hits
}

/// The donor's reflection shape of the model `<donor><suffix>` in the shapes folder `shapes`,
/// checked to be of the kind a copy takes: no pointer past its `virt` virtual bytes.
pub(super) fn shape(
    g: &mut dyn Game,
    donor: &str,
    virt: usize,
    suffix: &str,
    shapes: u64,
) -> Result<Vec<u8>, Refused> {
    let was = format!("{donor}{suffix}");
    let at = Entry {
        file: SHAPES,
        archive: shapes,
        entry: h64(&was),
    };
    let rt = g.get(at, &format!("{was}'s reflection shape"))?;
    let far = rt[..virt.min(rt.len())]
        .as_chunks::<WORD>()
        .0
        .iter()
        .any(|w| {
            let v = u64::from_le_bytes(*w);
            (VIRTUAL..PHYSICAL).contains(&v) && v - VIRTUAL >= virt as u64
        });
    if far {
        return Err(Refused::ReflectionKind(donor.to_owned()));
    }
    Ok(rt)
}

/// The donor's paint recipes under the new car's name (else the plain car's), its styles
/// `renamed`.
pub(super) fn car_tints(
    g: &mut dyn Game,
    car: Renaming<'_>,
    renamed: &BTreeMap<u32, String>,
) -> Result<Vec<u8>, Refused> {
    let tint_list = Entry {
        file: COMMON,
        archive: 0,
        entry: TINTS,
    };
    let recipes = g.get(tint_list, "the game's list of paint recipes")?;
    let recipes = String::from_utf8_lossy(&recipes);
    match tints(&recipes, car, renamed)? {
        Some(t) => Ok(t),
        None => tints(
            &recipes,
            Renaming {
                donor: PLAIN,
                name: car.name,
            },
            renamed,
        )?
        .ok_or(Refused::TintsUnlaid),
    }
}

/// The donor's walk row under the new car's name; none when the walk list has no row of it.
pub(super) fn car_walk(g: &mut dyn Game, car: Renaming<'_>) -> Result<Option<Vec<u8>>, Refused> {
    let walks = Entry {
        file: NAVMESHES,
        archive: WALK.0,
        entry: WALK.1,
    };
    let walk_list = g.get(walks, "the walk list")?;
    Ok(walk(&walk_list, car))
}

/// The add-on `car` in `class`, else the donor's class looked up.
///
/// The car is its name, its donor and its own s21 parts (`ir::s21::parts`), with the converted
/// `models` by suffix (`_hi`, `_mid` and none), the light points to 1/`grain`. With a handling part of its own, its records name that row.
///
/// # Errors
/// A game file can't be read, the car is no add-on over a donor, it has catalogue records of its
/// own (written from the donor's here), or the donor or the name can't be used.
#[expect(
    clippy::too_many_lines,
    reason = "one pass of LCK Car Maker's, kept in its order"
)]
pub fn make(
    g: &mut dyn Game,
    car: &ir::Car,
    models: &BTreeMap<String, Model>,
    class: Option<&str>,
    grain: u32,
) -> Result<Car, Refused> {
    let ir::Kind::AddOn { donor: Some(donor) } = &car.kind else {
        return Err(Refused::NotAddOn(car.id.to_string()));
    };
    let (donor, name) = (donor.as_str(), car.id.as_str());
    let renaming = Renaming { donor, name };
    let own = ir::s21::parts(car);
    if own.register.is_some() {
        return Err(Refused::OwnRecords(name.to_owned()));
    }
    let handling = if own.parts.iter().any(|(k, _)| *k == PartKind::Handling) {
        HandlingRow::Own
    } else {
        HandlingRow::Donor
    };
    if let Some(why) = check_name(renaming) {
        return Err(Refused::Name(why));
    }
    let (class, sheet) = match class {
        Some(c) => (c.to_owned(), class_sheet(g, c)?),
        None => find_class(g, donor)?,
    };
    let folder = h64(&format!("{VEHICLES}{class}"));
    let shapes = h64(&format!("{VEHICLES}{class}{SHAPE_FOLDER}"));
    let mut files = BTreeMap::new();
    let mut grafts = Vec::new();
    let mut stock = Vec::new();
    for k in LOADED {
        let what = format!("{donor}/{k}");
        stock.push((k, g.get(sheet_entry(h64(&what)), &what)?));
    }
    let merged = g.get(sheet_entry(MERGED), "the game's register of cars")?;
    for s in SUFFIXES {
        let m = models
            .get(s)
            .ok_or_else(|| Refused::NoModel(format!("{donor}{s}")))?;
        let path = format!("{name}{s}.zft");
        files.insert(path.clone(), m.renamed(renaming, s)?);
        let own = format!("{name}{s}");
        grafts.push(Graft {
            file: LEVELS,
            archive: folder,
            name: h64(&own),
            ty: MODEL_TYPE,
            like: h64(&format!("{donor}{s}")),
            h32: Some(h32(&own)),
            virt: m.virt,
            path,
        });
    }
    let vehicleinfo = own_values(&stock[0].1, &car.catalogue.fields, &merged)?;
    let register = Reg::new(merged)?;
    let id = Identity::new(&vehicleinfo, &register, renaming, handling)?;
    files.insert(format!("{name}.s21reg"), id.register.encode());
    for (i, (k, old)) in stock.iter().enumerate() {
        let d = if i == 0 {
            id.info.clone()
        } else {
            let mut d = old.clone();
            if swapped(&mut d, renaming) == 0 && *k != UNNAMED {
                return Err(Refused::Unnamed(format!("{donor}/{k}")));
            }
            d
        };
        let path = format!("{k}.s21diff");
        files.insert(path.clone(), diff(Change { old, now: &d })?);
        let own = format!("{name}/{k}");
        grafts.push(Graft {
            file: PACKS,
            archive: SHEETS,
            name: h64(&own),
            ty: SHEET_TYPE,
            like: h64(&format!("{donor}/{k}")),
            h32: Some(h32(&own)),
            virt: d.len(),
            path,
        });
    }
    for (s, virt) in SUFFIXES.iter().zip(SHAPE_VIRT) {
        let was = format!("{donor}{s}");
        let rt = shape(g, donor, virt, s, shapes)?;
        let own = h64(&format!("{name}{s}"));
        let path = format!("rt_{own:016x}.s21diff");
        files.insert(path.clone(), diff(Change { old: &rt, now: &rt })?);
        grafts.push(Graft {
            file: SHAPES,
            archive: shapes,
            name: own,
            ty: SHAPE_TYPE,
            like: h64(&was),
            h32: None,
            virt,
            path,
        });
    }
    let compact = class_sheet(g, COMPACT)?;
    let into = Sheet::new(&compact)?;
    files.insert(
        format!("{name}.s21models"),
        Sheet::new(&sheet)?.piece(&into, renaming, grain)?,
    );
    let walk = car_walk(g, renaming)?;
    if let Some(w) = &walk {
        files.insert(format!("{name}.s21walk"), w.clone());
    }
    files.insert(
        format!("{name}.s21tints"),
        car_tints(g, renaming, &id.renamed)?,
    );
    let mut kinds = vec![PartKind::Models];
    kinds.extend(walk.is_some().then_some(PartKind::Walk));
    kinds.push(PartKind::Tints);
    for (kind, rows) in own.parts {
        if let Some(bytes) = rows.s21_part() {
            files.insert(format!("{name}.s21{kind}"), bytes);
            kinds.push(kind);
        }
    }
    files.insert(
        "s21car.json".into(),
        json(name, &grafts, &kinds, car.sound.as_deref()).into_bytes(),
    );
    Ok(Car {
        name: name.to_owned(),
        class,
        files,
    })
}

/// The donor's `vehicleinfo` `info` with the car's own catalogue values `sets` (its class from its V
/// metadata) in its model record, by the names of the game's register `merged`.
fn own_values(info: &[u8], sets: &[ir::CatalogueField], merged: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut out = info.to_vec();
    if sets.is_empty() {
        return Ok(out);
    }
    let at = Reg::new(info)?
        .recs
        .iter()
        .find(|r| r.ty == CAR)
        .map(|r| r.at)
        .ok_or(register::Error::NoCar)?;
    let row = out.get_mut(at..).ok_or(register::Error::NoCar)?;
    catalogue::set_model(merged, sets, row).map_err(|e| Refused::Catalogue(e.into()))?;
    Ok(out)
}

/// `s21car.json`, written as LCK Car Maker writes it, with the parts of `kinds` in their order
/// (each in `<name>.s21<kind>`), and the stock car whose engine sound it takes, `sound` (the V
/// mod's `audioNameHash`, `autoport_core::sound`), when it is a name.
fn json(name: &str, grafts: &[Graft], kinds: &[PartKind], sound: Option<&str>) -> String {
    let sound = sound
        .filter(|s| valid(s))
        .map_or_else(String::new, |s| format!("\n \"sound\": \"{s}\","));
    let mut j = vec![format!("{{\n \"name\": \"{name}\",{sound}\n \"grafts\": [")];
    for (i, x) in grafts.iter().enumerate() {
        let comma = if i > 0 { "," } else { "" };
        let h = x
            .h32
            .map_or_else(String::new, |h| format!("\"h32\": {h}, "));
        j.push(format!(
            "{comma}\n  {{\"file\": \"{}\", \"archive\": \"{:016x}\", \"name\": \"{:016x}\", \"ty\": {}, \"like\": \"{:016x}\", {h}\"virt\": {}, \"path\": \"{}\"}}",
            x.file, x.archive, x.name, x.ty, x.like, x.virt, x.path
        ));
    }
    j.push(format!(
        "\n ],\n \"register\": \"{name}.s21reg\",\n \"parts\": ["
    ));
    for (i, kind) in kinds.iter().enumerate() {
        let comma = if i > 0 { "," } else { "" };
        j.push(format!(
            "{comma}\n  {{\"kind\": \"{kind}\", \"path\": \"{name}.s21{kind}\"}}"
        ));
    }
    j.push("\n ]\n}\n".to_owned());
    j.concat()
}

#[cfg(test)]
mod tests {
    use autoport_core::read::formats::s21;

    use super::*;

    #[test]
    fn diff_lists_runs_joined_over_short_gaps() {
        let old = [0u8; 32];
        let mut now = old;
        now[3] = 1;
        now[9] = 2; // 6 equal bytes after 3: one run
        now[30] = 3; // far: a second run
        let d = diff(Change {
            old: &old,
            now: &now,
        })
        .unwrap();
        assert_eq!(&d[..8], b"S21DIFF1");
        assert_eq!(u64::from_le_bytes(d[8..16].try_into().unwrap()), 32);
        assert_eq!(u64::from_le_bytes(d[16..24].try_into().unwrap()), fnv(&old));
        assert_eq!(u32::from_le_bytes(d[24..28].try_into().unwrap()), 2);
        assert_eq!(&d[32..40], &[3, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(&d[40..47], &now[3..10]);
        assert_eq!(&d[47..56], &[30, 0, 0, 0, 1, 0, 0, 0, 3]);
        assert!(
            diff(Change {
                old: &old,
                now: &now[..31],
            })
            .is_err()
        );
    }

    #[test]
    fn fnv_is_fnv1a() {
        assert_eq!(fnv(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn names_follow_lck_rules() {
        assert!(
            check_name(Renaming {
                donor: "akane",
                name: "akan2",
            })
            .is_none()
        );
        assert!(
            check_name(Renaming {
                donor: "akane",
                name: "akane2",
            })
            .is_some()
        );
        assert!(
            check_name(Renaming {
                donor: "akane",
                name: "Akan",
            })
            .is_some()
        );
        assert!(
            check_name(Renaming {
                donor: "akane",
                name: "akane",
            })
            .is_some()
        );
        assert!(
            check_name(Renaming {
                donor: "akane",
                name: "a-b",
            })
            .is_some()
        );
    }

    #[test]
    fn tints_rename_the_car_and_its_styles() {
        let list = "<tints>\n <Item>\n  <recipeCombinations>\n   <Item>akane_style</Item>\n   <Item>shared</Item>\n  </recipeCombinations>\n  <vehicleName>AKANE</vehicleName>\n </tints>\n </Item>\n";
        let renamed = BTreeMap::from([(h32("akane_style"), "akan2_style".to_owned())]);
        let akan2 = Renaming {
            donor: "akane",
            name: "akan2",
        };
        let t = tints(list, akan2, &renamed).unwrap().unwrap();
        assert_eq!(
            String::from_utf8(t).unwrap(),
            "<Item>\r\n<recipeCombinations>\r\n<Item>akan2_style</Item>\r\n<Item>shared</Item>\r\n</recipeCombinations>\r\n<vehicleName>akan2</vehicleName>\r\n</tints>\r\n</Item>\r\n"
        );
        let x = Renaming {
            donor: "phoenix",
            name: "x",
        };
        assert!(tints(list, x, &renamed).unwrap().is_none());
    }

    #[test]
    fn json_is_lck_s() {
        let g = [Graft {
            file: LEVELS,
            archive: 1,
            name: 2,
            ty: MODEL_TYPE,
            like: 3,
            h32: Some(4),
            virt: 5,
            path: "a.zft".into(),
        }];
        assert_eq!(
            json("a", &g, &[PartKind::Models, PartKind::Tints], None),
            "{\n \"name\": \"a\",\n \"grafts\": [\n  {\"file\": \"levels.rpf\", \"archive\": \"0000000000000001\", \"name\": \"0000000000000002\", \"ty\": 3, \"like\": \"0000000000000003\", \"h32\": 4, \"virt\": 5, \"path\": \"a.zft\"}\n ],\n \"register\": \"a.s21reg\",\n \"parts\": [\n  {\"kind\": \"models\", \"path\": \"a.s21models\"},\n  {\"kind\": \"tints\", \"path\": \"a.s21tints\"}\n ]\n}\n"
        );
    }

    /// The V mod's sound, when it is a name; the JSON still reads.
    #[test]
    fn json_names_the_sound() {
        let j = json("a", &[], &[], Some("jugular"));
        assert!(
            j.starts_with("{\n \"name\": \"a\",\n \"sound\": \"jugular\",\n"),
            "{j}"
        );
        let car = s21::read(&j).unwrap();
        assert_eq!(car.sound.as_deref(), Some("jugular"));
        assert!(!json("a", &[], &[], Some("a\"b")).contains("sound"));
    }

    /// No values of its own: the donor's record as it is; values over a file that is no register
    /// refuse the car.
    #[test]
    fn own_values_go_in_a_register_only() {
        assert_eq!(own_values(b"info", &[], b"").unwrap(), b"info");
        let class = ir::CatalogueField {
            rows: catalogue::Rows::Model,
            field: "vehicleClass".into(),
            value: catalogue::Value::Enum("VC_SPORT".into()),
        };
        let e = own_values(b"info", &[class], b"").unwrap_err();
        assert!(matches!(e, Refused::Register(_)), "{e}");
    }

    #[test]
    fn hashes_match_lck_s() {
        // Values from a port of LCK Car Maker's H.Name64.
        assert_eq!(h64("akane_hi"), 0x5250_8ebc_70cd_3f15);
        assert_eq!(h64("AKANE"), 0x81c1_7fd1_616d_25f4);
    }
    /// Each name refused says why: its start, its letters, longer than the donor's or than the
    /// game takes, the donor's own.
    #[test]
    fn names_are_refused_with_why() {
        let long = "abcdefghijklmnopq";
        let cases = [
            ("akane", "Akan", Some(Name::Start)),
            ("akane", "a-b", Some(Name::Letters)),
            ("akane", "akane2", Some(Name::LongerThan("akane".into()))),
            (long, &long[1..], Some(Name::TooLong)),
            ("akane", "akane", Some(Name::Donor)),
            ("akane", "a_2", None),
        ];
        for (donor, name, why) in cases {
            assert_eq!(check_name(Renaming { donor, name }), why, "{name}");
        }
    }

    /// The game's class sheets, by class, in a made-up game; any other entry does not read.
    struct Sheets(BTreeMap<String, Vec<u8>>);

    impl Game for Sheets {
        fn get(&mut self, at: Entry<'_>, what: &str) -> Result<Vec<u8>, Refused> {
            let found = self.0.iter().find(|(class, _)| {
                at == Entry {
                    file: LEVELS,
                    archive: h64(&format!("{VEHICLES}{class}")),
                    entry: h64(class),
                }
            });
            found
                .map(|(_, d)| d.clone())
                .ok_or_else(|| Refused::Unread {
                    what: what.to_owned(),
                    error: std::io::Error::other("not in the made-up game").into(),
                })
        }
    }

    /// A class sheet with a model row for `car` alone.
    fn sheet_of(car: &str) -> Vec<u8> {
        // the model part, its 0xb0-byte rows, and the filler that ends the type rows
        let (model, row, end) = (0x3511_3883u32, 0xb0u32, 0x7070_7070_7070_7070u64);
        let mut d = b"PSIN\0\0\0\0".to_vec();
        d.extend(model.to_le_bytes());
        d.extend(row.to_le_bytes());
        d.extend(end.to_le_bytes());
        d.resize(32, 0);
        d.resize(32 + 8, 0);
        d.extend(h64(car).to_le_bytes());
        d.resize(32 + 0xb0, 0);
        d
    }

    /// The donor's class is the first class whose sheet has it; with no sheet read the first
    /// reason is given, with sheets read but none of the donor's its name, and a sheet that is
    /// not one is refused.
    #[test]
    fn the_donor_s_class_is_the_first_sheet_that_has_it() {
        let mut none = Sheets(BTreeMap::new());
        let Err(Refused::NoSheet(Some(why))) = find_class(&mut none, "fast") else {
            panic!("a class read in an empty game");
        };
        assert!(
            matches!(&*why, Refused::Unread { what, .. } if what == "the class sheet vehicles_cars_super"),
            "{why}"
        );
        let mut game = Sheets(BTreeMap::from([
            ("vehicles_cars_coupe".to_owned(), sheet_of("other")),
            ("vehicles_cars_compact".to_owned(), sheet_of("fast")),
        ]));
        let (class, d) = find_class(&mut game, "fast").unwrap();
        assert_eq!(class, "vehicles_cars_compact");
        assert_eq!(d, sheet_of("fast"));
        assert_eq!(
            find_class(&mut game, "nobody").unwrap_err(),
            Refused::NoClass("nobody".into())
        );
        game.0
            .insert("vehicles_cars_super".to_owned(), b"junk".to_vec());
        assert_eq!(
            find_class(&mut game, "fast").unwrap_err(),
            Refused::NotSheet
        );
    }

    /// The donor's walk row under the new name, the rest of it as the donor's; none for a donor
    /// the list lacks.
    #[test]
    fn the_walk_row_is_the_donor_s_renamed() {
        let row = |car: &str, rest: u64| [h64(car).to_le_bytes(), rest.to_le_bytes()].concat();
        let list = [row("other", 1), row("fast", 2)].concat();
        let fast = Renaming {
            donor: "fast",
            name: "mine",
        };
        assert_eq!(walk(&list, fast), Some(row("mine", 2)));
        let nobody = Renaming {
            donor: "nobody",
            name: "mine",
        };
        assert_eq!(walk(&list, nobody), None);
    }
}
