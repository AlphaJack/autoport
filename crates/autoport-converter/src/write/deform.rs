//! Channel 33, eight bytes per vertex that the game's damage deformation reads, for new vertices:
//! each takes the record of the nearest rigid donor vertex on the same bone.
//!
//! The idea is Vehicle Forge's (`compiler/donor_deformation.py`, `transfer`), which copies the
//! record whole. Where lane 0 sets bit 15, lane 0 is `0x8000 | bone` and lanes 1 to 3 a reference
//! position, `(q - 32768) / 8192` m, the vertex's own moved by an offset (`or-io`'s
//! `reference.rs`); there the copy keeps the sample's offset from its own position rather than
//! its position. A record of the other form is copied as it is.

use std::collections::BTreeMap;

use or_io::gta6::headerless::{Channel, Geometry, Model};

use crate::fit::nearest::Grid;
use crate::read::skin::Rig;

/// Channel 33's index, bytes per record, and the DXGI code of its four 16-bit lanes.
pub const CHANNEL: u8 = 33;
pub const RECORD: usize = 8;
pub const CODE: u8 = 0x10;
/// Channel 20, the blend indices; its one-index forms are one or two bytes.
const JOINTS: u8 = 20;
const ONE_INDEX: [u8; 2] = [1, 2];
/// Channel 16, the weights, which only skinned geometries hold.
const WEIGHTS: u8 = 16;
/// Lane 0's bit 15, and the reference position's scale and centre.
pub const OWNED: u16 = 0x8000;
const UNITS: f32 = 8192.0;
const CENTRE: f32 = 32768.0;
const CENTRE_LANE: u16 = 0x8000;
const AXES: usize = 3;

pub type Record = [u8; RECORD];
/// A rigid donor vertex: its position and record.
pub type Sample = ([f32; 3], Record);

/// A geometry's channel 33 when it is the deformation record form.
#[must_use]
pub fn channel(g: &Geometry) -> Option<&Channel> {
    g.channels
        .iter()
        .find(|c| c.index == CHANNEL && c.code == CODE && usize::from(c.size) == RECORD)
}

/// The donor's rigid vertices at one level, by bone.
#[derive(Debug, Clone)]
pub struct Samples {
    by_bone: BTreeMap<usize, (Grid, Vec<Sample>)>,
    chassis: usize,
}

impl Samples {
    /// The records of every rigid geometry of `models` (blend indices of one index, no weights).
    #[must_use]
    pub fn of(models: &[Model], rig: &Rig) -> Self {
        let mut rows: BTreeMap<usize, Vec<Sample>> = BTreeMap::new();
        for model in models {
            let Ok(palette) = &model.palette else {
                continue;
            };
            for g in model.geometries.iter().flatten() {
                for (bone, row) in rigid(g, |i| rig.of_index(palette, i)) {
                    rows.entry(bone).or_default().push(row);
                }
            }
        }
        Self::from_rows(rows, rig.chassis())
    }

    /// Samples from rows already sorted by bone.
    #[must_use]
    pub fn from_rows(rows: BTreeMap<usize, Vec<Sample>>, chassis: usize) -> Self {
        let by_bone = rows
            .into_iter()
            .map(|(bone, list)| (bone, (Grid::new(list.iter().map(|r| r.0).collect()), list)))
            .collect();
        Self { by_bone, chassis }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_bone.is_empty()
    }

    /// The record for a new vertex at `p` on `bone`: from that bone's samples, else the
    /// chassis's, else the largest set's. `None` with no samples.
    #[must_use]
    pub fn record(&self, bone: usize, p: [f32; 3]) -> Option<Record> {
        let (grid, list) = self
            .by_bone
            .get(&bone)
            .or_else(|| self.by_bone.get(&self.chassis))
            .or_else(|| self.by_bone.values().max_by_key(|(_, l)| l.len()))?;
        let (at, record) = list[grid.nearest(p)?];
        Some(moved(at, record, p))
    }
}

