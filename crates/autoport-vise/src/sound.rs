//! Gives add-on cars their donor's engine sound through VISE's function hooks
//! (`autoport_runtime::sound`), on both hosts.
//!
//! After Hazey's `loader/source/hazeyloader.c` (Hazey Standalone Cars, `RandomNoob402`, `588805c`),
//! which redirects the one call to the sound lookup. Here VISE hooks the lookup itself at its entry
//! (`register_hook`, ABI 1.6, `"hooks"`): the host finds it through its call (on Windows in the
//! image VISE matched, `entry/windows.rs`; on Linux Autoport's `PengVIn` mod, in the game's own
//! bytes),
//! and [`hook`] asks VISE for the hook at the plugin's init. `lookup` writes the donor's sound id for our add-ons, then
//! calls the function as it was: the game's, or another mod's detour of it, which VISE chains after
//! the hook. Nothing here writes the game's code.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};

use autoport_runtime::sound::{self, Error, Lookup, SOUND_ID, Table};
use vise_plugin::{Host, status_name};

/// The game's lookup, `(audio object, spare sound id) -> sound`, in the game's calling convention
/// (Windows x64, on Linux too: `PengVIn` runs the Windows game).
type LookupFn = unsafe extern "win64" fn(usize, u32) -> usize;

/// VISE's capability for function hooks.
const HOOKS: &str = "hooks";

static TABLE: OnceLock<Table> = OnceLock::new();
/// The lookup as it was, written by VISE before the hook goes live.
static ORIGINAL: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// The hook, in the lookup's place: the donor's sound id written for our add-ons, then the lookup
/// as it was.
extern "win64" fn lookup(audio: usize, spare: u32) -> usize {
    if audio != 0
        && let Some(table) = TABLE.get()
    {
        fill(table, audio);
    }
    let original = ORIGINAL.load(Ordering::Acquire);
    // SAFETY: VISE writes the address that runs the function as it was, of the same signature,
    // before the hook goes live, and it stays callable for the life of the process; a null (never
    // the case once live) is `None`.
    let original = unsafe { std::mem::transmute::<*mut c_void, Option<LookupFn>>(original) };
    // SAFETY: the game's own arguments, passed on to its function as it was.
    original.map_or(0, |f| unsafe { f(audio, spare) })
}

/// Writes the donor's sound id into the audio object `audio` when it is one of ours and none is
/// set. The pointers are those the lookup follows itself.
fn fill(table: &Table, audio: usize) {
    let id = (audio + SOUND_ID) as *mut u32;
    // SAFETY: `audio` is the non-null audio object the game passed to its lookup, which reads its
    // sound id at `SOUND_ID` too; read unaligned, so no alignment is assumed.
    let now = unsafe { id.read_unaligned() };
    let donor = table.fill(audio, now, |at| {
        // SAFETY: `Table::fill` passes only non-null pointers of the chain the game's lookup
        // follows itself, each to the game's 8-byte field; read unaligned.
        Some(unsafe { (at as *const u64).read_unaligned() })
    });
    if let Some(d) = donor {
        // SAFETY: `id` is the field read above, in the same live audio object; a sound id the game
        // itself uses (the donor's) is written over one that names no sound.
        unsafe { id.write_unaligned(d) };
    }
}

/// Has VISE hook `found` for the add-ons of `table`: a line for the log, or why not.
///
/// # Errors
/// VISE has no `"hooks"`, the hook was set up before, or VISE refused it (the function no longer
/// starts with the bytes read, another plugin hooks it, ...: VISE's log says why).
pub fn hook(host: Host<'_>, found: Lookup, table: Table) -> Result<String, Error> {
    if !host.has(HOOKS) {
        return Err(Error::NoHooks);
    }
    let cars = table.len();
    TABLE.set(table).map_err(|_| Error::Twice)?;
    let rva = u64::try_from(found.rva).map_err(|_| Error::Elsewhere)?;
    let detour: extern "win64" fn(usize, u32) -> usize = lookup;
    // SAFETY: `lookup` has the game function's signature and convention and lives as long as the
    // process (VISE keeps a module that hooked loaded); `ORIGINAL` is a static, written by VISE and
    // read atomically.
    let hooked = unsafe {
        host.register_hook(
            rva,
            detour as *const c_void,
            ORIGINAL.as_ptr(),
            &found.expected,
        )
    };
    match hooked {
        Ok(_) => Ok(sound::hooked(&found, cars)),
        Err(status) => Err(Error::Refused(status_name(status))),
    }
}
