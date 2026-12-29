//! Texel densities, row 0 of the drawable's per-geometry table, which the texture streamer reads.
//!
//! Each is a power of 4 times its channel's area ratio, world area over texture area. `or-io` rescales a word for new vertices by the power its stock word shows,
//! and refuses a word within 5 % of no power; such a word is snapped to the nearest power first.

const BASE: f64 = 4.0;

/// World area over texture area of `triangles`; 0 where either is 0.
#[must_use]
pub fn ratio(positions: &[[f32; 3]], triangles: &[[u32; 3]], uvs: &[[f32; 2]]) -> f64 {
    let (mut world, mut texture) = (0.0f64, 0.0f64);
    for t in triangles {
        let corner = |k: usize| {
            let i = t[k] as usize;
            Some((positions.get(i)?.map(f64::from), uvs.get(i)?.map(f64::from)))
        };
        let (Some((p0, ua)), Some((p1, ub)), Some((p2, uc))) = (corner(0), corner(1), corner(2))
        else {
            continue;
        };
        let (along, across): ([f64; 3], [f64; 3]) = (
            std::array::from_fn(|k| p1[k] - p0[k]),
            std::array::from_fn(|k| p2[k] - p0[k]),
        );
        let cross = [
            along[1].mul_add(across[2], -(along[2] * across[1])),
            along[2].mul_add(across[0], -(along[0] * across[2])),
            along[0].mul_add(across[1], -(along[1] * across[0])),
        ];
        world += cross.iter().map(|x| x * x).sum::<f64>().sqrt();
        texture += (ub[0] - ua[0])
            .mul_add(uc[1] - ua[1], -((ub[1] - ua[1]) * (uc[0] - ua[0])))
            .abs();
    }
    if world == 0.0 || texture == 0.0 {
        0.0
    } else {
        world / texture
    }
}

/// `old` times the power of 4 nearest `stored / old` (1 where `stored` is not above 0); `None`
/// where `old` is not above 0.
#[must_use]
pub fn snapped(stored: f32, old: f64) -> Option<f32> {
    if old <= 0.0 || !old.is_finite() {
        return None;
    }
    let stored = f64::from(stored);
    let power = if stored > 0.0 && stored.is_finite() {
        BASE.powf((stored / old).log(BASE).round())
    } else {
        1.0
    };
    #[expect(clippy::cast_possible_truncation, reason = "a density stored as f32")]
    Some((old * power) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_square_over_a_quarter_tile() {
        let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        let uv = [[0.0, 0.0], [0.5, 0.0], [0.0, 0.5]];
        assert!((ratio(&p, &[[0, 1, 2]], &uv) - 4.0).abs() < 1e-9);
        assert_eq!(ratio(&p, &[[0, 1, 2]], &[[0.0; 2]; 3]), 0.0);
    }

    #[test]
    fn snaps_to_the_nearest_power() {
        assert_eq!(snapped(30.0, 1.0), Some(16.0));
        assert_eq!(snapped(50.0, 2.0), Some(32.0));
        assert_eq!(snapped(0.0, 2.0), Some(2.0));
        assert_eq!(snapped(5.0, 0.0), None);
    }
}
