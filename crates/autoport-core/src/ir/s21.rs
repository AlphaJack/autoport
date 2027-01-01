//! A [`Car`] as an s21 car's register and parts.
//!
//! What an add-on `autoport convert --type addon` writes takes from the IR besides its models and
//! records, and what `write::shared::merge` puts in the game's register and lists.
//!
//! Rows s21 has an encoding for go in: the pack's own catalogue records (`S21REG01`), `S21PSIN1`
//! fragments of the models, rims and handling lists, walk, rig and tint items. Rows it has none
//! for (vicerpf patches, field sets, whole entries, diffs of other tables) are left out with why:
//! the caller refuses the car or writes it without them.
//!
//! An `S21DIFF1` ([`Diff`]) is the decoded change of a stock entry these rows may hold, an
//! `S21REG01` ([`Fragment`]) the decoded records a car adds to the game's register.

use super::parts::s21_kind;
use super::{Base, Car, RowSet, Rows};
use crate::names::PartKind;

/// What of a car an s21 car carries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The car's own catalogue records, when it has them; else the writer makes them from the
    /// donor's (the converter's `Identity`).
    pub register: Option<Fragment>,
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

/// What starts an `S21DIFF1` file (`.s21diff`: a stock entry's changes).
pub const DIFF_MAGIC: &[u8] = b"S21DIFF1";
/// `S21DIFF1` header fields: the stock entry's size (`u64`), its FNV-1a 64 (`u64`), the change
/// count (`u32`), a `u32` kept as given; the changes from [`DIFF_CHANGES`].
pub const DIFF_SIZE: usize = 8;
pub const DIFF_FNV: usize = 16;
pub const DIFF_COUNT: usize = 24;
pub const DIFF_RESERVED: usize = 28;
pub const DIFF_CHANGES: usize = 32;

/// An `S21DIFF1`, decoded: changes to the stock entry of `size` bytes whose FNV-1a 64 is `fnv`.
///
/// `read/formats/s21.rs` `diff` decodes it, `write/s21build.rs` `apply_diff` applies it, and
/// vise-vfs takes it as a file ([`Diff::encode`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    pub size: u64,
    pub fnv: u64,
    /// The header's last `u32`, kept as given.
    pub reserved: u32,
    pub changes: Vec<Change>,
}

/// `bytes` put at `at` of the stock entry (each stored as `{offset: u32, length: u32, bytes}`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub at: u32,
    pub bytes: Vec<u8>,
}

impl Diff {
    /// The `S21DIFF1` file, as it was read.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = DIFF_MAGIC.to_vec();
        out.extend(self.size.to_le_bytes());
        out.extend(self.fnv.to_le_bytes());
        let count = u32::try_from(self.changes.len()).unwrap_or(u32::MAX);
        out.extend(count.to_le_bytes());
        out.extend(self.reserved.to_le_bytes());
        for c in &self.changes {
            out.extend(c.at.to_le_bytes());
            let len = u32::try_from(c.bytes.len()).unwrap_or(u32::MAX);
            out.extend(len.to_le_bytes());
            out.extend(&c.bytes);
        }
        out
    }
}

/// What starts an `S21REG01` file (`.s21reg`: a car's register records).
pub const FRAGMENT_MAGIC: &[u8] = b"S21REG01";
/// `S21REG01` header fields: the block, record and fix-up counts (`u32` each).
///
/// The blocks follow from [`FRAGMENT_HEAD`], each `{type: u32, length: u32, bytes padded to
/// FRAGMENT_ALIGN}`, then the records and fix-ups, `{block: u32, offset: u32}` each.
pub const FRAGMENT_TYPES: usize = 8;
pub const FRAGMENT_RECORDS: usize = 12;
pub const FRAGMENT_FIXES: usize = 16;
pub const FRAGMENT_HEAD: usize = 24;
pub const FRAGMENT_ALIGN: usize = 16;

/// An `S21REG01`, decoded: the blocks, records and references a car adds to the game's register.
///
/// The records and fix-ups (the places of references between its blocks) are places in its blocks.
///
/// `read/formats/s21.rs` `fragment` decodes it, `write/s21build/register.rs` merges it, and
/// vise-vfs takes it as a file ([`Fragment::encode`]). The padding after each block and the
/// header's last `u32` are not kept: every writer of the format writes zeros there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fragment {
    pub blocks: Vec<Block>,
    pub records: Vec<Place>,
    pub fixes: Vec<Place>,
}

/// A block of the register: its type and bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: u32,
    pub bytes: Vec<u8>,
}

/// A place in a fragment: its block (the index among the fragment's) and the offset in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub block: u32,
    pub at: u32,
}

impl Fragment {
    /// The `S21REG01` file.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes();
        let mut out = FRAGMENT_MAGIC.to_vec();
        for n in [self.blocks.len(), self.records.len(), self.fixes.len()] {
            out.extend(count(n));
        }
        out.resize(FRAGMENT_HEAD, 0);
        for b in &self.blocks {
            out.extend(b.kind.to_le_bytes());
            out.extend(count(b.bytes.len()));
            out.extend(&b.bytes);
            // padded by its own length, not to the fragment's alignment
            let padded = b.bytes.len().next_multiple_of(FRAGMENT_ALIGN);
            out.resize(out.len() + padded - b.bytes.len(), 0);
        }
        for p in self.records.iter().chain(&self.fixes) {
            out.extend(p.block.to_le_bytes());
            out.extend(p.at.to_le_bytes());
        }
        out
    }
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
        car.catalogue.base = Base::Given(RowSet::Register(Fragment::default()));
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
        assert_eq!(p.register, Some(Fragment::default()));
        assert_eq!(p.parts, [(PartKind::Handling, vec![2])]);
        assert_eq!(p.left.len(), 2, "{:?}", p.left);
    }
}
