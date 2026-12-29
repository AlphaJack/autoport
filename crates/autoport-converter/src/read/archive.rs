//! The V models, texture dictionaries and metadata files an archive holds (a mod's `dlc.rpf`, RPF7), nested
//! archives included, as most V car mods ship them.

use std::sync::Arc;

use bytes::Bytes;
use or_io::container::rpf::{RpfArchive, RpfNode};

use crate::Error;

/// The extensions taken (models, texture dictionaries, metadata), and a nested archive's.
const MODEL: &str = "yft";
const DICTIONARY: &str = "ytd";
const META: &str = "meta";
const NESTED: &str = "rpf";
/// What a car's close-up model and texture dictionary add to its name.
const HI_MODEL: &str = "_hi";
const HI_DICTIONARY: &str = "+hi";

/// What a file of the archive is, by its name.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Kind {
    /// A model (`.yft`) of the car `car` ([`car`]).
    Model { car: String },
    /// A texture dictionary (`.ytd`) of the car `car`: `<car>.ytd` or `<car>+hi.ytd`.
    Dictionary { car: String },
    /// A metadata file (`handling.meta`).
    Meta,
    /// An archive nested in it (`.rpf`); one that opens gives its own files instead.
    Nested,
}

impl Kind {
    /// The kind of the file `name` (lowercase), when it is one that is taken.
    #[must_use]
    pub fn of(name: &str) -> Option<Self> {
        let (stem, extension) = name.rsplit_once('.')?;
        match extension {
            MODEL => Some(Self::Model {
                car: car(name).to_owned(),
            }),
            DICTIONARY => Some(Self::Dictionary {
                car: stem.strip_suffix(HI_DICTIONARY).unwrap_or(stem).to_owned(),
            }),
            META => Some(Self::Meta),
            NESTED => Some(Self::Nested),
            _ => None,
        }
    }
}

/// A file of the archive: its name, lowercase, its kind, and its bytes; or why it was not read.
#[derive(Debug)]
pub struct Found {
    pub name: String,
    pub kind: Kind,
    pub bytes: Result<Bytes, or_io::Error>,
}

/// Every model, texture dictionary and metadata file of the archive `bytes`, with those of the
/// archives nested in it.
///
/// # Errors
/// `bytes` is not an archive `or-io` reads.
pub fn files(bytes: Vec<u8>) -> Result<Vec<Found>, Error> {
    let archive = RpfArchive::from_bytes(bytes).map_err(Error::Source)?;
    let mut out = Vec::new();
    within(&Arc::new(archive), &mut out);
    Ok(out)
}

fn within(archive: &Arc<RpfArchive>, out: &mut Vec<Found>) {
    let mut nodes: Vec<(u32, String)> = Vec::new();
    archive.walk(|node: &RpfNode, _| {
        if !node.is_dir() {
            nodes.push((node.entry_index(), node.name().to_ascii_lowercase()));
        }
    });
    for (entry, name) in nodes {
        let Some(kind) = Kind::of(&name) else {
            continue;
        };
        let bytes = if kind == Kind::Nested {
            match archive.open_nested(entry) {
                Ok(inner) => {
                    within(&Arc::new(inner), out);
                    continue;
                }
                Err(e) => Err(e),
            }
        } else {
            archive.read_entry(entry).map(Bytes::from)
        };
        out.push(Found { name, kind, bytes });
    }
}

/// The car a model file names: its stem, less `_hi`.
#[must_use]
pub fn car(name: &str) -> &str {
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    stem.strip_suffix(HI_MODEL).unwrap_or(stem)
}

#[cfg(test)]
mod tests {
    use super::{Kind, car};

    #[test]
    fn names_pair_by_car() {
        let model = |c: &str| Some(Kind::Model { car: c.into() });
        let dictionary = |c: &str| Some(Kind::Dictionary { car: c.into() });
        assert_eq!(car("elegy2_hi.yft"), "elegy2");
        assert_eq!(Kind::of("elegy2_hi.yft"), model("elegy2"));
        assert_eq!(Kind::of("elegy2.yft"), model("elegy2"));
        assert_eq!(Kind::of("elegy2.ytd"), dictionary("elegy2"));
        assert_eq!(Kind::of("elegy2+hi.ytd"), dictionary("elegy2"));
        assert_eq!(Kind::of("handling.meta"), Some(Kind::Meta));
        assert_eq!(Kind::of("readme.txt"), None);
    }
}
