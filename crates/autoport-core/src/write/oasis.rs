//! PROJECT OASIS `.viCAR` add-ons name no donor: the stock car is found from the car's
//! `<id>_vehicleinfostr.zmt`.
//!
//! That file is the donor's own `vehicleinfostr` with one 8-byte slot cleared, the one the
//! streaming parts table's owner record points at (`desktop/GarageRegistration.cs`, `Identify`).
//! OASIS matches the cleared file against a table of its own; Autoport clears the same slot in
//! each stock car's file and compares.

use std::fmt;
use std::path::Path;

use crate::error::{self, FileError};
use crate::files::Files;
use crate::write::carcopy::{self, Game};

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

#[derive(Debug)]
pub enum Error {
    Car(carcopy::Error),
    File(FileError),
    /// The car's `_vehicleinfostr.zmt` has no owner slot to clear.
    NoSlot,
    /// No stock car's `vehicleinfostr` is the car's with the slot cleared.
    NoMatch {
        cars: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Car(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
            Self::NoSlot => f.write_str("_vehicleinfostr.zmt: no streaming parts owner slot"),
            Self::NoMatch { cars } => write!(
                f,
                "_vehicleinfostr.zmt is none of the {cars} stock cars' with its owner slot cleared"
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

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*b.get(at..)?.first_chunk()?))
}

/// The resource offset a pointer at `at` points to.
fn pointee(b: &[u8], at: usize) -> Option<usize> {
    let p = u32_at(b, at)?.checked_sub(VIRTUAL)?;
    usize::try_from(p).ok()
}

/// `file` (a loose `vehicleinfostr`) after its head, with the owner slot cleared as OASIS does
/// (the last owner record counts). `None` without one.
#[must_use]
pub fn cleared(file: &[u8]) -> Option<Vec<u8>> {
    let mut body = file.get(HEAD..)?.to_vec();
    let dir = pointee(&body, DIRECTORY)?;
    let count = u16::from_le_bytes(*body.get(COUNT..)?.first_chunk()?);
    let owner = (0..usize::from(count))
        .rev()
        .map(|i| dir + RECORD * i)
        .find(|&p| u32_at(&body, p) == Some(OWNER))?;
    let slot = pointee(&body, owner + BLOCK)? + SLOT_AT;
    body.get_mut(slot..slot + SLOT)?.fill(0);
    Some(body)
}

/// The folder of a `.viCAR`'s models and data files, in its package folder.
pub const RESOURCES: &str = "resources";

/// The stock car whose `vehicleinfostr` is the car's in `resources` (`<id>_vehicleinfostr.zmt`)
/// with the owner slot cleared.
///
/// # Errors
/// The file does not read or has no slot, the title's cars do not read, or none matches.
pub fn donor(game: &mut Game, resources: &Path, id: &str) -> Result<String, Error> {
    let path = resources.join(format!("{id}_vehicleinfostr.zmt"));
    let file = game
        .files()
        .read(&path)
        .map_err(error::at(&path))
        .map_err(Error::File)?;
    let want = cleared(&file).ok_or(Error::NoSlot)?;
    let cars = game.cars()?;
    for car in &cars {
        let stock = game.info_strings(car)?;
        if stock.and_then(|s| cleared(&s)).is_some_and(|s| s == want) {
            return Ok(car.clone());
        }
    }
    Err(Error::NoMatch { cars: cars.len() })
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

    #[test]
    fn no_owner_record_no_slot() {
        let mut f = file([0; 8]);
        f[HEAD + 0x110] = 0;
        assert_eq!(cleared(&f), None);
        assert_eq!(cleared(b"RSC8"), None);
    }
}
