//! The boxes the game culls and streams by, refitted to the geometries written.
//!
//! Each model's table at +0x18 holds the union of its geometries, then one box per geometry; the
//! drawable has a sphere at +0x20 and a box at +0x30. `or-io` refits the texture streamer's row 4
//! boxes itself.
//!
//! A box is two `f32` quadruples, the low corner and the high, each with its `x` again as its
//! fourth word, as stock files have it.

use crate::read::layout::{ModelOf, drawable, model, pointee};

/// A model's box table pointer, and one entry's bytes.
const TABLE: usize = 0x18;
const ENTRY: usize = 32;
/// The drawable's sphere (centre and radius) and box corners.
const SPHERE: usize = 0x20;
const BOX_LOW: usize = 0x30;
const BOX_HIGH: usize = 0x40;
const AXES: usize = 3;
const FLOAT: usize = 4;
/// A corner's words: its three axes and `x` again.
const CORNER: usize = 4;

/// A box as its low and high corners.
pub type Bounds = ([f32; AXES], [f32; AXES]);

/// The box around `points`; `None` for none.
#[must_use]
pub fn around(points: &[[f32; AXES]]) -> Option<Bounds> {
    let first = *points.first()?;
    Some(points.iter().fold((first, first), |(lo, hi), p| {
        (
            std::array::from_fn(|k| lo[k].min(p[k])),
            std::array::from_fn(|k| hi[k].max(p[k])),
        )
    }))
}

/// Boxes joined.
trait Union {
    /// The box around both.
    #[must_use]
    fn union(self, b: Self) -> Self;
}

impl Union for Bounds {
    fn union(self, b: Self) -> Self {
        (
            std::array::from_fn(|k| self.0[k].min(b.0[k])),
            std::array::from_fn(|k| self.1[k].max(b.1[k])),
        )
    }
}

fn float(v: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(v.get(at..at + FLOAT)?.try_into().ok()?))
}

fn put(v: &mut [u8], at: usize, x: f32) -> Option<()> {
    v.get_mut(at..at + FLOAT)?.copy_from_slice(&x.to_le_bytes());
    Some(())
}

fn corner(v: &[u8], at: usize) -> Option<[f32; AXES]> {
    let mut c = [0.0; AXES];
    for (k, x) in c.iter_mut().enumerate() {
        *x = float(v, at + FLOAT * k)?;
    }
    Some(c)
}

/// What follows a corner's three words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fourth {
    /// Its `x` again: a geometry's or a model's box.
    Padded,
    /// Nothing of the corner: the drawable's box and sphere.
    Bare,
}

/// Writes `c` at `at`, and its `x` as the fourth word when `Padded`.
fn set_corner(v: &mut [u8], at: usize, c: [f32; AXES], fourth: Fourth) -> Option<()> {
    for (k, x) in c.iter().enumerate() {
        put(v, at + FLOAT * k, *x)?;
    }
    if fourth == Fourth::Padded {
        put(v, at + FLOAT * AXES, c[0])?;
    }
    Some(())
}

fn entry(v: &[u8], at: usize) -> Option<Bounds> {
    corner(v, at).zip(corner(v, at + FLOAT * CORNER))
}

fn set_entry(v: &mut [u8], at: usize, b: Bounds) -> Option<()> {
    set_corner(v, at, b.0, Fourth::Padded)?;
    set_corner(v, at + FLOAT * CORNER, b.1, Fourth::Padded)
}

/// Each `(level, model, geometry, box)` of `written` set in its model's table.
///
/// Each touched model's union and the drawable's box and sphere grow to hold them; `None` where
/// the layout is not the one measured.
pub fn refit(v: &mut [u8], written: &[(usize, usize, usize, Bounds)]) -> Option<()> {
    let mut models: Vec<(usize, usize)> = Vec::new();
    for &(level, m, g, b) in written {
        let (at, count) = model(v, ModelOf { level, model: m })?;
        if g >= count {
            return None;
        }
        let table = pointee(v, at + TABLE)?;
        set_entry(v, table + ENTRY * (g + 1), b)?;
        if !models.contains(&(table, count)) {
            models.push((table, count));
        }
    }
    let d = drawable(v)?;
    let mut whole: Option<Bounds> = corner(v, d + BOX_LOW).zip(corner(v, d + BOX_HIGH));
    for (table, count) in models {
        let mut joined: Option<Bounds> = None;
        for g in 0..count {
            let b = entry(v, table + ENTRY * (g + 1))?;
            joined = Some(joined.map_or(b, |j| j.union(b)));
        }
        let joined = joined?;
        set_entry(v, table, joined)?;
        whole = Some(whole.map_or(joined, |w| w.union(joined)));
    }
    let (lo, hi) = whole?;
    set_corner(v, d + BOX_LOW, lo, Fourth::Bare)?;
    set_corner(v, d + BOX_HIGH, hi, Fourth::Bare)?;
    let centre: [f32; AXES] = std::array::from_fn(|k| lo[k].midpoint(hi[k]));
    let radius = (0..AXES)
        .map(|k| (hi[k] - centre[k]).powi(2))
        .sum::<f32>()
        .sqrt();
    set_corner(v, d + SPHERE, centre, Fourth::Bare)?;
    put(v, d + SPHERE + FLOAT * AXES, radius)
}

#[cfg(test)]
mod tests {
    use super::{Union, around};

    #[test]
    fn boxes_hold_their_points() {
        let b = around(&[[0.0, 1.0, -1.0], [2.0, -1.0, 0.5]]).unwrap();
        assert_eq!(b, ([0.0, -1.0, -1.0], [2.0, 1.0, 0.5]));
        assert_eq!(around(&[]), None);
        let u = b.union(([-1.0, 0.0, 0.0], [1.0, 3.0, 0.0]));
        assert_eq!(u, ([-1.0, -1.0, -1.0], [2.0, 3.0, 0.5]));
    }
}
