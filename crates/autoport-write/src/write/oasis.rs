//! PROJECT OASIS `.viCAR` add-ons name no donor: the stock car is found from the car's
//! `<id>_vehicleinfostr.zmt`.
//!
//! That file is the donor's own `vehicleinfostr` with one 8-byte slot cleared, the one the
//! streaming parts table's owner record points at (`desktop/GarageRegistration.cs`, `Identify`).
//! OASIS matches the cleared file against a table of its own; Autoport clears the same slot in
//! each stock car's file and compares.
//!
//! A loose add-on set with no declaration (Vehicle Forge's layout without its package file, the
//! Mercedes A45 S) is found the same way ([`nearest`]), a few changed bytes allowed.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::write::carcopy::{self, Game};
use autoport_ir::error::{self, FileError};
use autoport_ir::le::{u16_at, u32_at};
use autoport_ir::names::OASIS_RESOURCES;

/// The loose file's head (`RSC8`, version, flags, size words).
const HEAD: usize = 16;
/// Where the resource's pointers point from.
const VIRTUAL: u32 = 0x5000_0000;
/// In the resource: the pointer to the directory, and its record count (u16).
const DIRECTORY: usize = 56;
const COUNT: usize = 76;
/// A directory record: its key (u32) first, the pointer to its block at [`BLOCK`].
const RECORD: usize = 16;
const BLOCK: usize = 8;
/// The record of the streaming parts table's owner.
const OWNER: u32 = 0xf142_44fd;
/// In the owner's block, the slot: 8 bytes at [`SLOT_AT`].
const SLOT_AT: usize = 8;
const SLOT: usize = 8;
/// Bytes a loose set's `vehicleinfostr` may differ in from its donor's, owner slot cleared (the
/// Mercedes A45 S: 4, a field of its own; the Ford Mustang GT3: none).
pub const LOOSE_CHANGED: usize = 64;

#[derive(Debug)]
pub enum Error {
    Car(carcopy::Error),
    File(FileError),
    /// The car's `_vehicleinfostr.zmt` has no owner slot to clear.
    NoSlot,
    /// No stock car's `vehicleinfostr` is the car's with the slot cleared, but for at most `most`
    /// bytes.
    NoMatch {
        cars: usize,
        most: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Car(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::NoSlot => f.write_str("_vehicleinfostr.zmt: no streaming parts owner slot"),
            Self::NoMatch { cars, most: 0 } => write!(
                f,
                "_vehicleinfostr.zmt is none of the {cars} stock cars' with its owner slot cleared"
            ),
            Self::NoMatch { cars, most } => write!(
                f,
                "_vehicleinfostr.zmt is none of the {cars} stock cars' with its owner slot cleared, \
                 within {most} bytes; no donor known for its catalogue rows"
            ),
        }
    }
}

impl std::error::Error for Error {}

impl From<carcopy::Error> for Error {
    fn from(e: carcopy::Error) -> Self {
        Self::Car(e)
    }
}

/// The resource offset a pointer at `at` points to.
fn pointee(b: &[u8], at: usize) -> Option<usize> {
    let p = u32_at(b, at).ok()?.checked_sub(VIRTUAL)?;
    usize::try_from(p).ok()
}

/// `file` (a loose `vehicleinfostr`) after its head, with the owner slot cleared as OASIS does
/// (the last owner record counts). `None` without one.
#[must_use]
pub fn cleared(file: &[u8]) -> Option<Vec<u8>> {
    let mut body = file.get(HEAD..)?.to_vec();
    let dir = pointee(&body, DIRECTORY)?;
    let count = u16_at(&body, COUNT).ok()?;
    let owner = (0..usize::from(count))
        .rev()
        .map(|i| dir + RECORD * i)
        .find(|&p| u32_at(&body, p) == Ok(OWNER))?;
    let slot = pointee(&body, owner + BLOCK)? + SLOT_AT;
    body.get_mut(slot..slot + SLOT)?.fill(0);
    Some(body)
}

/// The folder of a `.viCAR`'s models and data files in its package folder `pack`.
#[must_use]
pub fn resources(pack: &Path) -> PathBuf {
    pack.join(OASIS_RESOURCES)
}

/// The stock car whose `vehicleinfostr` is the car's in `resources` (`<id>_vehicleinfostr.zmt`)
/// with the owner slot cleared.
///
/// # Errors
/// The file does not read or has no slot, the game's cars do not read, or none matches.
pub fn donor(game: &mut Game, resources: &Path, id: &str) -> Result<String, Error> {
    matching(game, &resources.join(format!("{id}_vehicleinfostr.zmt")), 0)
}

