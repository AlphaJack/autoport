//! Readers that fill a [`Car`]'s rows (the car mod IR, `ir.rs`) from the files of its format.
//!
//! An s21 car's register, parts and entries replaced whole, a vicerpf mod's patches, a PROJECT
//! OASIS add-on's own handling file. A Czft add-on's are read in `write/czft.rs` (its catalogue
//! records, its handling as an `S21PSIN1` fragment).

use std::borrow::Cow;
use std::collections::BTreeMap;

use bytes::Bytes;

use crate::read::formats::s21::{self, DIFF_MAGIC};
use crate::vise::changeset::{CarFile, rename_paths};
use vicerpf_cars::patch::SUFFIX;
use vicerpf_cars::write::read_loose;
use vicerpf_cars::{newcar, texttable};

use crate::ir::parts::Merge;
use crate::ir::{Base, Car, RowSet, Rows, TableId, TableRows};
use crate::names::{FINAL, JSON, LANG};

/// Fills `car` with the rows of the s21 car `s`, its files read by `read`.
///
/// Its register as the catalogue's own rows (its paths renamed after it; one that does not decode
/// left out, for the log), its name on the content list
/// unless it says `"content": false`, its parts by table. Part kinds s21 does not know, and parts
/// that do not decode, are left out, for the log; grafts are entries, not rows.
///
/// # Errors
/// A file does not read.
pub fn s21<E>(
    car: &mut Car,
    s: &s21::Car,
    mut read: impl FnMut(&str) -> Result<Vec<u8>, E>,
) -> Result<Vec<String>, E> {
    let name = s.name.to_ascii_lowercase();
    let mut left = Vec::new();
    if let Some(r) = &s.register {
        let mut f = read(r)?;
        rename_paths(&mut f, &name);
        match s21::fragment(&f) {
            Ok(f) => car.catalogue = Rows::from(Base::Given(RowSet::Register(f))),
            Err(e) => left.push(format!("{name}: {r}: {e}, left out")),
        }
    }
    if s.content {
        car.shared.push(TableRows {
            table: TableId::Content,
            rows: RowSet::Names(vec![name.clone()]),
        });
    }
    for p in &s.parts {
        match part(p.kind.how(), read(&p.path)?) {
            Ok(rows) => car.shared.push(p.kind.rows(rows)),
            Err(e) => left.push(format!("{name}: {}: {e}, left out", p.path)),
        }
    }
    left.extend(
        (s.unknown_parts.iter()).map(|k| format!("{name}: part kind {k} unknown, left out")),
    );
    Ok(left)
}

/// An s21 part file, decoded as the rows of its kind, merged `how`.
fn part(how: Merge, file: Vec<u8>) -> Result<RowSet, s21::Error> {
    Ok(match how {
        Merge::Psin => RowSet::PsinAppend(s21::append(&file)?),
        Merge::Walk => RowSet::Walk(s21::walk(&file)?),
        Merge::Tints => RowSet::Tints(s21::tints(file)?),
        Merge::Rig => RowSet::RigItems(file),
    })
}

/// The rows of an s21 graft's `file` that replaces the entry of its table whole.
///
/// A graft with no `like`; `virt` the entry's virtual size after it (0: the stock's): an `S21DIFF1` as the
/// stock entry's changes, any other file as the whole entry. A diff over another entry than the
/// one it replaces (its `from`) is no rows of that table: the caller makes it whole.
///
/// # Errors
/// An `S21DIFF1` that does not decode.
pub fn s21_whole(file: Vec<u8>, virt: u64) -> Result<RowSet, s21::Error> {
    Ok(if file.starts_with(DIFF_MAGIC) {
        RowSet::Diff {
            diff: s21::diff(&file)?,
            virt,
        }
    } else {
        RowSet::Whole {
            bytes: file.into(),
            virt,
        }
    })
}

/// Fills `car`, a PROJECT OASIS add-on, with its own handling rows.
///
/// Its `<id>_handlinginfo.zmt` (`file`, a loose resource), given whole. OASIS registers such a car with its donor's
/// handling (FORMATS.md -> "OASIS"), so a writer that takes the copy's row says it left it out.
pub fn oasis_handling(car: &mut Car, file: &[u8]) {
    let (bytes, virt) = loose_body(file);
    car.handling.base = Base::Given(RowSet::Whole { bytes, virt });
}

/// A loose file's body and virtual size (0: the stock's), its `RSC8` header read off; a file
/// with none as it is. The body is copied once, and shared from then on.
fn loose_body(file: &[u8]) -> (Bytes, u64) {
    match read_loose(file) {
        Ok((virt, body)) => (Bytes::copy_from_slice(body), virt),
        Err(_) => (Bytes::copy_from_slice(file), 0),
    }
}

