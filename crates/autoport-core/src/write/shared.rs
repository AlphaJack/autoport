//! The shared tables with every kept car's rows: one merge of [`Car`]s into the game's edits.
//!
//! Each table takes its cars' rows in priority order by its own rule (s21build `main.rs`): the
//! register every `S21REG01` fragment, the car list every name, the lists built from s21 parts
//! their fragments or items, and entries replaced whole the first car's. vicerpf patches, entries
//! replaced whole by their path and labels go with them, applied after them by `carcopy::install`,
//! and rows cloned from a donor by `catalogue::extend` over them. A car's points of light
//! ([`Car::glow`]) go in its model item, in its models fragment, before that is merged.

use std::collections::BTreeMap;

use crate::hash::name_hash;
use crate::ir::glow::Glow;
use crate::ir::parts::Merge;
use crate::ir::s21::{Append, Fragment};
use crate::ir::{Car, RowSet, TableId};
use crate::names::{PartKind, STREAM};
use crate::write::carcopy::{Apply, Edit, Merged, Target, Virt};
use crate::write::s21build::{self, glow, lists, register};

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
            path: Some(format!(
                "{SHEETS_PATH}/{}.zmt",
                crate::write::catalogue::NAME
            )),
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
