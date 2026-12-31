//! Gives add-on cars their donor's engine sound through `PengVIn`'s mod ABI
//! (`autoport_core::sound`).
//!
//! After Hazey's `loader/source/hazeyloader.c` (Hazey Standalone Cars, `RandomNoob402`, `588805c`),
//! which redirects the one call to the sound lookup on Windows. Here the call is found by its bytes
//! as the game's executable holds them and gets a pre-boot call hook (`stage_call`, during init):
//! `before` runs ahead of the lookup with its registers and writes the donor's sound id into the
//! audio object (`rcx`) for our add-ons. `PengVIn` chains call hooks of several mods at one call,
//! and another mod's detour of the lookup itself is reached through the call as before. A patch of
//! another mod over the call makes `PengVIn` refuse the hook: it is left to that mod, never
//! written over (`patch_live`).

use std::sync::OnceLock;
use std::sync::atomic::AtomicU64;

use autoport_core::signature::Error as ScanError;
use autoport_core::sound::{self, CALL_LEN, Call, Error, PROLOGUE, SOUND_ID, Table};
use pengvin_mod::Host;
use pengvin_mod::hooks::Regs;

use crate::signature::{held, image, read, sections};

static HOST: OnceLock<Host> = OnceLock::new();
static TABLE: OnceLock<Table> = OnceLock::new();
/// The hook's gate: 1, on.
static ON: AtomicU64 = AtomicU64::new(1);
/// The call always goes on to the lookup.
const SKIPPABLE: bool = false;

/// Writes the donor's sound id into the audio object `audio` when it is one of ours and none is
/// set, each read and the write through the host's guarded memory calls.
#[expect(unsafe_code, reason = "guarded reads and a write of the game's memory")]
fn fill(audio: usize) {
    let (Some(host), Some(table)) = (HOST.get(), TABLE.get()) else {
        return;
    };
    let memory = host.memory();
    let Some(id) = audio.checked_add(SOUND_ID) else {
        return;
    };
    // SAFETY: any bits are a valid integer.
    let Some(now) = (unsafe { memory.read_val::<u32>(id) }) else {
        return;
    };
    // SAFETY: any bits are a valid `u64` too.
    let donor = table.fill(audio, now, |at| unsafe { memory.read_val::<u64>(at) });
    if let Some(d) = donor {
        // SAFETY: the `u32` sound id the lookup reads next, 4 bytes for its 4, set to a donor's id
        // the game itself uses over one that names no sound.
        unsafe { memory.write(id, &d.to_le_bytes()) };
    }
}

/// The call hook's callback, before the lookup: its first argument is the audio object.
#[expect(
    unsafe_code,
    reason = "PengVIn's hook ABI: the registers lent for the call"
)]
unsafe extern "C" fn before(_user: usize, regs: *mut Regs) {
    // SAFETY: lent for the call, or null.
    let Some(regs) = (unsafe { regs.as_ref() }) else {
        return;
    };
    let audio = usize::try_from(regs.rcx).unwrap_or(0);
    if audio != 0 {
        std::panic::catch_unwind(|| fill(audio)).ok();
    }
}

/// Stages the call hook for the add-ons of `table`: a line for the log, or why not.
///
/// # Errors
/// No image, the call is not found once or its target is unknown code, or `PengVIn` refused the
/// hook ([`Error::Held`]: another mod patches the call).
#[expect(
    unsafe_code,
    reason = "the ABI's call hook, at a call found and checked"
)]
pub fn hook(host: Host, table: Table) -> Result<String, Error> {
    let (base, _) = image(host).ok_or(Error::NoImage)?;
    let sections = sections(host)?;
    let rva = sound::find(&sections, |rva, out| read(host, rva, out))?;
    let mut bytes = [0u8; CALL_LEN];
    if !read(host, rva, &mut bytes) {
        return Err(Error::Scan(ScanError::Unread(rva)));
    }
    let call = Call::read(base + rva, bytes)?;
    let mut now = [0u8; PROLOGUE.len()];
    let target = call.target.checked_sub(base).ok_or(Error::NotCall)?;
    if !read(host, target, &mut now) {
        return Err(Error::Scan(ScanError::Unread(target)));
    }
    let start = sound::start(now)?;
    let cars = table.len();
    if HOST.set(host).is_err() || TABLE.set(table).is_err() {
        return Err(Error::Changed);
    }
    // SAFETY: `call.site` is a near call to `call.target` in the game's code (read above); the
    // callback and the gate live as long as the mod.
    let staged = unsafe {
        host.hooks().stage_call(
            call.site,
            call.target,
            Some(before),
            None,
            0,
            Some(&ON),
            SKIPPABLE,
        )
    };
    if staged {
        Ok(sound::hooked(rva, start, cars))
    } else {
        Err(Error::Held(held(host, rva)))
    }
}
