//! Asking the title's texture streamer for stock textures by name, as Czft's loader does for the
//! name-only entries of its `.ctex` files (`loader/src/tex.rs`, Czft, MIT).
//!
//! A replaced model is a loose file with no dependency list: vise-vfs registers the stock entry's
//! list for it, so a stock texture only the new model draws with is never read unless something
//! else keeps it loaded. A new model (an s21 car's) gets no list at all: its donor's and its own
//! `needs` are asked for the same way. The plugins make one request for every such name, on the title's script
//! thread, and say again on every tick that all of it is wanted (what the title wants of a request
//! fades unless its maker says so again). The request is never released.
//!
//! The numbers are Czft's for 1.0.2.1; the plugins check the build and both functions' first bytes
//! before calling.

/// Bytes of a function's start that are checked.
pub const HEAD_LEN: usize = 8;
/// The bits of a handle that are set once the title made a request.
const HANDLE_BITS: u32 = 0x1fff_ffff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckError {
    /// Another build than 1.0.2.1.
    Build(u32),
    /// The title image is smaller than expected.
    Small,
    /// A function's first bytes cannot be read.
    Unreadable(&'static str),
    /// A function has other first bytes.
    OtherBytes(&'static str),
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Build(build) => write!(
                f,
                "title build 0x{build:08x} is not 1.0.2.1, whose addresses are known"
            ),
            Self::Small => f.write_str("the title image is smaller than expected"),
            Self::Unreadable(name) => write!(f, "the title's {name} function cannot be read"),
            Self::OtherBytes(name) => {
                write!(f, "the title's {name} function has other first bytes")
            }
        }
    }
}

impl std::error::Error for CheckError {}

/// The COFF timestamp of 1.0.2.1, the only build whose addresses are known.
pub const TITLE_1021_TIMESTAMP: u32 = 0x6AF7_83D4;
/// `request(out handle, list, priority, kind, flag)`: makes a request for a list of names.
pub const RVA_REQUEST: usize = 0x002E_AEB0;
pub const REQUEST_HEAD: [u8; HEAD_LEN] = [0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83];
/// `wanted(handle, 0.0 to 8.0)`: how much of a request's textures is wanted.
pub const RVA_WANTED: usize = 0x0528_F760;
pub const WANTED_HEAD: [u8; HEAD_LEN] = [0x81, 0xe1, 0xff, 0xff, 0xff, 0x1f, 0x74, 0x1c];
/// The kind the title gives car models' requests.
pub const KIND: u32 = 0;
/// The priority of the car nearest the player (0 to 3).
#[doc(hidden)]
pub const PRIORITY: u8 = 3;
/// "All of it".
#[doc(hidden)]
pub const WHOLE: f32 = 8.0;
/// The handle's value before the call.
pub const NO_HANDLE: u32 = 0x8000_0000;
/// More names than this in one request: none are asked for (no pack comes close).
pub const MAX_NAMES: usize = 65_536;

/// The list `request` takes.
#[repr(C)]
#[derive(Debug)]
#[doc(hidden)]
pub struct NameList {
    pub names: *const u64,
    pub count: u32,
}

/// Whether the title made a request: only then is it worth saying it is wanted.
#[must_use]
pub const fn made(handle: u32) -> bool {
    handle & HANDLE_BITS != 0
}

/// Checks that both functions are where 1.0.2.1 has them. `read(rva, out)` fills `out` with the
/// title's bytes at `rva`, or answers `false`.
///
/// # Errors
/// Why the title is not asked: another build, an image too small, or other bytes.
pub fn check(
    build: u32,
    image_size: usize,
    mut read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<(), CheckError> {
    if build != TITLE_1021_TIMESTAMP {
        return Err(CheckError::Build(build));
    }
    for (name, rva, head) in [
        ("request", RVA_REQUEST, REQUEST_HEAD),
        ("wanted", RVA_WANTED, WANTED_HEAD),
    ] {
        if rva + head.len() > image_size {
            return Err(CheckError::Small);
        }
        let mut own = [0u8; HEAD_LEN];
        if !read(rva, &mut own) {
            return Err(CheckError::Unreadable(name));
        }
        if own != head {
            return Err(CheckError::OtherBytes(name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image() -> Vec<u8> {
        let mut img = vec![0u8; RVA_WANTED + 16];
        img[RVA_REQUEST..RVA_REQUEST + 8].copy_from_slice(&REQUEST_HEAD);
        img[RVA_WANTED..RVA_WANTED + 8].copy_from_slice(&WANTED_HEAD);
        img
    }

    fn reader(img: &[u8]) -> impl FnMut(usize, &mut [u8]) -> bool + '_ {
        |rva, out| {
            img.get(rva..rva + out.len())
                .map(|b| out.copy_from_slice(b))
                .is_some()
        }
    }

    #[test]
    fn checks_build_size_and_bytes() {
        let img = image();
        assert_eq!(check(TITLE_1021_TIMESTAMP, img.len(), reader(&img)), Ok(()));
        assert!(check(1, img.len(), reader(&img)).is_err());
        assert!(check(TITLE_1021_TIMESTAMP, RVA_WANTED, reader(&img)).is_err());
        let mut other = img;
        other[RVA_WANTED] = 0xcc;
        assert!(check(TITLE_1021_TIMESTAMP, other.len(), reader(&other)).is_err());
    }

    #[test]
    fn a_request_was_made() {
        assert!(!made(NO_HANDLE));
        assert!(made(NO_HANDLE | 5));
    }
}