/// Each vertex of a rigid geometry with a record, as (bone, (position, record)).
fn rigid(g: &Geometry, bone_of: impl Fn(u16) -> Option<usize>) -> Vec<(usize, Sample)> {
    let one_index = g
        .channels
        .iter()
        .any(|c| c.index == JOINTS && ONE_INDEX.contains(&c.size));
    let skinned = g.channels.iter().any(|c| c.index == WEIGHTS);
    let (Some(c), Ok(positions), Some((_, joints))) =
        (channel(g), &g.positions, g.vertices.joints.first())
    else {
        return Vec::new();
    };
    if !one_index || skinned {
        return Vec::new();
    }
    let stream = g.vertex_data.get(c.offset as usize..).unwrap_or_default();
    let records = stream.as_chunks::<RECORD>().0;
    (positions.iter().zip(joints).zip(records))
        .filter_map(|((p, j), r)| Some((bone_of(j[0])?, (*p, *r))))
        .collect()
}

fn lanes(r: Record) -> [u16; 4] {
    std::array::from_fn(|k| u16::from_le_bytes([r[2 * k], r[2 * k + 1]]))
}

/// `record`, sampled at `at`, for a vertex at `p`.
#[must_use]
pub fn moved(at: [f32; 3], record: Record, p: [f32; 3]) -> Record {
    let l = lanes(record);
    if l[0] & OWNED == 0 {
        return record;
    }
    let mut out = record;
    for a in 0..AXES {
        let reference = (f32::from(l[a + 1]) - CENTRE) / UNITS;
        let q = (p[a] + reference - at[a]).mul_add(UNITS, CENTRE).round();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped"
        )]
        let q = q.clamp(0.0, f32::from(u16::MAX)) as u16;
        out[2 * (a + 1)..2 * (a + 2)].copy_from_slice(&q.to_le_bytes());
    }
    out
}

/// A bit-15 record that names `p` as its own reference, under `lane0` (which sets bit 15).
#[must_use]
pub fn own(lane0: u16, p: [f32; 3]) -> Record {
    let mut zero = [0u8; RECORD];
    zero[..2].copy_from_slice(&lane0.to_le_bytes());
    for a in 1..=AXES {
        zero[2 * a..2 * a + 2].copy_from_slice(&CENTRE_LANE.to_le_bytes());
    }
    moved([0.0; AXES], zero, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(l: [u16; 4]) -> Record {
        let mut r = [0u8; RECORD];
        for k in 0..4 {
            r[2 * k..2 * k + 2].copy_from_slice(&l[k].to_le_bytes());
        }
        r
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "test metres"
    )]
    fn quantum(m: f32) -> u16 {
        m.mul_add(UNITS, CENTRE) as u16
    }

    #[test]
    fn a_bit_15_record_keeps_its_offset() {
        // Sample at x = 1 m with reference 1.5 m: offset 0.5 m. A vertex at 2 m takes 2.5 m.
        let q = |m: f32| quantum(m);
        let r = record([OWNED | 7, q(1.5), q(0.0), q(0.0)]);
        let out = lanes(moved([1.0, 0.0, 0.0], r, [2.0, 0.0, 0.0]));
        assert_eq!(out, [OWNED | 7, q(2.5), q(0.0), q(0.0)]);
    }

    #[test]
    fn a_cell_record_is_copied() {
        let r = record([12, 1, 2, 3]);
        assert_eq!(moved([0.0; 3], r, [3.0, 1.0, 0.0]), r);
    }

    #[test]
    fn own_names_its_position() {
        let q = |m: f32| quantum(m);
        assert_eq!(
            lanes(own(OWNED, [1.0, -0.5, 0.25])),
            [OWNED, q(1.0), q(-0.5), q(0.25)]
        );
    }

    #[test]
    fn takes_the_nearest_on_the_bone_else_the_chassis() {
        let mut rows = BTreeMap::new();
        rows.insert(
            3,
            vec![
                ([0.0; 3], record([1, 0, 0, 0])),
                ([5.0, 0.0, 0.0], record([2, 0, 0, 0])),
            ],
        );
        rows.insert(9, vec![([0.0; 3], record([9, 0, 0, 0]))]);
        let s = Samples::from_rows(rows, 9);
        assert_eq!(lanes(s.record(3, [4.0, 0.0, 0.0]).unwrap())[0], 2);
        assert_eq!(lanes(s.record(40, [4.0, 0.0, 0.0]).unwrap())[0], 9);
    }
}
