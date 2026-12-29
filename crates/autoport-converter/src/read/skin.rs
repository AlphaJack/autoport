//! Bones between the two games: a V bone name to the donor's bone, and a donor bone to the
//! blend index a model's palette gives it.

use or_io::gta6::headerless::Palette;

/// The bone every part without a bone of its own follows.
pub const CHASSIS: &str = "chassis";

/// The donor's skeleton, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rig {
    /// Lowercase names, in skeleton order.
    pub names: Vec<String>,
    /// Name hashes, which a [`Palette::Hashes`] lists.
    pub hashes: Vec<u32>,
}

impl Rig {
    /// The donor bone named `name` (ASCII case ignored).
    #[must_use]
    pub fn bone(&self, name: &str) -> Option<usize> {
        let name = name.to_ascii_lowercase();
        self.names.iter().position(|n| *n == name)
    }

    /// The chassis bone, else the first.
    #[must_use]
    pub fn chassis(&self) -> usize {
        self.bone(CHASSIS).unwrap_or(0)
    }

    /// The donor bone a V bone's vertices follow: the same name, else the chassis.
    #[must_use]
    pub fn follow(&self, name: &str) -> usize {
        self.bone(name).unwrap_or_else(|| self.chassis())
    }

    /// The bone blend index `index` names through `palette`.
    #[must_use]
    pub fn of_index(&self, palette: &Palette, index: u16) -> Option<usize> {
        match palette {
            Palette::Own => Some(usize::from(index)),
            Palette::Hashes(h) => {
                let hash = *h.get(usize::from(index))?;
                self.hashes.iter().position(|&b| b == hash)
            }
        }
    }

    /// The blend index that names `bone` through `palette`.
    #[must_use]
    pub fn index_of(&self, palette: &Palette, bone: usize) -> Option<u16> {
        match palette {
            Palette::Own => u16::try_from(bone).ok(),
            Palette::Hashes(h) => {
                let hash = *self.hashes.get(bone)?;
                let k = h.iter().position(|&x| x == hash)?;
                u16::try_from(k).ok()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> Rig {
        Rig {
            names: vec!["root".into(), "chassis".into(), "wheel_lf".into()],
            hashes: vec![10, 20, 30],
        }
    }

    #[test]
    fn follows_by_name_else_the_chassis() {
        let r = rig();
        assert_eq!(r.follow("Wheel_LF"), 2);
        assert_eq!(r.follow("spoiler"), 1);
    }

    #[test]
    fn palettes_round_trip() {
        let r = rig();
        let hashes = Palette::Hashes(vec![30, 20]);
        assert_eq!(r.index_of(&hashes, 1), Some(1));
        assert_eq!(r.of_index(&hashes, 0), Some(2));
        assert_eq!(r.index_of(&hashes, 0), None);
        assert_eq!(r.index_of(&Palette::Own, 2), Some(2));
    }
}
