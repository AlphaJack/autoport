//! What of a car a component changes ([`Aspects`]), as its reader tells: two packs replacing one
//! stock car clash only on what both change of it (`plan.rs`). A byte range tells its own
//! ([`crate::ir::Range::changes`]), by the game file and the entry it falls in.

use std::fmt;

use super::TableId;
use crate::audio::ARCHIVE as AUDIO;

/// A part of a car a component may change. Its rows of the game's tables are told apart by the
/// table ([`Aspect::of_table`]): two packs changing other tables of one car both load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Aspect {
    /// Its models and their textures: the stream files of the model (`<model>*.zft`, `.ztd`,
    /// `.dgtex`, ...).
    Models,
    /// Its sound: sound banks and objects (`audio.rpf`), its own recorded engine sound.
    Sound,
    /// Its handling rows (`vehiclehandling`).
    Handling,
    /// Its catalogue and register records (`lights_and_vehicleinfo`) and its place on the car
    /// list (`vehiclecontent`).
    Catalogue,
    /// Its rows of the vehicle class sheets (`vehicles_cars_compact`, ...).
    Classes,
    /// Its lamps: the game's light presets (`am_lights_proxy`).
    Lamps,
    /// Its shown names: the text tables (`global`).
    Labels,
    /// Its walk list entry.
    Walk,
    /// Its items of the rig set manager.
    Rig,
    /// Its wheels list rows.
    Rims,
    /// Its paint recipes.
    Tints,
    /// Its row of the live displays' list.
    Screens,
    /// Anything else of the game's files.
    Other,
}

impl Aspect {
    /// Every aspect, in the order they are told.
    pub const EVERY: [Self; 13] = [
        Self::Models,
        Self::Sound,
        Self::Handling,
        Self::Catalogue,
        Self::Classes,
        Self::Lamps,
        Self::Labels,
        Self::Walk,
        Self::Rig,
        Self::Rims,
        Self::Tints,
        Self::Screens,
        Self::Other,
    ];

    const fn bit(self) -> u16 {
        match self {
            Self::Models => 1,
            Self::Sound => 1 << 1,
            Self::Handling => 1 << 2,
            Self::Catalogue => 1 << 3,
            Self::Classes => 1 << 4,
            Self::Lamps => 1 << 5,
            Self::Labels => 1 << 6,
            Self::Walk => 1 << 7,
            Self::Rig => 1 << 8,
            Self::Rims => 1 << 9,
            Self::Tints => 1 << 10,
            Self::Screens => 1 << 11,
            Self::Other => 1 << 12,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Models => "models",
            Self::Sound => "sound",
            Self::Handling => "handling",
            Self::Catalogue => "catalogue",
            Self::Classes => "class sheets",
            Self::Lamps => "lamps",
            Self::Labels => "labels",
            Self::Walk => "walk",
            Self::Rig => "rig",
            Self::Rims => "rims",
            Self::Tints => "tints",
            Self::Screens => "screens",
            Self::Other => "other files",
        }
    }

    /// What of a car its rows of `table` change.
    #[must_use]
    pub fn of_table(table: &TableId) -> Self {
        match table {
            TableId::Catalogue | TableId::Content => Self::Catalogue,
            TableId::Handling => Self::Handling,
            TableId::ClassSheet(_) | TableId::Models => Self::Classes,
            TableId::Rims => Self::Rims,
            TableId::Walk => Self::Walk,
            TableId::Rig => Self::Rig,
            TableId::Tints => Self::Tints,
            TableId::Screens => Self::Screens,
            TableId::Text { .. } => Self::Labels,
            TableId::Path(_) | TableId::V(_) | TableId::Entry { .. } => Self::Other,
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
pub struct Aspects(u16);

impl Aspects {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self((1 << Aspect::EVERY.len()) - 1);
    /// What byte ranges of a game file other than `audio.rpf` may change: all but the sound.
    pub const NOT_SOUND: Self = Self::ALL.without(Self::of(Aspect::Sound));

    /// What byte ranges of the game file `file` may change: of `audio.rpf` only the sound, of any
    /// other anything but it.
    #[must_use]
    pub fn in_file(file: &str) -> Self {
        if file.eq_ignore_ascii_case(AUDIO) {
            Self::of(Aspect::Sound)
        } else {
            Self::NOT_SOUND
        }
    }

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
        assert_eq!(Aspects::in_file("AUDIO.rpf"), sound);
        assert_eq!(Aspects::in_file("levels.rpf"), Aspects::NOT_SOUND);
    }

    /// Rows of each table tell their own part; the handling and the catalogue are apart.
    #[test]
    fn tables_tell_their_part() {
        let of = |t: &TableId| Aspects::of(Aspect::of_table(t));
        assert!(
            of(&TableId::Handling)
                .and(of(&TableId::Catalogue))
                .is_empty()
        );
        assert_eq!(of(&TableId::Content), of(&TableId::Catalogue));
        assert_eq!(Aspect::of_table(&TableId::Models), Aspect::Classes);
        let text = TableId::Text {
            language: "american".into(),
            table: "global".into(),
        };
        assert_eq!(Aspect::of_table(&text), Aspect::Labels);
        assert_eq!(
            Aspect::of_table(&TableId::Path("x.zmt".into())),
            Aspect::Other
        );
        assert_eq!(
            Aspects::of(Aspect::Handling)
                .with(Aspect::Catalogue)
                .to_string(),
            "handling, catalogue"
        );
    }
}
