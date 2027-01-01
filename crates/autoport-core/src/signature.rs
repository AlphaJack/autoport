//! The game's archive signature check, turned off in memory.
//!
//! So the game loads files rebuilt with their table in the clear (vicerpf `rebuild`), as
//! s21carloader's loader does (`signature_check_off`, s21carloader by S21, MIT, THIRD-PARTY.txt).
//!
//! The check is found by its bytes in the image's executable sections, not by address: `mov
//! al,[rdx+8]; test al,1; sete dl; jmp` ("check this archive's signature?"). Found exactly once,
//! its `sete dl` becomes `xor dl,dl; nop` ("no"); otherwise the game is left alone, and so are the
//! files that need it ([`crate::session::Session::unsigned`]). The hosts read and write the
//! memory; this module finds the place.

use memchr::memmem;

use crate::foreign::{self, Held};
use crate::le;

/// The check's bytes.
pub const PATTERN: [u8; 9] = [0x8A, 0x42, 0x08, 0xA8, 0x01, 0x0F, 0x94, 0xC2, 0xE9];
/// Where in [`PATTERN`] the bytes written start.
pub const AT: usize = 5;
/// `sete dl`, as the game has it.
pub const ON: [u8; 3] = [0x0F, 0x94, 0xC2];
/// `xor dl,dl; nop`.
pub const OFF: [u8; 3] = [0x30, 0xD2, 0x90];
/// [`PATTERN`] with the check off already: [`OFF`] where [`ON`] was.
///
/// vicerpf's loader (`vicerpf_mods.dll`, which ViceHook's installer puts in its mods folder) writes
/// the same bytes at the same place (vicerpf-modloader `vicerpf_mods.cpp`, `patchSignatureCheck`).
pub const PATTERN_OFF: [u8; 9] = [0x8A, 0x42, 0x08, 0xA8, 0x01, 0x30, 0xD2, 0x90, 0xE9];

/// Bytes read at once while scanning.
const STEP: usize = 1 << 20;
/// Bytes of the image's headers read for its sections.
pub const HEADERS: usize = 0x1000;
/// `IMAGE_SCN_MEM_EXECUTE`.
const EXECUTE: usize = 0x2000_0000;
/// `e_lfanew`'s place in the DOS header.
const LFANEW: usize = 0x3C;
/// Bytes of the COFF header after `PE\0\0`, and of a section header.
const COFF: usize = 20;
const SECTION: usize = 40;

/// Why the check is left on.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The image's headers do not read as a PE image's.
    #[error("the game image's headers do not read")]
    Headers,
    /// The check's bytes are in the image this many times, not once.
    #[error("found {0} times in the game, left alone")]
    Found(usize),
    /// The image's bytes at this RVA can't be read.
    #[error("the game image at +0x{0:x} can't be read")]
    Unread(usize),
    /// The host refused to write the bytes.
    #[error("{0} failed")]
    Refused(&'static str),
    /// The host gave no game image.
    #[error("the host gave no game image")]
    NoImage,
    /// Another mod patches the place, or will at boot: left to it.
    #[error("another mod patches it; left to that mod")]
    Taken,
    /// Another mod's patch is over the place, read: left to it.
    #[error("another mod patches it: {0}; left to that mod")]
    Held(Held),
}

/// A section of the image: where it starts (RVA) and its size in memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub rva: usize,
    pub size: usize,
}

impl From<le::Short> for Error {
    fn from(_: le::Short) -> Self {
        Self::Headers
    }
}

/// The `u16` at `at` of `b` as a size.
fn u16_at(b: &[u8], at: usize) -> Result<usize, Error> {
    Ok(usize::from(le::u16_at(b, at)?))
}

/// The `u32` at `at` of `b` as a size.
fn u32_at(b: &[u8], at: usize) -> Result<usize, Error> {
    let v = le::u32_at(b, at)?;
    usize::try_from(v).map_err(|_| Error::Headers)
}

