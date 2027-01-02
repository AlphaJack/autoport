//! Why an s21 car can't be made: variants a caller can match, written out where the command line
//! prints them.

use std::fmt;

use autoport_ir::le;
use autoport_read::model::Failure;

use super::car::LONGEST;
use autoport_write::write::register;

/// Why an s21 car can't be made over the donor.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refused {
    /// A register, or a little-endian word of a game file, does not read.
    Register(register::Error),
    /// The game entry `what` does not read.
    Unread {
        what: String,
        error: Failure,
    },
    /// No class sheet reads; the first one's reason.
    NoSheet(Option<Box<Self>>),
    /// The donor is in no class sheet that reads.
    NoClass(String),
    /// A file changed for the car is not as long as the game's.
    Length,
    /// The game's paint recipe list.
    TintsUnlaid,
    /// The donor shares its paint recipes with another car.
    SharedTints(String),
    /// The car is not an add-on over a donor (its id).
    NotAddOn(String),
    /// The car has catalogue records of its own (its name).
    OwnRecords(String),
    /// The car's own catalogue values do not go in its model record.
    Catalogue(Failure),
    /// The new car's name can't be used.
    Name(Name),
    /// A converted model is missing: `<donor><suffix>`.
    NoModel(String),
    /// A sheet of the donor, `<donor>/<sheet>`, does not name the donor.
    Unnamed(String),
    /// The donor's reflection shape is not of the kind the port copies.
    ReflectionKind(String),
    /// A class sheet is not a `PSIN` file.
    NotSheet,
    /// A class sheet has none, or more than one, of this part.
    NoPart(u32),
    /// A car is not in the compact class's sheet.
    NotCompact(String),
    DonorRow,
    /// The donor is not in this class sheet.
    NotInSheet(String),
    UnknownPart,
    ManyModels,
    /// The model is not a loose resource.
    Loose(Failure),
    NoVirtual,
    /// The model does not carry the donor's model name, `<donor><suffix>`.
    ModelName(String),
    ModelUnlaid,
    NoDetail,
    Distance,
    /// The car's VISE package can't be written: why.
    Package(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Register(e) => write!(f, "{e}"),
            Self::Unread { what, error } => write!(f, "{what} not read: {error}"),
            Self::NoSheet(why) => {
                f.write_str("the game's files could not be read: ")?;
                why.as_ref().map_or(Ok(()), |w| write!(f, "{w}"))
            }
            Self::NoClass(donor) => write!(
                f,
                "the class of {donor} was not found: pick another (four-wheeled) donor"
            ),
            Self::Length => f.write_str("a changed file is not as long as the game's"),
            Self::TintsUnlaid => f.write_str("the game's recipe list is not laid out as expected"),
            Self::SharedTints(donor) => write!(
                f,
                "{donor} shares its recipes with another car: pick another donor"
            ),
            Self::NotAddOn(id) => write!(f, "{id}: not an add-on over a donor"),
            Self::OwnRecords(name) => {
                write!(
                    f,
                    "{name}: catalogue records of its own are not written yet"
                )
            }
            Self::Catalogue(e) => write!(f, "the car's catalogue values: {e}"),
            Self::Name(why) => write!(f, "{why}"),
            Self::NoModel(model) => write!(f, "the model file {model}.zft is missing"),
            Self::Unnamed(sheet) => {
                write!(f, "{sheet} does not name its car: pick another donor")
            }
            Self::ReflectionKind(donor) => write!(
                f,
                "{donor}'s reflection shape is of another kind: pick another donor"
            ),
            Self::NotSheet => f.write_str("a class sheet is not the expected kind of file"),
            Self::NoPart(ty) => write!(f, "a class sheet has no single part {ty:08x}"),
            Self::NotCompact(car) => write!(f, "{car} is not in the compact class's sheet"),
            Self::DonorRow => f.write_str("the donor's row in its class sheet is not as expected"),
            Self::NotInSheet(donor) => write!(f, "{donor} is not in this class sheet"),
            Self::UnknownPart => f.write_str(
                "the donor's model row has a part this port does not know: pick another donor",
            ),
            Self::ManyModels => f.write_str(
                "the donor uses more model files than the usual three: pick another donor",
            ),
            Self::Loose(e) => write!(f, "{e}"),
            Self::NoVirtual => f.write_str("the model has no virtual section"),
            Self::ModelName(model) => write!(
                f,
                "the model does not carry the name {model}: was it made for this donor?"
            ),
            Self::ModelUnlaid => f.write_str("the model is not laid out as expected"),
            Self::NoDetail => f.write_str("the model has no first detail level"),
            Self::Distance => f.write_str("the model's switch distance is not as expected"),
            Self::Package(why) => write!(f, "the VISE package: {why}"),
        }
    }
}

impl std::error::Error for Refused {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Register(e) => Some(e),
            Self::Unread { error: e, .. } | Self::Loose(e) | Self::Catalogue(e) => Some(e.error()),
            _ => None,
        }
    }
}

impl From<register::Error> for Refused {
    fn from(e: register::Error) -> Self {
        Self::Register(e)
    }
}

/// A word past the end of a game file, as the register says it.
impl From<le::Short> for Refused {
    fn from(e: le::Short) -> Self {
        Self::Register(e.into())
    }
}

/// Why the new car's name can't name a car made over the donor.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Name {
    /// It does not start with a small letter or a digit.
    Start,
    /// It has a character other than small letters, digits and `_`.
    Letters,
    /// It is longer than the donor's name, which it takes the place of.
    LongerThan(String),
    /// It is longer than the game takes.
    TooLong,
    /// It is the donor's own.
    Donor,
}

impl fmt::Display for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start => {
                f.write_str("the short name needs small letters and numbers, like golfgti")
            }
            Self::Letters => {
                f.write_str("the short name can only have small letters, numbers and _")
            }
            Self::LongerThan(donor) => write!(
                f,
                "the short name can be at most {} long here (as long as {donor})",
                donor.len()
            ),
            Self::TooLong => write!(f, "the short name can be at most {LONGEST} long"),
            Self::Donor => f.write_str("the short name must not be the donor's own"),
        }
    }
}
