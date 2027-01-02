//! The s21 part kinds (`s21car.json` `parts`): the table each kind's items go in, and how.

use super::{RowSet, TableId, TableRows};
use crate::names::{Name as _, PartKind, S21File};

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
    pub fn table(self) -> TableId {
        match self {
            Self::Models => TableId::Models,
            Self::RaidenModels | Self::FuriaModels | Self::SultanModels => {
                TableId::ClassSheet(self.sheet().unwrap_or_default().to_owned())
            }
            Self::Walk => TableId::Walk,
            Self::Tints => TableId::Tints,
            Self::Rig => TableId::Rig,
            Self::Rims => TableId::Rims,
            Self::Handling => TableId::Handling,
            Self::Screens => TableId::Screens,
        }
    }

    /// The class sheet of the Linux port's other models lists.
    ///
    /// The sheet of the stock car each is named after (their keys in its `s21build`: `levels.rpf`,
    /// each in a nested archive of its own).
    #[must_use]
    pub const fn sheet(self) -> Option<&'static str> {
        match self {
            Self::RaidenModels => Some("vehicles_cars_electric"),
            Self::FuriaModels => Some("vehicles_cars_super"),
            Self::SultanModels => Some("vehicles_cars_sedan"),
            _ => None,
        }
    }

    /// How that table takes them.
    #[must_use]
    pub const fn how(self) -> Merge {
        match self {
            Self::Models
            | Self::RaidenModels
            | Self::FuriaModels
            | Self::SultanModels
            | Self::Rims
            | Self::Handling
            | Self::Screens => Merge::Psin,
            Self::Walk => Merge::Walk,
            Self::Tints => Merge::Tints,
            Self::Rig => Merge::Rig,
        }
    }

    /// The kind of file its items come in: a models list's `.s21models`, whichever sheet it is.
    #[must_use]
    pub const fn file(self) -> S21File {
        match self {
            Self::Models | Self::RaidenModels | Self::FuriaModels | Self::SultanModels => {
                S21File::Models
            }
            Self::Walk => S21File::Walk,
            Self::Tints => S21File::Tints,
            Self::Rig => S21File::Rig,
            Self::Rims => S21File::Rims,
            Self::Handling => S21File::Handling,
            Self::Screens => S21File::Screens,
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
    pub fn rows(self, rows: RowSet) -> TableRows {
        TableRows {
            table: self.table(),
            rows,
        }
    }
}

/// The s21 part kind of rows of `table` encoded as `rows`, when s21 has one.
#[doc(hidden)]
#[must_use]
pub fn s21_kind(table: &TableId, rows: &RowSet) -> Option<PartKind> {
    PartKind::ALL.iter().copied().find(|k| k.takes(table, rows))
}

/// A list built from the cars' parts (s21build `main.rs` `SHARED`).
#[derive(Debug)]
pub struct SharedList {
    /// The s21 part kind whose items it takes.
    pub kind: PartKind,
    pub file: &'static str,
    /// The nested archive's key (0: none).
    pub archive: u64,
    /// Its entry's key.
    pub key: u64,
    /// Whether it is a resource: its virtual block is the whole entry.
    pub resource: bool,
    /// Its path when its name is known.
    pub path: Option<&'static str>,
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

/// The tint list's entry of `common.rpf`.
pub const TINTS: u64 = 0x2479_39e0_c7e0_3c72;
/// The live displays' list, an entry of `data.rpf` (s21 part `screens`).
pub const SCREENS: u64 = 0xaa79_97c3_187b_98b9;

/// The lists built from s21 parts, in the order they are edited.
///
/// The class sheets of the Linux port's other models lists are not among them: their items go in
/// by the sheet's name, as other rows of class sheets do (`write::shared`).
pub static SHARED: [SharedList; 7] = [
    list_of(PartKind::Models, "levels.rpf", 0x9276_9c31_50ab_96c9).inside(0x3a60_648d_1ead_df1e),
    list_of(PartKind::Walk, "navmeshes.rpf", 0x9cb6_b7b0_81fc_d2d2)
        .inside(0xf657_f298_53e6_56af)
        .resource(),
    list_of(PartKind::Tints, "common.rpf", TINTS),
    list_of(PartKind::Rig, "anim.rpf", 0x27b4_0c11_f3f0_4259),
    list_of(PartKind::Rims, "levels.rpf", 0xa95e_3468_b8ac_9fca).inside(0xa823_0400_7614_c489),
    list_of(PartKind::Handling, "data.rpf", 0xffa8_4d3f_6db6_3be3)
        .at("data.rpf/data/vehiclehandling.zmt"),
    list_of(PartKind::Screens, "data.rpf", SCREENS),
];
