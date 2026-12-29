//! A stub of the writer for VISE's shared-table merge at startup (VISE #615, a pull request not
//! merged): a package's `tables/tables.json` (`vise.table_merge.v1`) and its data files.
//!
//! As drafted, #615 takes the car names for the content list, one register fragment (`S21REG01`),
//! `S21PSIN1` parts by table kind and `S21DIFF1` diffs; no vicerpf patches and no rows cloned from
//! a donor. Its schema is not final, so nothing is written: [`tables`] says which of the cars'
//! rows #615 as drafted could take and which it could not, and refuses. Until #615 is merged and
//! every row has an s21 encoding, Autoport stages the shared tables itself, and must not also
//! hand vise-vfs a table it merges (the two would fight over the entry).

use super::{Car, RowSet};

/// Why the package's tables are not written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unwritten {
    /// Rows #615 as drafted has no place for, by car.
    pub left: Vec<String>,
}

impl std::fmt::Display for Unwritten {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("shared tables: staged by Autoport; VISE does not merge them at startup yet")?;
        if !self.left.is_empty() {
            write!(f, ", and its draft would not take {}", self.left.join(", "))?;
        }
        Ok(())
    }
}

impl std::error::Error for Unwritten {}

/// `tables/tables.json` and its files for `cars`.
///
/// # Errors
/// Always, until #615 is merged: [`Unwritten`] lists what it would not take.
pub fn tables(cars: &[Car]) -> Result<Vec<(String, Vec<u8>)>, Unwritten> {
    let mut left = Vec::new();
    let mut registers = 0;
    for car in cars {
        let rows = car.shared.iter().map(|t| &t.rows);
        for r in rows.chain(
            std::iter::once(&car.catalogue.base).filter_map(|b| match b {
                super::Base::Given(r) => Some(r),
                _ => None,
            }),
        ) {
            match r {
                RowSet::Register(_) => registers += 1,
                RowSet::Names(_) | RowSet::PsinAppend(_) | RowSet::Diff { .. } => {}
                other => left.push(format!("{}: {}", car.id, kind(other))),
            }
        }
        for (what, n) in [
            ("handling", car.handling.fields.len()),
            ("catalogue", car.catalogue.fields.len()),
        ] {
            if n > 0 {
                left.push(format!("{}: {n} {what} fields set", car.id));
            }
        }
        if matches!(car.catalogue.base, super::Base::CloneDonor) {
            left.push(format!("{}: catalogue rows cloned from a donor", car.id));
        }
    }
    if registers > 1 {
        left.push(format!("{registers} register fragments in one package"));
    }
    Err(Unwritten { left })
}

/// A row set's kind, for messages.
const fn kind(r: &RowSet) -> &'static str {
    match r {
        RowSet::Names(_) => "names",
        RowSet::Register(_) => "a register fragment",
        RowSet::PsinAppend(_) => "a list fragment",
        RowSet::XmlPatch(_) => "a vicerpf patch",
        RowSet::Diff { .. } => "a diff",
        RowSet::Whole { .. } => "a whole entry",
        RowSet::Merged(_) => "walk, rig or tint items",
        RowSet::Xml(_) => "V metadata",
        RowSet::Labels(_) => "labels",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CarCopy, Component, CopySource, Format};

    #[test]
    fn refused_with_what_the_draft_would_not_take() {
        let mut c = Component::new(Format::CzftAddon, "p".into(), "P");
        c.copy = Some(CarCopy {
            name: "car".into(),
            shown: "Car".into(),
            donor: Some("donor1".into()),
            source: CopySource::Models,
        });
        let mut car = Car::of(&c).remove(0);
        car.shared.push(super::super::TableRows {
            table: super::super::TableId::Handling,
            rows: RowSet::XmlPatch("{}".into()),
        });
        let e = tables(&[car]).unwrap_err();
        assert_eq!(
            e.left,
            [
                "car: a vicerpf patch",
                "car: catalogue rows cloned from a donor"
            ]
        );
        assert!(tables(&[]).is_err());
    }
}