/// `PE\0\0`, at `e_lfanew`.
const PE: [u8; 4] = *b"PE\0\0";
/// In the COFF header: the section count, the optional header's size.
const SECTIONS: usize = 2;
const OPTIONAL: usize = 16;
/// In a section header: its size in memory, its RVA, its flags.
const SIZE: usize = 8;
const RVA: usize = 12;
const FLAGS: usize = 36;

/// The executable sections of the image whose first [`HEADERS`] bytes are `headers`.
///
/// # Errors
/// They are not a PE image's headers.
pub fn executable_sections(headers: &[u8]) -> Result<Vec<Section>, Error> {
    let pe = u32_at(headers, LFANEW)?;
    if le::bytes_at(headers, pe) != Ok(PE) {
        return Err(Error::Headers);
    }
    let coff = pe + PE.len();
    let count = u16_at(headers, coff + SECTIONS)?;
    let optional = u16_at(headers, coff + OPTIONAL)?;
    let first = coff + COFF + optional;
    let mut out = Vec::new();
    for k in 0..count {
        let s = first + k * SECTION;
        let flags = u32_at(headers, s + FLAGS)?;
        if flags & EXECUTE != 0 {
            let size = u32_at(headers, s + SIZE)?;
            let rva = u32_at(headers, s + RVA)?;
            out.push(Section { rva, size });
        }
    }
    Ok(out)
}

