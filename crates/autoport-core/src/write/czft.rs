//! A Czft add-on's own rows of the whole tables its installer ships, set over its car copy.
//!
//! The installer's `vehiclehandling.zmt` is the game's handling table with the car's row
//! appended (`installer/merge.cs`). That row is found as the one the stock table lacks under the
//! car's name ([`table_diff`]); where its records differ from the ones the copy cloned from its
//! donor, the pack's values go in the copy's handling patch: numbers as a `.bikepack`'s handling
//! values ([`newcar::set_handling`]), any other field (a flag, a hash, a list of another length)
//! as the pack's node.
//!
//! Its `merged.zmt` is the game's vehicle catalogue with the car's records added: those the
//! game's lacks ([`Reg::own`]) become an `S21REG01` piece, merged into the catalogue as an s21
//! car's register is, in place of rows cloned from the donor. FORMATS.md -> "Czft (`car.txt`)".

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use vicerpf_cars::newcar::{self, HandlingValue};
use vicerpf_cars::write::read_loose;
use vicerpf_core::hash::{joaat, name64};

use crate::files::Files;
use crate::ir::Renaming;
use crate::ir::s21::Fragment;
use crate::ir::{RowSet, TableId, TableRows};
use crate::names::{MetaTag, PatchKey};
use crate::read::register::{self, Reg};
use crate::write::bikepack;
use crate::write::s21build::psin_diff::{Against, psin_fragment};
use crate::write::table_diff::{self, Change, List, Step, Versions};

/// The installer's handling table and vehicle catalogue, next to the car's folder.
const HANDLING: &str = "vehiclehandling.zmt";
pub const CATALOGUE: &str = "merged.zmt";
/// The car's settings in its folder, and the one naming its group.
const CAR_TXT: &str = "car.txt";
const GROUP: &str = "group";
/// The class file, for messages.
const CLASS: &str = "the class file";
/// The class item fields that are set: the lamp points and the box (`bikepack.rs`).
const SHAPE: [&str; 2] = [bikepack::LAMP_POINTS, bikepack::BOUNDS];

/// How vicerpf writes a type: `_0x` and its 8 hex digits.
const TYPE: &str = "_0x";
/// A list's item, as vicerpf writes it.
const ITEM: &str = MetaTag::Item.as_str();