/// The stock car a loose add-on set was copied from, by its `<car>_vehicleinfostr.zmt` at `path`.
///
/// The one whose `vehicleinfostr`, owner slots cleared, differs from the set's in the fewest bytes,
/// at most [`LOOSE_CHANGED`] (the first of the game's list when two are as near).
///
/// # Errors
/// As [`donor`].
pub fn nearest(game: &mut Game, path: &Path) -> Result<String, Error> {
    matching(game, path, LOOSE_CHANGED)
}

/// How many bytes the two differ in; `None` for two lengths.
fn changed([a, b]: [&[u8]; 2]) -> Option<usize> {
    (a.len() == b.len()).then(|| a.iter().zip(b).filter(|(x, y)| x != y).count())
}

/// The nearest stock car so far: its name and the bytes it differs in.
#[derive(Debug, Default)]
struct Nearest(Option<(usize, String)>);

impl Nearest {
    /// Takes `car` when it differs in at most `most` bytes, and fewer than the nearest so far.
    fn offer(&mut self, car: &str, bytes: Option<usize>, most: usize) {
        let Some(n) = bytes.filter(|n| *n <= most) else {
            return;
        };
        if self.0.as_ref().is_none_or(|(best, _)| n < *best) {
            self.0 = Some((n, car.to_owned()));
        }
    }
}

fn matching(game: &mut Game, path: &Path, most: usize) -> Result<String, Error> {
    let file = game
        .files()
        .read(path)
        .map_err(error::at(path))
        .map_err(Error::File)?;
    let want = cleared(&file).ok_or(Error::NoSlot)?;
    let cars = game.cars()?;
    let mut near = Nearest::default();
    for car in &cars {
        let stock = game.info_strings(car)?.and_then(|s| cleared(&s));
        near.offer(car, stock.and_then(|s| changed([&s, &want])), most);
        if near.0.as_ref().is_some_and(|(n, _)| *n == 0) {
            break;
        }
    }
    near.0.map(|(_, car)| car).ok_or(Error::NoMatch {
        cars: cars.len(),
        most,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loose file whose directory (at 0x100) has an owner record pointing at 0x200.
    fn file(slot: [u8; 8]) -> Vec<u8> {
        let mut b = vec![0u8; HEAD + 0x300];
        let body = &mut b[HEAD..];
        body[DIRECTORY..DIRECTORY + 4].copy_from_slice(&(VIRTUAL + 0x100).to_le_bytes());
        body[COUNT..COUNT + 2].copy_from_slice(&2u16.to_le_bytes());
        body[0x110..0x114].copy_from_slice(&OWNER.to_le_bytes());
        body[0x118..0x11c].copy_from_slice(&(VIRTUAL + 0x200).to_le_bytes());
        body[0x208..0x210].copy_from_slice(&slot);
        b
    }

    #[test]
    fn clears_the_owner_slot_only() {
        let a = cleared(&file(*b"donor123")).unwrap();
        let b = cleared(&file(*b"newcar45")).unwrap();
        assert_eq!(a, b);
        assert_eq!(a, cleared(&file([0; 8])).unwrap());
        assert_eq!(a.len(), 0x300);
        let mut other = file(*b"donor123");
        other[HEAD + 0x2ff] = 1;
        assert_ne!(cleared(&other).unwrap(), a);
    }

    /// A loose set's file may differ in a few bytes: the nearest car within the bound is its donor.
    #[test]
    fn the_nearest_stock_file_within_the_bound() {
        let mut near = Nearest::default();
        near.offer("far", changed([b"abcdef", b"xyzdef"]), 2);
        near.offer("other length", changed([b"abc", b"abcdef"]), 2);
        assert!(near.0.is_none());
        near.offer("two", changed([b"abxxef", b"abcdef"]), 2);
        near.offer("one", changed([b"abcxef", b"abcdef"]), 2);
        near.offer("also one", changed([b"abcdex", b"abcdef"]), 2);
        assert_eq!(near.0, Some((1, "one".to_owned())));
        let e = Error::NoMatch { cars: 3, most: 64 };
        assert!(e.to_string().contains("within 64 bytes"));
    }

    #[test]
    fn no_owner_record_no_slot() {
        let mut f = file([0; 8]);
        f[HEAD + 0x110] = 0;
        assert_eq!(cleared(&f), None);
        assert_eq!(cleared(b"RSC8"), None);
    }
}
