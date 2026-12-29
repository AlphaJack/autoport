//! Vectors of three: the products, and a bone's position from its inverse bind, which reading and
//! fitting share.

/// Below this a determinant counts as none.
const TINY: f32 = 1e-12;

/// Vectors as values. Each operation takes the vector it acts on first: `a.minus(b)` is `a - b`.
pub trait Vector: Copy {
    /// The sum.
    #[must_use]
    fn plus(self, b: Self) -> Self;
    /// The difference: `self - b`.
    #[must_use]
    fn minus(self, b: Self) -> Self;
    /// The squared distance to `b`.
    #[must_use]
    fn distance_squared(self, b: Self) -> f32;
}

impl<const N: usize> Vector for [f32; N] {
    fn plus(self, b: Self) -> Self {
        std::array::from_fn(|k| self[k] + b[k])
    }

    fn minus(self, b: Self) -> Self {
        std::array::from_fn(|k| self[k] - b[k])
    }

    fn distance_squared(self, b: Self) -> f32 {
        (0..N).map(|k| (self[k] - b[k]).powi(2)).sum()
    }
}

/// The products of vectors of three.
pub trait Products: Copy {
    /// The dot product.
    #[must_use]
    fn dot(self, b: Self) -> f32;
    /// The cross product: `self` turned into `b`.
    #[must_use]
    fn cross(self, b: Self) -> Self;
}

impl Products for [f32; 3] {
    fn dot(self, b: Self) -> f32 {
        self[0].mul_add(b[0], self[1].mul_add(b[1], self[2] * b[2]))
    }

    fn cross(self, b: Self) -> Self {
        [
            self[1].mul_add(b[2], -(self[2] * b[1])),
            self[2].mul_add(b[0], -(self[0] * b[2])),
            self[0].mul_add(b[1], -(self[1] * b[0])),
        ]
    }
}

/// A bone's position from its inverse bind (three columns, then the translation): `-inverse(M) t`.
#[must_use]
pub fn origin(columns: [[f32; 3]; 4]) -> Option<[f32; 3]> {
    let [c0, c1, c2, t] = columns;
    // Rows of inverse(M) are the cross products of M's columns over its determinant.
    let rows = [c1.cross(c2), c2.cross(c0), c0.cross(c1)];
    let det = c0.dot(rows[0]);
    if det.abs() < TINY {
        return None;
    }
    Some(std::array::from_fn(|k| -rows[k].dot(t) / det))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bone_s_origin_inverts_its_bind() {
        // A bone at (1, 2, 3), turned 90 degrees about z: inverse bind is transpose(R) and -transpose(R) p.
        let columns = [
            [0.0, -1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [-2.0, 1.0, -3.0],
        ];
        let p = origin(columns).unwrap();
        assert!(
            (p[0] - 1.0).abs() < 1e-6 && (p[1] - 2.0).abs() < 1e-6 && (p[2] - 3.0).abs() < 1e-6
        );
    }
}