#[derive(Debug)]
pub enum Error {
    Vicerpf(anyhow::Error),
    Diff(table_diff::Error),
    Json(serde_json::Error),
    NoPatch,
    /// A record type is not `_0x` and 8 hex digits.
    Type(String),
    NoClass,
    /// The catalogue does not read as a register.
    Register(register::Error),
    /// The catalogue resource ends before its virtual section does.
    CutShort,
    /// The handling table is not the game's with rows appended.
    S21(crate::write::s21build::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vicerpf(e) => write!(f, "{e:#}"),
            Self::Diff(e) => write!(f, "{e}"),
            Self::Json(e) => write!(f, "the copy's handling patch: {e}"),
            Self::NoPatch => f.write_str("the copy has no handling patch"),
            Self::Type(t) => write!(f, "{HANDLING}: record type {t}"),
            Self::NoClass => f.write_str("the copy has no class file"),
            Self::Register(e) => write!(f, "vehicle catalogue: {e}"),
            Self::CutShort => write!(f, "vehicle catalogue: a resource cut short"),
            Self::S21(e) => write!(f, "{HANDLING}: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<table_diff::Error> for Error {
    fn from(e: table_diff::Error) -> Self {
        Self::Diff(e)
    }
}

/// The installer's tables next to a car's folder that are read, each when the pack has it.
#[derive(Debug, Default)]
pub struct Tables {
    pub handling: Option<PathBuf>,
    pub catalogue: Option<PathBuf>,
    /// The class file of the car's group (`car.txt` `group=`).
    pub class: Option<PathBuf>,
}

impl Tables {
    #[must_use]
    pub fn paths(&self) -> Vec<PathBuf> {
        (self
            .handling
            .iter()
            .chain(&self.catalogue)
            .chain(&self.class))
        .cloned()
        .collect()
    }
}

/// The installer's tables next to the car's folder `dir`.
#[must_use]
pub fn tables(fs: &dyn Files, dir: &Path) -> Tables {
    let Some(up) = dir.parent() else {
        return Tables::default();
    };
    let there = |p: PathBuf| Some(p).filter(|p| fs.is_file(p));
    let text = fs.read_string(&dir.join(CAR_TXT)).unwrap_or_default();
    let group = crate::read::scan::CarTxt(&text).get(GROUP);
    Tables {
        handling: there(up.join(HANDLING)),
        catalogue: there(up.join(CATALOGUE)),
        class: group
            .filter(|g| !g.contains(['/', '\\']) && !g.contains(".."))
            .and_then(|g| there(up.join(format!("{}.zmt", g.to_ascii_lowercase())))),
    }
}

/// A name's hash as vicerpf shows a field of text.
fn hash(name: &str) -> String {
    format!("0x{:08X}", joaat(name))
}

/// A model's name as vicerpf shows a class item's `name`: its 64-bit key's bytes as stored.
fn model_key(name: &str) -> String {
    // the bytes as stored, first to last: the number's, last to first
    format!("{:016x}", name64(name).swap_bytes())
}

/// A field by its plain name, as vicerpf shows it.
fn field(name: &str) -> String {
    format!("{TYPE}{:08X}", joaat(name))
}

/// Sets the pack's class items of the car (`car.name`, a copy of `car.donor`) from its class
/// sheet `pack` in the copy's class file among `files`.
///
/// When the sheet has the donor's items too, it is the class the copy's file comes from, and
/// every field of the car's items where they differ from the copy's is taken: the lamp points and
/// the lamp groups that index them, the box, its list number and the rest. Otherwise only the
/// lamps and the box are taken, as a `.bikepack`'s are; the other fields stay the donor's. The
/// car's three models are the copy's already (car copy names them). What was set and left out,
/// for the log.
///
/// # Errors
/// A class file does not read, or the copy's does not take the pack's fields.
pub fn class(
    files: &mut BTreeMap<String, Vec<u8>>,
    pack: &[u8],
    car: Renaming<'_>,
) -> Result<Vec<String>, Error> {
    let at = bikepack::class_path(car.name);
    let d = files.get(&at).ok_or(Error::NoClass)?;
    let x = newcar::xml(d).map_err(Error::Vicerpf)?;
    let px = newcar::xml(pack).map_err(Error::Vicerpf)?;
    let classes = Versions { from: &x, to: &px };
    let (out, log) = class_xml(classes, car)?;
    if let Some(out) = out {
        let d = newcar::put(d, &out).map_err(Error::Vicerpf)?;
        files.insert(at, d);
    }
    Ok(log)
}

/// The copy's class file (`from` of `classes`) with the fields of the class items of `car` in the
/// pack's (`to`, both as XML) that [`class`] takes, when they differ; and the log.
fn class_xml(
    classes: Versions<'_>,
    car: Renaming<'_>,
) -> Result<(Option<String>, Vec<String>), Error> {
    let Versions { from: x, to: pack } = classes;
    let (name, key) = (model_key(car.name), field("name"));
    let items = List {
        name: bikepack::ITEMS,
        key: &key,
    };
    let theirs = table_diff::rows(x, items)?;
    let mine = table_diff::rows(pack, items)?;
    let donor = model_key(car.donor);
    let whole = mine.iter().any(|r| r.key == donor);
    let (mut log, mut edits, mut left) = (Vec::new(), Vec::new(), BTreeSet::new());
    for r in mine.iter().filter(|r| r.key == name) {
        let Some(t) = theirs.iter().find(|t| t.ty == r.ty && t.key == name) else {
            log.push(format!(
                "{CLASS}: item {}: the copy has none, left out",
                r.ty
            ));
            continue;
        };
        let item = Versions {
            from: t.xml,
            to: r.xml,
        };
        let (kept, other): (Vec<Change>, Vec<Change>) = table_diff::changes(item)?
            .into_iter()
            .partition(|c| whole || c.field().is_some_and(|f| SHAPE.contains(&f)));
        left.extend(other.iter().filter_map(|c| c.field().map(str::to_owned)));
        if !kept.is_empty() {
            let fields: BTreeSet<&str> = kept.iter().filter_map(Change::field).collect();
            log.push(format!(
                "{CLASS}: item {}: {} of its own",
                r.ty,
                fields.into_iter().collect::<Vec<_>>().join(", ")
            ));
            edits.push((
                t.at.clone(),
                table_diff::put(t.xml, &kept.iter().collect::<Vec<_>>())?,
            ));
        }
    }
    if !left.is_empty() {
        log.push(format!(
            "{CLASS}: left out {}; the sheet has no item of the donor, so it may be of another class",
            left.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if mine.iter().all(|r| r.key != name) {
        log.push(format!("{CLASS}: no item of {}", car.name));
    }
    if edits.is_empty() {
        return Ok((None, log));
    }
    edits.sort_by_key(|e| std::cmp::Reverse(e.0.start));
    let mut out = x.to_owned();
    for (r, new) in edits {
        out.replace_range(r, &new);
    }
    Ok((Some(out), log))
}

/// A pack's own records of the vehicle catalogue.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    /// As an `S21REG01` piece, when it has any.
    pub piece: Option<Fragment>,
    /// Their 32-bit names (those that have one), compared for clashes (`plan.rs`).
    pub names: Vec<u32>,
    /// How many of the game's records it says otherwise: left out of the piece.
    pub changed: usize,
    /// What is left out, for the log.
    pub log: Vec<String>,
}

/// The records of the pack's vehicle catalogue `file` (a loose resource) that the game's
/// (decoded) lacks.
///
/// # Errors
/// A catalogue does not read.
pub fn catalogue(catalogues: Against<'_>, file: &str) -> Result<Catalogue, Error> {
    let Against { stock, pack } = catalogues;
    let (virt, body) = read_loose(pack).map_err(Error::Vicerpf)?;
    let decoded = usize::try_from(virt)
        .ok()
        .and_then(|v| body.get(..v))
        .ok_or(Error::CutShort)?;
    own_records(
        Against {
            stock,
            pack: decoded,
        },
        file,
    )
}

/// [`catalogue`] of the pack's catalogue decoded.
fn own_records(catalogues: Against<'_>, file: &str) -> Result<Catalogue, Error> {
    let Against { stock, pack } = catalogues;
    let stock = Reg::new(stock).map_err(Error::Register)?;
    let pack = Reg::new(pack).map_err(Error::Register)?;
    let own = pack.own(&stock).map_err(Error::Register)?;
    let mut log = vec![format!("{file}: {} records of its own", own.added.len())];
    let foreign = own.foreign.len();
    if foreign > 0 {
        log.push(format!(
            "{file}: {foreign} records of a kind the game's register has none of, left out; vise-vfs takes no fragment with one"
        ));
    }
    let changed = own.changed.len();
    if changed > 0 {
        log.push(format!(
            "{file}: {changed} records of the game's changed, left out"
        ));
    }
    if own.added.is_empty() {
        return Ok(Catalogue {
            changed,
            log,
            ..Catalogue::default()
        });
    }
    let mut names: Vec<u32> = own
        .added
        .iter()
        .map(|r| r.name)
        .filter(|n| *n != 0)
        .collect();
    names.sort_unstable();
    names.dedup();
    let piece = pack.piece(&own.added).map_err(Error::Register)?;
    Ok(Catalogue {
        piece: Some(piece),
        names,
        changed,
        log,
    })
}

/// The car's rows of the installer's handling table (the game's with them appended, both
/// decoded), as the `S21PSIN1` fragment that appends them.
///
/// # Errors
/// The pack's table is not the game's with rows appended.
pub fn handling_rows(table: Against<'_>) -> Result<TableRows, Error> {
    let f = psin_fragment(table).map_err(Error::S21)?;
    Ok(TableRows {
        table: TableId::Handling,
        rows: RowSet::PsinAppend(f),
    })
}

/// A table as vicerpf shows it in XML.
fn table_xml(d: &[u8]) -> Result<String, Error> {
    newcar::xml(d).map_err(Error::Vicerpf)
}

/// Sets the handling row of `car` in the pack's handling table (the stock one with rows added) in
/// the copy's handling patch among `files`. What was set and left out, for the log.
///
/// # Errors
/// A table or the patch does not read, or a value does not go in.
pub fn handling(
    files: &mut BTreeMap<String, Vec<u8>>,
    table: Against<'_>,
    car: &str,
) -> Result<Vec<String>, Error> {
    let of = List {
        name: newcar::HANDLINGS,
        key: newcar::HANDLING_NAME,
    };
    let list = of.name;
    let stock = table_xml(table.stock)?;
    let pack = table_xml(table.pack)?;
    let d = table_diff::diff(&table_diff::rows(&stock, of)?, table_diff::rows(&pack, of)?);
    let mut log = Vec::new();
    if !d.changed.is_empty() {
        log.push(format!(
            "{HANDLING}: {} stock rows changed, left out",
            d.changed.len()
        ));
    }
    let name = hash(car);
    let Some(own) = d.added.iter().find(|r| r.key == name) else {
        log.push(format!("{HANDLING}: no row of {car}"));
        return Ok(log);
    };
    let at = bikepack::patch_path();
    let text = files.get(&at).ok_or(Error::NoPatch)?;
    let mut patch: serde_json::Value = serde_json::from_slice(text).map_err(Error::Json)?;
    let added = format!("/*/{list}");
    for p in patch[PatchKey::Patches.as_str()]
        .as_array_mut()
        .into_iter()
        .flatten()
        .filter(|p| p[PatchKey::Xpath.as_str()] == added.as_str())
    {
        let Some(copied) = p[PatchKey::Add.as_str()].as_str() else {
            continue;
        };
        let row = Versions {
            from: copied,
            to: own.xml,
        };
        let Own { set, whole, left } = own_values(row)?;
        let item = table_diff::put(copied, &whole.iter().collect::<Vec<_>>())?;
        log.extend(left);
        log.push(format!(
            "{HANDLING}: {} values and {} fields of its own",
            set.len(),
            whole.len()
        ));
        let mut one = serde_json::json!({
            (PatchKey::Patches.as_str()): [{
                (PatchKey::Xpath.as_str()): added,
                (PatchKey::Add.as_str()): item,
            }]
        });
        newcar::set_handling(&mut one, &set).map_err(Error::Vicerpf)?;
        *p = one[PatchKey::Patches.as_str()][0].take();
    }
    // the donor's record can be there twice
    log.dedup();
    files.insert(at, serde_json::to_vec_pretty(&patch).map_err(Error::Json)?);
    Ok(log)
}

/// Where the pack's row differs from the copy's.
struct Own {
    /// Numbers, by their record and place.
    set: Vec<HandlingValue>,
    /// Other fields, as whole nodes of the row.
    whole: Vec<Change>,
    /// What is left out, for the log.
    left: Vec<String>,
}

/// Where the pack's version of a row (`to`) differs from the copy's (`from`).
fn own_values(row: Versions<'_>) -> Result<Own, Error> {
    let Versions {
        from: copied,
        to: own,
    } = row;
    let records = newcar::HANDLING_RECORDS;
    let of = List {
        name: records,
        key: "",
    };
    let (mut set, mut left) = (Vec::new(), Vec::new());
    // the row's own fields but its records (its name is the copy's already)
    let mut whole: Vec<Change> = table_diff::changes(row)?
        .into_iter()
        .filter(|c| c.field() != Some(records))
        .collect();
    let theirs = table_diff::rows(copied, of)?;
    for r in table_diff::rows(own, of)? {
        let Some(k) = theirs.iter().position(|t| t.ty == r.ty) else {
            left.push(format!(
                "{HANDLING}: record {}: the copy has none, left out",
                r.ty
            ));
            continue;
        };
        let record =
            r.ty.strip_prefix(TYPE)
                .and_then(|h| u32::from_str_radix(h, crate::text::HEX).ok())
                .ok_or_else(|| Error::Type(r.ty.clone()))?;
        let record_row = Versions {
            from: theirs[k].xml,
            to: r.xml,
        };
        for c in table_diff::changes(record_row)? {
            if let (Some(path), Some(values)) = (c.path(), c.numbers.clone()) {
                set.push(HandlingValue {
                    record,
                    path,
                    values,
                });
            } else {
                let mut at = vec![
                    Step {
                        tag: records.to_owned(),
                        nth: 0,
                    },
                    Step {
                        tag: ITEM.to_owned(),
                        nth: k,
                    },
                ];
                at.extend(c.at.iter().cloned());
                whole.push(Change { at, ..c });
            }
        }
    }
    Ok(Own { set, whole, left })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The car of the class tests and its donor.
    const CZCAR: Renaming<'static> = Renaming {
        donor: "donor",
        name: "czcar",
    };

    /// A class file with an item of `car`: its key, the box's lower corner, lamp points and a field
    /// no code names.
    fn class_file(car: &str, low: &str, lamps: &[&str], other: u32) -> String {
        let points: String = lamps
            .iter()
            .map(|p| ["<Item>", p, "</Item>"].concat())
            .collect();
        format!(
            r#"<r><_0xB411FA7E n="1"><Item type="_0x35113883"><_0xE6E17F14 hex="1">{}</_0xE6E17F14><_0x9C727D67 type="_0xF377E8C8"><_0xFE30E6F3>{low}</_0xFE30E6F3><_0x606068C4>1, 2, 1, 0</_0x606068C4></_0x9C727D67><_0xD54FAEAC n="{}">{points}</_0xD54FAEAC><_0x00000099>{other}</_0x00000099></Item></_0xB411FA7E></r>"#,
            model_key(car),
            lamps.len()
        )
    }

    #[test]
    fn the_pack_s_lamps_and_box_go_in_the_copy_s_class_item() {
        let copied = class_file("czcar", "-1, -2, 0, 0", &["0, 1, 0, 0.5"], 1);
        let pack = class_file(
            "czcar",
            "-1, -3, 0, 0",
            &["0, 1, 1, 0.5", "0, -1, 1, 0.5"],
            2,
        );
        let classes = Versions {
            from: &copied,
            to: &pack,
        };
        let (out, log) = class_xml(classes, CZCAR).unwrap();
        let want = class_file(
            "czcar",
            "-1, -3, 0, 0",
            &["0, 1, 1, 0.5", "0, -1, 1, 0.5"],
            1,
        );
        assert_eq!(out.unwrap(), want);
        assert_eq!(
            log,
            [
                "the class file: item _0x35113883: _0x9C727D67, _0xD54FAEAC of its own",
                "the class file: left out _0x00000099; the sheet has no item of the donor, so it may be of another class"
            ]
        );
        let other = class_file("other", "-1, -3, 0, 0", &[], 2);
        let classes = Versions {
            from: &copied,
            to: &other,
        };
        let (out, log) = class_xml(classes, CZCAR).unwrap();
        assert_eq!((out, log.len()), (None, 1));
    }

    /// A sheet that lists the donor's items is the copy's class: every field of the car's items
    /// that differs is taken.
    #[test]
    fn the_donor_s_class_gives_every_field_of_the_car_s_items() {
        let copied = class_file("czcar", "-1, -2, 0, 0", &["0, 1, 0, 0.5"], 1);
        let car = class_file("czcar", "-1, -3, 0, 0", &["0, 1, 1, 0.5"], 2);
        let donor = class_file("donor", "-1, -2, 0, 0", &["0, 1, 0, 0.5"], 1);
        let item = |x: &str| {
            let start = x.find("<Item ").unwrap();
            x[start..x.rfind("</_0xB411FA7E>").unwrap()].to_owned()
        };
        let pack = format!(
            r#"<r><_0xB411FA7E n="2">{}{}</_0xB411FA7E></r>"#,
            item(&donor),
            item(&car)
        );
        let classes = Versions {
            from: &copied,
            to: &pack,
        };
        let (out, log) = class_xml(classes, CZCAR).unwrap();
        assert_eq!(out.unwrap(), car);
        assert_eq!(
            log,
            ["the class file: item _0x35113883: _0x00000099, _0x9C727D67, _0xD54FAEAC of its own"]
        );
    }

    /// A handling row of the copy: a record of two numbers and a flag.
    const COPIED: &str = r#"<Item type="_0x90779A14"><_0x93DB5464>0x1</_0x93DB5464><_0x41C8DEC7 n="1"><Item type="_0xEDF48412"><_0x0000000A>1</_0x0000000A><_0x0000000B>0.5, 0.5</_0x0000000B><_0x0000000C>false</_0x0000000C></Item></_0x41C8DEC7></Item>"#;

    #[test]
    fn handling_rows_as_the_fragment_that_appends_them() {
        use crate::ir::s21::{Append, Part};
        use crate::write::s21build::lists::{psin_append, tests::car_list};
        let stock = car_list();
        let f = Append {
            parts: vec![Part {
                block: 0,
                bytes: vec![5; 8],
            }],
            ..Append::default()
        };
        let pack = psin_append(&stock, &[f]).unwrap();
        let rows = handling_rows(Against {
            stock: &stock,
            pack: &pack,
        })
        .unwrap();
        assert_eq!(rows.table, TableId::Handling);
        match rows.rows {
            RowSet::PsinAppend(back) => {
                assert_eq!(psin_append(&stock, &[back]).unwrap(), pack);
            }
            other => assert_eq!(format!("{other:?}"), "PsinAppend"),
        }
        let swapped = Against {
            stock: &pack,
            pack: &stock,
        };
        assert!(matches!(handling_rows(swapped), Err(Error::S21(_))));
    }

    #[test]
    fn the_catalogue_s_own_records_as_a_piece() {
        use crate::write::s21build::register::{merge, tests as made_up};
        let stock = made_up::synthetic();
        let piece = made_up::fragment(0x33);
        let pack = merge(&stock, std::slice::from_ref(&piece)).unwrap();
        let got = own_records(
            Against {
                stock: &stock,
                pack: &pack,
            },
            CATALOGUE,
        )
        .unwrap();
        assert_eq!(got.piece, Some(piece));
        // the made-up records have no name field
        assert_eq!(got.names, Vec::<u32>::new());
        assert_eq!(got.log, ["merged.zmt: 1 records of its own"]);
        let same = Against {
            stock: &stock,
            pack: &stock,
        };
        assert_eq!(own_records(same, CATALOGUE).unwrap().piece, None);
        let same = Against {
            stock: &stock,
            pack: &stock,
        };
        assert!(matches!(catalogue(same, CATALOGUE), Err(Error::Vicerpf(_))));
    }

    #[test]
    fn numbers_as_values_other_fields_whole_and_records_the_copy_lacks_left_out() {
        let own = COPIED
            .replace(">0.5, 0.5<", ">0.5, 0.75<")
            .replace(">false<", ">true<")
            .replace(
                "</Item></_0x41C8DEC7>",
                r#"</Item><Item type="_0x0000000D"><_0x0000000E>1</_0x0000000E></Item></_0x41C8DEC7>"#,
            )
            .replace(r#"n="1""#, r#"n="2""#);
        let row = Versions {
            from: COPIED,
            to: &own,
        };
        let Own { set, whole, left } = own_values(row).unwrap();
        let set: Vec<(u32, &str, &[f32])> = set
            .iter()
            .map(|v| (v.record, v.path.as_str(), v.values.as_slice()))
            .collect();
        assert_eq!(set, [(0xEDF4_8412, "0000000b", &[0.5, 0.75][..])]);
        let put = table_diff::put(COPIED, &whole.iter().collect::<Vec<_>>()).unwrap();
        assert!(
            put.contains(">true<") && !put.contains("_0x0000000D"),
            "{put}"
        );
        assert_eq!(left.len(), 1, "{left:?}");
    }
}