/// The RVA to write [`OFF`] at: the one place of [`PATTERN`] in `sections` plus [`AT`]. `read`
/// fills a buffer with the image's bytes at an RVA, or says it can't.
///
/// # Errors
/// The pattern is there other than once, or a section can't be read.
pub fn find(
    sections: &[Section],
    read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<usize, Error> {
    find_once(sections, &PATTERN, read).map(|rva| rva + AT)
}

/// The RVA to write [`OFF`] at, and what is there now: [`PATTERN`] found once; else, when it is
/// nowhere, [`PATTERN_OFF`] found once, the check another mod turned off before (memory read as it
/// is now, as on VISE).
///
/// # Errors
/// Neither is there exactly once, or a section can't be read.
pub fn find_live(
    sections: &[Section],
    mut read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<(usize, Live), Error> {
    match find_once(sections, &PATTERN, &mut read) {
        Ok(rva) => Ok((rva + AT, Live::On)),
        Err(Error::Found(0)) => {
            find_once(sections, &PATTERN_OFF, read).map(|rva| (rva + AT, Live::Off))
        }
        Err(e) => Err(e),
    }
}

/// The RVAs in `sections` that `hits` gives, read a step at a time with `read` (as [`find`]).
///
/// `hits` pushes the offsets in a chunk of the runs of `len` bytes it takes that start in it,
/// plus whatever offset it adds. A chunk is a step and the `len - 1` bytes after it, so a run
/// across a step's end is whole in the chunk it starts in, and counted there alone.
fn scan(
    sections: &[Section],
    len: usize,
    mut hits: impl FnMut(&[u8], &mut Vec<usize>),
    mut read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<Vec<usize>, Error> {
    let mut found = Vec::new();
    let mut here = Vec::new();
    let mut buf = vec![0u8; STEP + len - 1];
    for s in sections.iter().filter(|s| s.size >= len) {
        let mut at = 0;
        while at + len <= s.size {
            let n = (s.size - at).min(buf.len());
            let rva = s.rva + at;
            if !read(rva, &mut buf[..n]) {
                return Err(Error::Unread(rva));
            }
            here.clear();
            hits(&buf[..n], &mut here);
            found.extend(here.iter().map(|k| rva + k));
            at += STEP;
        }
    }
    Ok(found)
}

/// The one RVA of `found`.
fn one(found: &[usize]) -> Result<usize, Error> {
    match found {
        [one] => Ok(*one),
        _ => Err(Error::Found(found.len())),
    }
}

/// The RVA of the one place of `pattern` in `sections`, read a step at a time with `read` (as
/// [`find`]).
///
/// # Errors
/// The pattern is empty or there other than once, or a section can't be read.
pub fn find_once(
    sections: &[Section],
    pattern: &[u8],
    read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<usize, Error> {
    if pattern.is_empty() {
        return Err(Error::Found(0));
    }
    let finder = memmem::Finder::new(pattern);
    // each place, overlapping ones too: the next search starts a byte after the last found
    let hits = |chunk: &[u8], out: &mut Vec<usize>| {
        let mut from = 0;
        while let Some(k) = chunk.get(from..).and_then(|c| finder.find(c)) {
            out.push(from + k);
            from += k + 1;
        }
    };
    let found = scan(sections, pattern.len(), hits, read)?;
    one(&found)
}

/// The RVA of another mod's patch over `pattern`: its first byte changed.
///
/// The one place of `pattern` in `sections` with one short run of it changed
/// ([`foreign::patched_run`]), once [`find_once`] found it 0 times. `read` as for [`find`].
///
/// # Errors
/// There is no such place or more than one, or a section can't be read.
pub fn find_patched(
    sections: &[Section],
    pattern: &[u8],
    read: impl FnMut(usize, &mut [u8]) -> bool,
) -> Result<usize, Error> {
    if pattern.is_empty() {
        return Err(Error::Found(0));
    }
    let run = foreign::patched_run(pattern);
    let len = pattern.len();
    let hits = |chunk: &[u8], out: &mut Vec<usize>| {
        out.extend(
            chunk
                .windows(len)
                .enumerate()
                .filter_map(|(k, w)| run(w).map(|r| k + r.at)),
        );
    };
    let found = scan(sections, len, hits, read)?;
    one(&found)
}

/// What the check's bytes in memory say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    /// [`ON`]: the game's own.
    On,
    /// [`OFF`]: another mod turned it off already.
    Off,
}

/// What the check's bytes in memory, `now`, say.
///
/// # Errors
/// They are neither [`ON`] nor [`OFF`]: another mod changed them otherwise ([`Error::Taken`]).
pub fn live(now: [u8; 3]) -> Result<Live, Error> {
    match now {
        ON => Ok(Live::On),
        OFF => Ok(Live::Off),
        _ => Err(Error::Taken),
    }
}

/// The log line of a check another mod turned off at `rva` before Autoport.
#[must_use]
pub fn found_off(rva: usize) -> String {
    format!(
        "signature check off in memory already (game +0x{:x}), by another mod",
        rva.saturating_sub(AT)
    )
}

/// The log line of a check turned off at `rva`.
#[must_use]
pub fn turned_off(rva: usize) -> String {
    format!(
        "signature check off in memory (game +0x{:x})",
        rva.saturating_sub(AT)
    )
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the made-up image, for the sound hook's tests"
)]
pub(crate) mod tests {
    use super::*;

    /// A made-up image: headers with a data section and an executable one at 0x2000, holding
    /// `text`.
    pub(crate) fn image(text: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x2000 + text.len()];
        b[..2].copy_from_slice(b"MZ");
        b[LFANEW..LFANEW + 4].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x86..0x88].copy_from_slice(&2u16.to_le_bytes());
        b[0x94..0x96].copy_from_slice(&0xF0u16.to_le_bytes());
        let first = 0x84 + COFF + 0xF0;
        let section = |b: &mut [u8], k: usize, rva: u32, size: u32, flags: u32| {
            let s = first + k * SECTION;
            b[s + 8..s + 12].copy_from_slice(&size.to_le_bytes());
            b[s + 12..s + 16].copy_from_slice(&rva.to_le_bytes());
            b[s + 36..s + 40].copy_from_slice(&flags.to_le_bytes());
        };
        section(&mut b, 0, 0x1000, 0x1000, 0x4000_0040);
        let size = u32::try_from(text.len()).unwrap();
        section(&mut b, 1, 0x2000, size, 0x6000_0020);
        b[0x2000..].copy_from_slice(text);
        b
    }

    /// Reads `b` at an RVA, as a host reads the image.
    pub(crate) fn reader(b: &[u8]) -> impl FnMut(usize, &mut [u8]) -> bool {
        |rva, out| match b.get(rva..rva + out.len()) {
            Some(s) => {
                out.copy_from_slice(s);
                true
            }
            None => false,
        }
    }

    fn found(b: &[u8]) -> Result<usize, Error> {
        let sections = executable_sections(&b[..HEADERS])?;
        find(&sections, reader(b))
    }

    #[test]
    fn the_check_is_found_once_in_executable_sections() {
        let mut text = vec![0x90u8; 3 * STEP];
        // across a step's end
        let at = STEP - 4;
        text[at..at + PATTERN.len()].copy_from_slice(&PATTERN);
        let mut b = image(&text);
        // in a section that does not execute: not counted
        b[0x1100..0x1100 + PATTERN.len()].copy_from_slice(&PATTERN);
        let rva = found(&b).unwrap();
        assert_eq!(rva, 0x2000 + at + AT);
        assert_eq!(b[rva..rva + ON.len()], ON);
        assert_eq!(
            turned_off(rva),
            format!("signature check off in memory (game +0x{:x})", 0x2000 + at)
        );
    }

    #[test]
    fn bytes_another_mod_changed_are_left_to_it() {
        assert_eq!(live(ON), Ok(Live::On));
        assert_eq!(live(OFF), Ok(Live::Off));
        assert_eq!(live([0xE9, 0, 0]), Err(Error::Taken));
        assert!(found_off(0x10 + AT).contains("+0x10"));
    }

    #[test]
    fn a_check_another_mod_turned_off_is_found_off() {
        let mut off = PATTERN;
        off[AT..AT + OFF.len()].copy_from_slice(&OFF);
        assert_eq!(off, PATTERN_OFF);
        let mut text = vec![0u8; 64];
        text[8..8 + PATTERN.len()].copy_from_slice(&PATTERN);
        let b = image(&text);
        let sections = executable_sections(&b[..HEADERS]).unwrap();
        assert_eq!(
            find_live(&sections, reader(&b)),
            Ok((0x2008 + AT, Live::On))
        );
        text[8..8 + PATTERN.len()].copy_from_slice(&PATTERN_OFF);
        let b = image(&text);
        assert_eq!(
            find_live(&sections, reader(&b)),
            Ok((0x2008 + AT, Live::Off))
        );
        assert_eq!(found(&b), Err(Error::Found(0)));
        assert_eq!(
            find_live(&sections, reader(&image(&[0u8; 64]))),
            Err(Error::Found(0))
        );
    }

    /// A place starting on a step's last byte, or on the next step's first, is found once.
    #[test]
    fn a_place_at_a_step_boundary_is_counted_once() {
        for at in [STEP - 1, STEP, 2 * STEP - PATTERN.len()] {
            let mut text = vec![0x90u8; 2 * STEP + 16];
            text[at..at + PATTERN.len()].copy_from_slice(&PATTERN);
            assert_eq!(found(&image(&text)), Ok(0x2000 + at + AT), "at {at:#x}");
        }
    }

    /// Places that overlap are each counted, as a window at each byte counts them.
    #[test]
    fn overlapping_places_are_each_counted() {
        let mut text = vec![0u8; 64];
        text[8..11].copy_from_slice(&[7, 7, 7]);
        let b = image(&text);
        let sections = executable_sections(&b[..HEADERS]).unwrap();
        assert_eq!(
            find_once(&sections, &[7, 7], reader(&b)),
            Err(Error::Found(2))
        );
        assert_eq!(find_once(&sections, &[7, 7, 7], reader(&b)), Ok(0x2008));
    }

    #[test]
    fn twice_or_never_leaves_the_game_alone() {
        let mut text = vec![0u8; 64];
        assert_eq!(found(&image(&text)), Err(Error::Found(0)));
        text[..PATTERN.len()].copy_from_slice(&PATTERN);
        text[32..32 + PATTERN.len()].copy_from_slice(&PATTERN);
        assert_eq!(found(&image(&text)), Err(Error::Found(2)));
        assert_eq!(executable_sections(&[0u8; 64]), Err(Error::Headers));
    }
}
