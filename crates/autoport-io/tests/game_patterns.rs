//! The byte patterns Autoport finds in the game's code, checked against the game's executable:
//! each found exactly once, at the RVA it has in 1.0.2.1, with the bytes the hooks expect there.
//!
//! The executable is not in the repository: the test runs when `AUTOPORT_GAME_EXE` names
//! `game_scarlett_master.exe` of 1.0.2.1 and is skipped otherwise. The patterns' own tests on
//! made-up images are in `autoport_core::signature` and `autoport_core::sound`.

#![expect(
    clippy::disallowed_methods,
    reason = "the test reads the game's executable the environment names"
)]

use std::path::PathBuf;

use autoport_core::signature::{self, Section};
use autoport_core::sound::{self, CALL_LEN, Call, PROLOGUE, Start};

/// The variable naming the executable.
const EXE: &str = "AUTOPORT_GAME_EXE";
/// 1.0.2.1's COFF time stamp, as VISE's profile of it has it.
const STAMP: usize = 0x6AF7_83D4;
/// Where the signature check's `sete dl` is in 1.0.2.1.
const SIGNATURE_AT: usize = 0x8E_C205;
/// Where the sound lookup's call is in 1.0.2.1, and where it goes.
const SOUND_CALL_AT: usize = 0xDE_F2C3;
const SOUND_LOOKUP_AT: usize = 0xDE_F480;

/// A section as the file holds it: its RVA, its size in memory, where its bytes are in the file
/// and how many there are (the rest of it is zeros in memory).
struct Raw {
    rva: usize,
    size: usize,
    at: usize,
    len: usize,
}

/// The executable, read by RVA as the loader maps it.
struct Exe {
    file: Vec<u8>,
    sections: Vec<Raw>,
}

fn u16_at(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_le_bytes(
        b.get(at..at + 2)?.try_into().ok()?,
    )))
}

fn u32_at(b: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?)).ok()
}

impl Exe {
    /// The executable whose bytes are `file`; `None` when its headers do not read.
    fn new(file: Vec<u8>) -> Option<Self> {
        let pe = u32_at(&file, 0x3C)?;
        if file.get(pe..pe + 4)? != b"PE\0\0" {
            return None;
        }
        let count = u16_at(&file, pe + 6)?;
        let first = pe + 24 + u16_at(&file, pe + 20)?;
        let sections = (0..count)
            .map(|k| first + k * 40)
            .map(|s| {
                Some(Raw {
                    size: u32_at(&file, s + 8)?,
                    rva: u32_at(&file, s + 12)?,
                    len: u32_at(&file, s + 16)?,
                    at: u32_at(&file, s + 20)?,
                })
            })
            .collect::<Option<_>>()?;
        Some(Self { file, sections })
    }

    fn stamp(&self) -> Option<usize> {
        let pe = u32_at(&self.file, 0x3C)?;
        u32_at(&self.file, pe + 8)
    }

    /// Fills `out` with the bytes at `rva`: the headers, or a section's; `false` outside them.
    fn read(&self, rva: usize, out: &mut [u8]) -> bool {
        if rva + out.len() <= signature::HEADERS {
            let Some(head) = self.file.get(rva..rva + out.len()) else {
                return false;
            };
            out.copy_from_slice(head);
            return true;
        }
        let Some(s) = self
            .sections
            .iter()
            .find(|s| s.rva <= rva && rva + out.len() <= s.rva + s.size)
        else {
            return false;
        };
        for (k, b) in out.iter_mut().enumerate() {
            let off = rva - s.rva + k;
            *b = if off < s.len {
                self.file.get(s.at + off).copied().unwrap_or(0)
            } else {
                0
            };
        }
        true
    }

    fn bytes<const N: usize>(&self, rva: usize) -> Option<[u8; N]> {
        let mut out = [0u8; N];
        self.read(rva, &mut out).then_some(out)
    }

    fn code(&self) -> Option<Vec<Section>> {
        let mut headers = vec![0u8; signature::HEADERS];
        if !self.read(0, &mut headers) {
            return None;
        }
        signature::executable_sections(&headers).ok()
    }
}

/// The executable `AUTOPORT_GAME_EXE` names, of 1.0.2.1; `None` (the test skipped) when it is
/// not set.
fn exe() -> Option<Exe> {
    let Some(path) = std::env::var_os(EXE).map(PathBuf::from) else {
        eprintln!("skipped: {EXE} does not name the game's executable");
        return None;
    };
    let file = std::fs::read(&path);
    let exe = file.ok().and_then(Exe::new);
    assert!(
        exe.is_some(),
        "{}: not read as an executable",
        path.display()
    );
    assert_eq!(
        exe.as_ref().and_then(Exe::stamp),
        Some(STAMP),
        "{} is not 1.0.2.1",
        path.display()
    );
    exe
}

#[test]
fn the_signature_check_is_found_once_where_1_0_2_1_has_it() {
    let Some(exe) = exe() else { return };
    let rva = signature::find(&exe.code().unwrap(), |rva, out| exe.read(rva, out));
    assert_eq!(rva, Ok(SIGNATURE_AT));
    assert_eq!(exe.bytes(SIGNATURE_AT), Some(signature::ON));
}

#[test]
fn the_sound_lookups_call_is_found_once_where_1_0_2_1_has_it() {
    let Some(exe) = exe() else { return };
    let rva = sound::find(&exe.code().unwrap(), |rva, out| exe.read(rva, out));
    assert_eq!(rva, Ok(SOUND_CALL_AT));
    let bytes = exe.bytes::<CALL_LEN>(SOUND_CALL_AT).unwrap();
    let call = Call::read(SOUND_CALL_AT, bytes).unwrap();
    assert_eq!(call.target, SOUND_LOOKUP_AT);
    let start = exe.bytes::<{ PROLOGUE.len() }>(SOUND_LOOKUP_AT).unwrap();
    assert_eq!(sound::start(start), Ok(Start::Own));
}

/// The executable's bytes by RVA: a section's bytes past what the file holds are zeros.
#[test]
fn an_exe_is_read_by_rva() {
    let mut file = vec![0u8; 0x1400];
    file[0x3C] = 0x80;
    file[0x80..0x84].copy_from_slice(b"PE\0\0");
    file[0x86] = 1;
    file[0x94] = 0xF0;
    let s = 0x84 + 20 + 0xF0;
    file[s + 8..s + 12].copy_from_slice(&0x300u32.to_le_bytes());
    file[s + 12..s + 16].copy_from_slice(&0x2000u32.to_le_bytes());
    file[s + 16..s + 20].copy_from_slice(&0x200u32.to_le_bytes());
    file[s + 20..s + 24].copy_from_slice(&0x1000u32.to_le_bytes());
    file[0x11FE..0x1202].copy_from_slice(&[1, 2, 3, 4]);
    let exe = Exe::new(file).unwrap();
    assert_eq!(exe.bytes::<4>(0x21FE), Some([1, 2, 0, 0]));
    assert_eq!(exe.bytes::<4>(0x80).as_ref(), Some(b"PE\0\0"));
    let mut out = [0u8; 2];
    assert!(!exe.read(0x22FF, &mut out));
}