/// Why a vicerpf mod's files are not rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A patch, by its path, is not UTF-8.
    NotText(String),
    /// A text table's labels, by its path, do not read.
    Labels { path: String, why: String },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotText(path) => write!(f, "{path}: not UTF-8"),
            Self::Labels { path, why } => write!(f, "{path}: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// A vicerpf mod's own description, no file of the game.
const MOD_JSON: &str = "vicerpf-mod.json";
/// What starts a vicerpf mod's streamed files (models, and stock files by name).
pub const STREAM: &str = "stream/";
/// A vicerpf mod's `<new entry>.like`: the name of the stock entry its new entry is made like.
pub const LIKE: &str = ".like";

/// The language a vicerpf mod path's text table is for, and the table's name: `american`, `global`
/// for `data.rpf/data/lang/american_final.rpf/global.json`.
#[must_use]
pub fn text_table(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix(LANG)?;
    let (archive, file) = rest.split_once('/')?;
    let language = archive.strip_suffix(FINAL)?;
    Some((language, file.strip_suffix(JSON)?))
}

/// Fills `car` with the rows among a vicerpf mod's `files` ([`vicerpf_rows`]).
///
/// # Errors
/// As [`vicerpf_rows`].
pub fn vicerpf(car: &mut Car, files: &BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    car.shared.extend(vicerpf_rows(files)?);
    Ok(())
}

/// The rows among a vicerpf mod's `files`, by their paths in it.
///
/// Each patch (`<table path>.patch.json`) for the table at its path, the new cars' data files named by their loose
/// names; each language's labels (`data.rpf/data/lang/<language>_final.rpf/<table>.json`); and
/// each other file of the game's archives as that entry whole, a loose resource's body and
/// virtual size. A new entry made like a stock one (`<entry>.like`) is an asset, not a row. Its streamed files (`stream/`) and new cars' data files are its assets, not rows:
/// whether a streamed file replaces a stock one is the game's to say.
///
/// # Errors
/// A patch is not text, or labels do not read.
pub fn vicerpf_rows(files: &BTreeMap<String, Vec<u8>>) -> Result<Vec<TableRows>, Error> {
    let mut out = Vec::new();
    let added = files
        .get(&newcar::content_file())
        .map_or_else(Vec::new, |b| newcar::cars_added(b));
    let meta = format!("{}/", newcar::METADATA);
    for (path, bytes) in files {
        if let Some(table) = path.strip_suffix(SUFFIX) {
            out.push(TableRows {
                table: TableId::at(table),
                rows: RowSet::XmlPatch(patch_text(path, bytes, &added)?),
            });
        } else if path.starts_with(LANG) {
            let Some((language, table)) = text_table(path) else {
                continue;
            };
            let labels = texttable::from_json(bytes).map_err(|e| Error::Labels {
                path: path.clone(),
                why: format!("{e:#}"),
            })?;
            out.push(TableRows {
                table: TableId::Text {
                    language: language.to_owned(),
                    table: table.to_owned(),
                },
                rows: RowSet::Labels(labels),
            });
        } else if !(path.starts_with(&meta)
            || path.starts_with(STREAM)
            || path == MOD_JSON
            || path.ends_with(LIKE)
            || files.contains_key(&format!("{path}{LIKE}")))
        {
            let (bytes, virt) = loose_body(bytes);
            out.push(TableRows {
                table: TableId::at(path),
                rows: RowSet::Whole { bytes, virt },
            });
        }
    }
    Ok(out)
}

/// The text of the patch at `path`, the keys of the new cars `added`'s data files
/// (`<car>/vehicleinfo`) made their loose names'.
fn patch_text(path: &str, bytes: &[u8], added: &[String]) -> Result<String, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| Error::NotText(path.to_owned()))?;
    // copied once, and again only for a name the text has
    let mut text = Cow::Borrowed(text);
    for new in added {
        for f in ["vehicleinfo", "vehicleclass"] {
            let from = format!(">{new}/{f}<");
            if text.contains(&from) {
                let to = format!(">{}<", CarFile { car: new, file: f }.loose_name());
                text = Cow::Owned(text.replace(&from, &to));
            }
        }
    }
    Ok(text.into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Format;
    use crate::ir::s21::{
        Append, Block, Change, Diff, Fragment, Item, Items, Moved, Part, Place, Reference,
    };
    use crate::ir::{Kind, parts::s21_kind};
    use crate::model::Component;
    use crate::names::PartKind;

    fn add_on() -> Car {
        let mut c = Component::new(Format::S21, "p".into(), "Car");
        c.copy = Some(crate::model::CarCopy {
            name: "car".into(),
            shown: "Car".into(),
            donor: None,
            source: crate::model::CopySource::ModFolder,
        });
        Car::of(&c).remove(0)
    }

    #[test]
    fn an_s21_car_s_register_name_and_parts() {
        let s = s21::read(
            r#"{"name": "Car", "grafts": [], "register": "car.s21reg",
                "parts": [{"kind": "handling", "path": "h"}, {"kind": "tints", "path": "t"},
                          {"kind": "dials", "path": "d"}]}"#,
        )
        .unwrap();
        let mut car = add_on();
        assert_eq!(car.kind, Kind::AddOn { donor: None });
        let fragment = Fragment {
            blocks: vec![Block {
                kind: 1,
                bytes: vec![2, 3],
            }],
            records: vec![Place { block: 0, at: 0 }],
            fixes: Vec::new(),
        };
        let to = Place { block: 1, at: 8 };
        let items = Items {
            array: Place { block: 2, at: 0 },
            size: 2,
            items: vec![Item {
                bytes: vec![5, 6],
                references: vec![(0, to)],
            }],
        };
        let append = Append {
            parts: vec![Part {
                block: 1,
                bytes: vec![4],
            }],
            fixes: vec![Reference { from: to, to }],
            appended: vec![items.clone()],
            moved: vec![Moved { items, align: 8 }],
        };
        let read = |p: &str| {
            Ok::<_, ()>(match p {
                "car.s21reg" => fragment.encode(),
                "h" => append.encode(),
                _ => p.as_bytes().to_vec(),
            })
        };
        let left = s21(&mut car, &s, read).unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(car.catalogue.base, Base::Given(RowSet::Register(fragment)));
        assert_eq!(car.shared[1].rows, RowSet::PsinAppend(append));
        let kinds: Vec<Option<PartKind>> = car
            .shared
            .iter()
            .map(|t| s21_kind(&t.table, &t.rows))
            .collect();
        assert_eq!(
            kinds,
            [None, Some(PartKind::Handling), Some(PartKind::Tints)]
        );
        assert_eq!(car.shared[0].rows, RowSet::Names(vec!["car".into()]));
    }

    /// hazey's `"content": false` keeps the car off the car list; its engine sound is no row
    /// (`crate::sound`).
    #[test]
    fn an_s21_car_off_the_car_list() {
        let s = s21::read(
            r#"{"name": "G468", "content": false, "sound": "jugular", "live_dials": "yes"}"#,
        )
        .unwrap();
        let mut car = add_on();
        let left = s21(&mut car, &s, |p| Ok::<_, ()>(p.as_bytes().to_vec())).unwrap();
        assert_eq!(car.shared.len(), 0);
        assert_eq!(left.len(), 0);
    }

    #[test]
    fn an_s21_change_file_is_a_diff_and_any_other_the_whole_entry() {
        let diff = Diff {
            size: 4,
            fnv: 1,
            reserved: 0,
            changes: vec![Change {
                at: 1,
                bytes: vec![2],
            }],
        };
        assert_eq!(
            s21_whole(diff.encode(), 2).unwrap(),
            RowSet::Diff { diff, virt: 2 }
        );
        let mut cut = DIFF_MAGIC.to_vec();
        cut.push(1);
        assert!(s21_whole(cut, 0).is_err());
        assert_eq!(
            s21_whole(vec![1], 0).unwrap(),
            RowSet::Whole {
                bytes: vec![1].into(),
                virt: 0
            }
        );
    }

    #[test]
    fn an_oasis_handling_file_is_the_car_s_own_row() {
        let mut car = add_on();
        oasis_handling(&mut car, &[1, 2]);
        assert_eq!(
            car.handling.base,
            Base::Given(RowSet::Whole {
                bytes: vec![1, 2].into(),
                virt: 0
            })
        );
    }

    #[test]
    fn a_vicerpf_mod_s_patches_labels_and_whole_entries_by_table() {
        let mut car = add_on();
        let mut files = BTreeMap::from([
            (format!("{}{SUFFIX}", newcar::HANDLING), b"{}".to_vec()),
            ("a/b.zmt.patch.json".to_owned(), vec![0xff]),
            ("stream/car.zft".to_owned(), vec![1]),
            (format!("{}/car/vehicleinfo.zmt", newcar::METADATA), vec![2]),
            (MOD_JSON.to_owned(), b"{}".to_vec()),
            (
                format!("{LANG}french{FINAL}/global{JSON}"),
                br#"{"0x00000001": "Car"}"#.to_vec(),
            ),
            ("data.rpf/data/x.zmt".to_owned(), vec![3]),
            ("data.rpf/data/new.zmt".to_owned(), vec![4]),
            (format!("data.rpf/data/new.zmt{LIKE}"), b"x.zmt".to_vec()),
        ]);
        assert_eq!(
            vicerpf(&mut car, &files),
            Err(Error::NotText("a/b.zmt.patch.json".into()))
        );
        car.shared.clear();
        files.remove("a/b.zmt.patch.json");
        vicerpf(&mut car, &files).unwrap();
        assert_eq!(
            car.shared,
            [
                TableRows {
                    table: TableId::Text {
                        language: "french".into(),
                        table: "global".into()
                    },
                    rows: RowSet::Labels(vec![(1, "Car".into())]),
                },
                TableRows {
                    table: TableId::Handling,
                    rows: RowSet::XmlPatch("{}".into()),
                },
                TableRows {
                    table: TableId::Path("data.rpf/data/x.zmt".into()),
                    rows: RowSet::Whole {
                        bytes: vec![3].into(),
                        virt: 0
                    },
                },
            ]
        );
        files.insert(format!("{LANG}french{FINAL}/global{JSON}"), b"[]".to_vec());
        assert!(matches!(vicerpf_rows(&files), Err(Error::Labels { .. })));
    }
}
