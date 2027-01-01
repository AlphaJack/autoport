//! The s21 part kinds (`s21car.json` `parts`): the table each kind's items go in, and how.

use super::{RowSet, TableId, TableRows};
use crate::names::{Name as _, PartKind};

/// How a table built from s21 parts takes the cars' items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Merge {
    /// `S21PSIN1` fragments appended.
    Psin,
    /// Walk entries added by key.
    Walk,
    /// XML items after the last.
    Tints,
    /// Items before the end marker.
    Rig,
}

/// The table each part kind's items go in, and how (s21build `main.rs` `SHARED`).
impl PartKind {
    /// The table its items go in.
    #[must_use]
    pub const fn table(self) -> TableId {
        match self {
            Self::Models => TableId::Models,
            Self::Walk => TableId::Walk,
            Self::Tints => TableId::Tints,
            Self::Rig => TableId::Rig,
            Self::Rims => TableId::Rims,
            Self::Handling => TableId::Handling,
        }
    }

    /// How that table takes them.
    #[must_use]
    pub const fn how(self) -> Merge {
        match self {
            Self::Models | Self::Rims | Self::Handling => Merge::Psin,
            Self::Walk => Merge::Walk,
            Self::Tints => Merge::Tints,
            Self::Rig => Merge::Rig,
        }
    }

    /// Whether rows of `table` encoded as `rows` are items of this kind.
    #[must_use]
    pub fn takes(self, table: &TableId, rows: &RowSet) -> bool {
        let encoded = matches!(
            (rows, self.how()),
            (RowSet::PsinAppend(_), Merge::Psin)
                | (RowSet::Walk(_), Merge::Walk)
                | (RowSet::Tints(_), Merge::Tints)
                | (RowSet::RigItems(_), Merge::Rig)
        );
        self.table() == *table && encoded
    }

    /// `rows`, items of this kind, in its table.
    #[must_use]
    pub const fn rows(self, rows: RowSet) -> TableRows {
        TableRows {
            table: self.table(),
            rows,
        }
    }
}

/// The s21 part kind of rows of `table` encoded as `rows`, when s21 has one.
#[must_use]
pub(crate) fn s21_kind(table: &TableId, rows: &RowSet) -> Option<PartKind> {
    PartKind::ALL.iter().copied().find(|k| k.takes(table, rows))
}
