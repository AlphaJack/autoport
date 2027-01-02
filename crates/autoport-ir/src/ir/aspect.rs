//! What of a car a component changes ([`Aspects`]), as its reader tells: two packs replacing one
//! stock car clash only on what both change of it (`plan.rs`).

use std::fmt;

/// A part of a car a component may change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Aspect {
    /// Its models and their textures: the stream files of the model (`<model>*.zft`, `.ztd`,
    /// `.dgtex`, ...).
    Models,
    /// Its sound: sound banks and objects (`audio.rpf`), its own recorded engine sound.
    Sound,
    /// Its rows of the game's tables (handling, catalogue, class and lamp fields, ...).
    Tables,
    /// Anything else of the game's files.
    Other,
}

impl Aspect {
    /// Every aspect, in the order they are told.
    pub const EVERY: [Self; 4] = [Self::Models, Self::Sound, Self::Tables, Self::Other];

    const fn bit(self) -> u8 {
        match self {
            Self::Models => 1,
            Self::Sound => 2,
            Self::Tables => 4,
            Self::Other => 8,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Models => "models",
            Self::Sound => "sound",
            Self::Tables => "table rows",
            Self::Other => "other files",
        }
    }
}

impl fmt::Display for Aspect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// A set of [`Aspect`]s. A reader that does not tell what its component changes leaves it
/// [`Aspects::ALL`]: it clashes with any other replacement of the same car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aspects(u8);

impl Aspects {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(
        Aspect::Models.bit() | Aspect::Sound.bit() | Aspect::Tables.bit() | Aspect::Other.bit(),
    );
    /// What byte ranges of a game file other than `audio.rpf` may change: all but the sound.
    pub const NOT_SOUND: Self = Self::ALL.without(Self::of(Aspect::Sound));

    #[must_use]
    pub const fn of(a: Aspect) -> Self {
        Self(a.bit())
    }

    /// These and `a`.
    #[must_use]
    pub const fn with(self, a: Aspect) -> Self {
        Self(self.0 | a.bit())
    }

    /// These and those of `b`.
    #[must_use]
    pub const fn or(self, b: Self) -> Self {
        Self(self.0 | b.0)
    }

    /// Those both these and `b` hold.
    #[must_use]
    pub const fn and(self, b: Self) -> Self {
        Self(self.0 & b.0)
    }

    /// These but those of `b`.
    #[must_use]
    pub const fn without(self, b: Self) -> Self {
        Self(self.0 & !b.0)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn has(self, a: Aspect) -> bool {
        self.0 & a.bit() != 0
    }

    /// Whether every one of these is one of `b`'s.
    #[must_use]
    pub const fn within(self, b: Self) -> bool {
        self.0 & !b.0 == 0
    }

    /// Each aspect held, in [`Aspect::EVERY`]'s order.
    #[must_use]
    pub fn each(self) -> impl Iterator<Item = Aspect> {
        Aspect::EVERY.into_iter().filter(move |a| self.has(*a))
    }
}

impl FromIterator<Aspect> for Aspects {
    fn from_iter<I: IntoIterator<Item = Aspect>>(it: I) -> Self {
        it.into_iter().fold(Self::NONE, Self::with)
    }
}

/// `models, sound`; `nothing` when empty.
impl fmt::Display for Aspects {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("nothing");
        }
        for (i, a) in self.each().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{a}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_of_aspects() {
        let models = Aspects::of(Aspect::Models);
        let sound = Aspects::of(Aspect::Sound);
        assert!(models.and(sound).is_empty());
        assert_eq!(models.or(sound).to_string(), "models, sound");
        assert_eq!(Aspects::NOT_SOUND.and(sound), Aspects::NONE);
        assert!(models.within(Aspects::NOT_SOUND) && !sound.within(Aspects::NOT_SOUND));
        assert_eq!(Aspect::EVERY.into_iter().collect::<Aspects>(), Aspects::ALL);
        assert_eq!(Aspects::ALL.without(Aspects::NOT_SOUND), sound);
        assert_eq!(Aspects::NONE.to_string(), "nothing");
    }
}
