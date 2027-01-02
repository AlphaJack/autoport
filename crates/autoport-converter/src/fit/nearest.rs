//! The nearest of a set of points, through a uniform grid: a car's vertices against a donor's.

use std::collections::BTreeMap;

use crate::vector::Vector;

/// Points per cell the grid aims for.
const PER_CELL: f32 = 8.0;
/// The smallest cell edge, in metres, so a flat or single-point set still has a size.
const SMALLEST: f32 = 1e-3;
const AXES: usize = 3;

type Cell = [i32; 3];

/// Points sorted into cubic cells.
#[derive(Debug, Clone)]
pub struct Grid {
    points: Vec<[f32; 3]>,
    edge: f32,
    cells: BTreeMap<Cell, Vec<usize>>,
    /// The lowest and highest cell any point lies in.
    low: Cell,
    high: Cell,
}

impl Grid {
    #[must_use]
    pub fn new(points: Vec<[f32; 3]>) -> Self {
        let mut min = [f32::MAX; AXES];
        let mut max = [f32::MIN; AXES];
        for p in &points {
            for a in 0..AXES {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
        }
        let volume: f32 = (0..AXES).map(|a| (max[a] - min[a]).max(SMALLEST)).product();
        let count = f32::from(u16::try_from(points.len()).unwrap_or(u16::MAX)).max(1.0);
        let edge = (volume * PER_CELL / count).cbrt().max(SMALLEST);
        let mut grid = Self {
            points: Vec::new(),
            edge,
            cells: BTreeMap::new(),
            low: [i32::MAX; AXES],
            high: [i32::MIN; AXES],
        };
        for (i, p) in points.iter().enumerate() {
            let c = grid.cell(*p);
            for a in 0..AXES {
                grid.low[a] = grid.low[a].min(c[a]);
                grid.high[a] = grid.high[a].max(c[a]);
            }
            grid.cells.entry(c).or_default().push(i);
        }
        grid.points = points;
        grid
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "a car's extent in cells fits"
    )]
    fn cell(&self, p: [f32; 3]) -> Cell {
        p.map(|x| (x / self.edge).floor() as i32)
    }

    /// The index of the point nearest `p`; `None` for an empty grid.
    #[must_use]
    pub fn nearest(&self, p: [f32; 3]) -> Option<usize> {
        if self.points.is_empty() {
            return None;
        }
        let centre = self.clamped(self.cell(p));
        let mut best: Option<(f32, usize)> = None;
        let reach = (0..AXES)
            .map(|a| (self.high[a] - self.low[a]).max(0))
            .max()
            .unwrap_or(0);
        for ring in 0..=reach {
            self.visit_ring(centre, ring, |i| {
                let d = self.points[i].distance_squared(p);
                if best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, i));
                }
            });
            // Every point outside the rings seen lies at least `ring` whole cells away.
            let Ok(whole) = i16::try_from(ring) else {
                continue;
            };
            let past = (f32::from(whole) * self.edge).powi(2);
            if best.is_some_and(|(b, _)| b <= past) {
                break;
            }
        }
        best.map(|(_, i)| i)
    }

    fn clamped(&self, c: Cell) -> Cell {
        std::array::from_fn(|a| c[a].clamp(self.low[a], self.high[a]))
    }

    /// Calls `f` for each point in the cells exactly `ring` cells from `centre` on some axis.
    fn visit_ring(&self, centre: Cell, ring: i32, mut f: impl FnMut(usize)) {
        for x in -ring..=ring {
            for y in -ring..=ring {
                for z in -ring..=ring {
                    if x.abs().max(y.abs()).max(z.abs()) != ring {
                        continue;
                    }
                    let c = [centre[0] + x, centre[1] + y, centre[2] + z];
                    for &i in self.cells.get(&c).into_iter().flatten() {
                        f(i);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_a_scan_finds() {
        let points: Vec<[f32; 3]> = (0..500)
            .map(|i: u16| {
                let f = f32::from(i);
                [
                    (f * 0.37).sin() * 2.0,
                    (f * 0.11).cos(),
                    (f * 0.07).sin() * 0.5,
                ]
            })
            .collect();
        let grid = Grid::new(points.clone());
        for q in [
            [0.0, 0.0, 0.0],
            [3.0, -2.0, 1.0],
            [-1.9, 0.9, 0.2],
            [10.0, 10.0, 10.0],
        ] {
            let scan = (0..points.len())
                .min_by(|&a, &b| {
                    points[a]
                        .distance_squared(q)
                        .total_cmp(&points[b].distance_squared(q))
                })
                .unwrap();
            let found = grid.nearest(q).unwrap();
            assert_eq!(
                points[found].distance_squared(q),
                points[scan].distance_squared(q),
                "{q:?}"
            );
        }
        assert_eq!(Grid::new(Vec::new()).nearest([0.0; 3]), None);
    }
}
