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
//! `S21REG01` ([`Fragment`]) the decoded records a car adds to the game's register, an `S21PSIN1`
//! ([`Append`]) the decoded rows a car appends to a `PSIN` list.

use super::parts::s21_kind;
use super::{Base, Car, RowSet, Rows};
use crate::names::PartKind;

/// What of a car an s21 car carries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parts {
    /// The car's own catalogue records, when it has them; else the writer makes them from the
    /// donor's (the converter's `Identity`).
    pub register: Option<Fragment>,
    /// Parts by kind, in the car's order: rows of the kind's list, decoded ([`RowSet::s21_part`]
    /// encodes one).
    pub parts: Vec<(PartKind, RowSet)>,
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
        match s21_kind(&t.table, &t.rows) {
            Some(kind) => out.parts.push((kind, t.rows.clone())),
            // s21carloader puts each car on the content list by its name
            None if matches!(t.rows, RowSet::Names(_)) => {}
            None => out.left.push(left_out(&Unencoded {
                what: &format!("{:?}", t.table),
                how: "these rows",
            })),
        }
    }
    out
}

impl RowSet {
    /// The rows as an s21 part file (`.s21<kind>`), when they are a part's: an append, a walk
    /// entry, tint or rig items.
    #[must_use]
    pub fn s21_part(&self) -> Option<Vec<u8>> {
        match self {
            Self::PsinAppend(a) => Some(a.encode()),
            Self::Walk(w) => Some(w.encode().to_vec()),
            Self::Tints(text) => Some(text.as_bytes().to_vec()),
            Self::RigItems(b) => Some(b.clone()),
            _ => None,
        }
    }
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
        let mut out = FRAGMENT_MAGIC.to_vec();
        for n in [self.blocks.len(), self.records.len(), self.fixes.len()] {
            out.extend(le32(n));
        }
        out.resize(FRAGMENT_HEAD, 0);
        for b in &self.blocks {
            out.extend(b.kind.to_le_bytes());
            out.extend(le32(b.bytes.len()));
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

/// The size of a walk entry (`.s21walk`): its key, then its value, a `u64` each.
pub const WALK_ENTRY: usize = 16;

/// A walk list entry (`.s21walk`), decoded: `read/formats/s21.rs` `walk` decodes it, and
/// `s21build::register::walk_merge` adds it by its key, the first entry of a key kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkEntry {
    pub key: u64,
    pub value: u64,
}

impl WalkEntry {
    /// The entry as the walk list holds it.
    #[must_use]
    pub fn encode(self) -> [u8; WALK_ENTRY] {
        let mut out = [0; WALK_ENTRY];
        let (key, value) = out.split_at_mut(size_of::<u64>());
        key.copy_from_slice(&self.key.to_le_bytes());
        value.copy_from_slice(&self.value.to_le_bytes());
        out
    }
}

/// What starts an `S21PSIN1` file (`.s21models`, `.s21rims`, `.s21handling`: rows appended to a
/// `PSIN` list).
pub const APPEND_MAGIC: &[u8] = b"S21PSIN1";

/// An `S21PSIN1`, decoded: what a car appends to a `PSIN` list (s21build `psin_append`).
///
/// `read/formats/s21.rs` `append` decodes it, `write/s21build/psin_diff.rs` makes one from a pack's
/// list, `write/s21build/lists.rs` applies it, and [`Append::encode`] writes it as a file. After
/// the magic come the counts of the four lists (`u32` each), then each list in turn, every number
/// a `u32`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Append {
    /// Bytes put at the end of a block: `{block, length, bytes}`.
    pub parts: Vec<Part>,
    /// References in those bytes: `{block, offset, target block, target offset}`.
    pub fixes: Vec<Reference>,
    /// Items after an array that ends its block: `{block, offset of the array, item size, count,
    /// items}`.
    pub appended: Vec<Items>,
    /// Arrays moved to their block's end with items after them: as `appended`, then the alignment.
    pub moved: Vec<Moved>,
}

/// Bytes an [`Append`] puts at the end of `block`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub block: u32,
    pub bytes: Vec<u8>,
}

/// A reference at `from`, to `to` (a block's bytes after its stock ones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reference {
    pub from: Place,
    pub to: Place,
}

/// Items of `size` bytes for the array at `array`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Items {
    pub array: Place,
    pub size: u32,
    /// Each `size` bytes, all of them first, then each item's references.
    pub items: Vec<Item>,
}

/// An item and its references: `{count, {offset in the item, target block, target offset}...}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub bytes: Vec<u8>,
    /// Offsets in the item, and their targets.
    pub references: Vec<(u32, Place)>,
}

/// An array moved to the end of its block, aligned to `align`, with items after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub items: Items,
    pub align: u32,
}

/// `n` as the little-endian `u32` the s21 files count in (saturated).
#[must_use]
pub fn le32(n: usize) -> [u8; size_of::<u32>()] {
    u32::try_from(n).unwrap_or(u32::MAX).to_le_bytes()
}

impl Items {
    fn encode(&self, out: &mut Vec<u8>) {
        for w in [self.array.block, self.array.at, self.size] {
            out.extend(w.to_le_bytes());
        }
        out.extend(le32(self.items.len()));
    }

    fn encode_items(&self, out: &mut Vec<u8>) {
        for i in &self.items {
            out.extend(&i.bytes);
        }
        for i in &self.items {
            out.extend(le32(i.references.len()));
            for (at, to) in &i.references {
                for w in [*at, to.block, to.at] {
                    out.extend(w.to_le_bytes());
                }
            }
        }
    }
}

impl Append {
    /// The `S21PSIN1` file.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = APPEND_MAGIC.to_vec();
        for n in [
            self.parts.len(),
            self.fixes.len(),
            self.appended.len(),
            self.moved.len(),
        ] {
            out.extend(le32(n));
        }
        for p in &self.parts {
            out.extend(p.block.to_le_bytes());
            out.extend(le32(p.bytes.len()));
            out.extend(&p.bytes);
        }
        for r in &self.fixes {
            for w in [r.from.block, r.from.at, r.to.block, r.to.at] {
                out.extend(w.to_le_bytes());
            }
        }
        for x in &self.appended {
            x.encode(&mut out);
            x.encode_items(&mut out);
        }
        for m in &self.moved {
            m.items.encode(&mut out);
            out.extend(m.align.to_le_bytes());
            m.items.encode_items(&mut out);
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
                rows: RowSet::PsinAppend(Append::default()),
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
        assert_eq!(
            p.parts,
            [(PartKind::Handling, RowSet::PsinAppend(Append::default()))]
        );
        assert_eq!(p.left.len(), 2, "{:?}", p.left);
    }
}
