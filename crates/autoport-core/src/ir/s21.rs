//! A [`Car`] as an s21 car's register and parts.
//!
//! What an add-on `autoport convert --type addon` writes takes from the IR besides its models and
//! records, and what `write::shared::merge` puts in the game's register and lists.
//!
//! Rows s21 has an encoding for go in: the pack's own catalogue records (`S21REG01`), `S21PSIN1`
//! fragments of the models, rims and handling lists, walk, rig and tint items. Rows it has none
//! for (vicerpf patches, field sets, whole entries, diffs of other tables) are left out with why:
//! the caller refuses the car or writes it without them.

use super::parts::s21_kind;
use super::{Base, Car, RowSet, Rows};
use crate::names::PartKind;

/// What of a car an s21 car carries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The car's own catalogue records, when it has them; else the writer makes them from the
    /// donor's (the converter's `Identity`).
    pub register: Option<Vec<u8>>,
    /// Parts by kind, in the car's order.
    pub parts: Vec<(PartKind, Vec<u8>)>,
    /// Rows left out, and why.
    pub left: Vec<String>,
}

/// Rows of `what` that have no s21 encoding, as `how` sets them.
struct Unencoded<'a> {
    what: &'a str,
    how: &'a str,
}

/// Why `rows` are left out, for [`Parts::left`].
fn left_out(rows: &Unencoded<'_>) -> String {
    format!("{}: {} has no s21 encoding", rows.what, rows.how)
}

/// Field sets over the donor's rows, which s21 has no encoding for.
fn fields<F>(what: &str, rows: &Rows<F>, out: &mut Vec<String>) {
    if !rows.fields.is_empty() {
        let how = format!("{} fields set", rows.fields.len());
        out.push(left_out(&Unencoded { what, how: &how }));
    }
}

#[must_use]
pub fn parts(car: &Car) -> Parts {
    let mut out = Parts::default();
    match &car.catalogue.base {
        Base::Given(RowSet::Register(r)) => out.register = Some(r.clone()),
        Base::Given(_) => out.left.push(left_out(&Unencoded {
            what: "catalogue",
            how: "its own rows",
        })),
        Base::Stock | Base::CloneDonor => {}
    }
    if let Base::Given(_) = car.handling.base {
        out.left.push(left_out(&Unencoded {
            what: "handling",
            how: "its own row",
        }));
    }
    fields("catalogue", &car.catalogue, &mut out.left);
    fields("handling", &car.handling, &mut out.left);
    for t in &car.shared {
        let bytes = match &t.rows {
            RowSet::PsinAppend(b) | RowSet::Merged(b) => Some(b),
            _ => None,
        };
        match (s21_kind(&t.table, &t.rows), bytes) {
            (Some(kind), Some(b)) => out.parts.push((kind, b.clone())),
            // s21carloader puts each car on the content list by its name
            _ if matches!(t.rows, RowSet::Names(_)) => {}
            _ => out.left.push(left_out(&Unencoded {
                what: &format!("{:?}", t.table),
                how: "these rows",
            })),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Format, HandlingField, Kind, Origin, TableId, TableRows};

    #[test]
    fn s21_encodable_rows_go_in_others_are_left_out() {
        let from = Origin {
            format: Some(Format::RangeDat),
            path: "p".into(),
            label: "P".into(),
            pack: String::new(),
        };
        let stock = "donor1".into();
        let mut car = Car::new("donor1", Kind::Replace { stock }, from);
        car.catalogue.base = Base::Given(RowSet::Register(vec![1]));
        car.handling.fields.push(HandlingField {
            record: 1,
            path: "00000002".into(),
            values: vec![1.0],
        });
        car.shared = vec![
            TableRows {
                table: TableId::Handling,
                rows: RowSet::PsinAppend(vec![2]),
            },
            TableRows {
                table: TableId::Content,
                rows: RowSet::Names(vec!["car".into()]),
            },
            TableRows {
                table: TableId::Handling,
                rows: RowSet::XmlPatch("{}".into()),
            },
        ];
        let p = parts(&car);
        assert_eq!(p.register, Some(vec![1]));
        assert_eq!(p.parts, [(PartKind::Handling, vec![2])]);
        assert_eq!(p.left.len(), 2, "{:?}", p.left);
    }
}
