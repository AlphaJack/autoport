//! Gives add-on cars their donor's engine sound on Windows (`autoport_core::sound`).
//!
//! After Hazey's `loader/source/hazeyloader.c` (Hazey Standalone Cars, `RandomNoob402`, `588805c`):
//! the call is found by its bytes in the game image, its target checked, and its displacement
//! pointed at a stub within a call's reach of the image that jumps to `lookup`. The 4 bytes are
//! swapped at once in their aligned 8-byte word, so a thread running the game sees the old call
//! or the new one. `lookup` writes the donor's sound id for our add-ons, then calls what the call
//! went to before: the game's function, or another mod's in its place.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use autoport_core::signature::Error as ScanError;
use autoport_core::sound::{
    self, CALL_LEN, Call, Error, PROLOGUE, Rel, SOUND_ID, STUB_LEN, Start, Table,
};

use crate::signature::{Image, held, read, sections};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualAlloc(address: *mut c_void, size: usize, kind: u32, protect: u32) -> *mut c_void;
    fn VirtualProtect(address: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: *mut c_void, address: *const c_void, size: usize) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
}

const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const PAGE_READWRITE: u32 = 0x04;
const PAGE_EXECUTE_READ: u32 = 0x20;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;
/// Windows hands memory out in blocks of this size.
const GRANULE: usize = 0x1_0000;
/// How far from the image the stub is looked for: well within a call's +-2 GiB.
const REACH: usize = 0x7000_0000;
/// The stub's page.
const PAGE: usize = 0x1000;
/// The bytes swapped at once.
const WORD: usize = size_of::<u64>();
// The stub fits in its page.
const _: () = assert!(STUB_LEN <= PAGE);

/// The game's lookup: `(audio object, spare sound id) -> sound`.
type Lookup = extern "C" fn(usize, u32) -> usize;

static TABLE: OnceLock<Table> = OnceLock::new();
/// What the call went to before: the game's function, or another mod's.
static NEXT: AtomicUsize = AtomicUsize::new(0);

/// The call's new target: the donor's sound id written for our add-ons, then the lookup.
extern "C" fn lookup(audio: usize, spare: u32) -> usize {
    if let Some(table) = TABLE.get()
        && audio != 0
    {
        fill(table, audio);
    }
    let next = NEXT.load(Ordering::Acquire);
    // SAFETY: stored before the call was redirected here; the game's function, or another mod's
    // in its place, of the lookup's signature.
    let next: Lookup = unsafe { std::mem::transmute::<usize, Lookup>(next) };
    next(audio, spare)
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

/// Memory for the stub within a call's reach of `image`, holding `code`, executable.
fn near(image: Image, code: &[u8; STUB_LEN]) -> Option<usize> {
    let end = (image.base + image.size).next_multiple_of(GRANULE);
    let start = image.base - image.base % GRANULE;
    let mut d = GRANULE;
    while d < REACH {
        for at in [end.checked_add(d), start.checked_sub(d)]
            .into_iter()
            .flatten()
        {
            // SAFETY: only asks for a fresh page at `at`: the call returns null rather than touch
            // memory already reserved there.
            let p = unsafe {
                VirtualAlloc(
                    at as *mut c_void,
                    PAGE,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_READWRITE,
                )
            };
            if p.is_null() {
                continue;
            }
            let mut old = 0u32;
            // SAFETY: `p` is a fresh read-write page of `PAGE` bytes, ours alone, and `code` is
            // `STUB_LEN <= PAGE` bytes (asserted above), so the copy stays inside it; `old` is a
            // live out value.
            unsafe {
                std::ptr::copy_nonoverlapping(code.as_ptr(), p.cast::<u8>(), code.len());
                if VirtualProtect(p, PAGE, PAGE_EXECUTE_READ, &raw mut old) == 0 {
                    return None;
                }
                FlushInstructionCache(GetCurrentProcess(), p, code.len());
            }
            return Some(p as usize);
        }
        d += GRANULE;
    }
    None
}

/// Points the call at `call` to `to` by swapping its displacement in its aligned word.
fn redirect(call: Call, to: usize) -> Result<(), Error> {
    let rel = call.rel_to(to).ok_or(Error::Far)?;
    let place = call.rel_at();
    let word = place - place % WORD;
    let at = (word as *mut u64).cast::<c_void>();
    let mut old = 0u32;
    // SAFETY: `at` is the aligned 8-byte word holding the call's displacement, in the image's
    // committed code where `find` read the call; `old` is a live out value.
    if unsafe { VirtualProtect(at, WORD, PAGE_EXECUTE_READWRITE, &raw mut old) } == 0 {
        return Err(Error::Refused("VirtualProtect"));
    }
    // SAFETY: `word` is 8-aligned (rounded down to `WORD`), writable since the call above, and
    // stays mapped with the image; nothing else in this process writes it other than whole, and
    // the game only executes it.
    let atomic = unsafe { AtomicU64::from_ptr(word as *mut u64) };
    let now = atomic.load(Ordering::Acquire);
    let change = Rel {
        from: call.rel,
        to: rel,
    };
    let swapped = sound::swapped(now, place - word, change).is_some_and(|new| {
        atomic
            .compare_exchange(now, new, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    });
    // SAFETY: the same word made writable above: `old` puts its previous protection back, and the
    // cache is flushed for it.
    unsafe {
        VirtualProtect(at, WORD, old, &raw mut old);
        FlushInstructionCache(GetCurrentProcess(), at, WORD);
    }
    if swapped { Ok(()) } else { Err(Error::Changed) }
}

/// What the call's target, `target`, starts with: the game's function or a detour of it, or code
/// out of the image (another mod redirected the call).
fn target_start(image: Image, target: usize) -> Result<Start, Error> {
    let Some(rva) = target.checked_sub(image.base).filter(|r| *r < image.size) else {
        return Ok(Start::Elsewhere);
    };
    let mut now = [0u8; PROLOGUE.len()];
    if !read(image, rva, &mut now) {
        return Err(Error::Scan(ScanError::Unread(rva)));
    }
    sound::start(now)
}

/// Gives the add-ons of `table` their donor's sound in `image`: a line for the log, or why not.
///
/// # Errors
/// The call is not found once ([`Error::Held`] when another mod's patch is over it), its target
/// is unknown code, no stub fits near the image, or the call changed meanwhile.
pub fn hook(image: Image, table: Table) -> Result<String, Error> {
    let sections = sections(image)?;
    let rva = match sound::find(&sections, |rva, out| read(image, rva, out)) {
        Err(Error::Scan(ScanError::Found(0))) => {
            let patch = held(image, &sections, &sound::PATTERN);
            return Err(patch.map_or(Error::Scan(ScanError::Found(0)), Error::Held));
        }
        found => found?,
    };
    let mut bytes = [0u8; CALL_LEN];
    if !read(image, rva, &mut bytes) {
        return Err(Error::Scan(ScanError::Unread(rva)));
    }
    let call = Call::read(image.base + rva, bytes)?;
    let start = target_start(image, call.target)?;
    let cars = table.len();
    if TABLE.set(table).is_err() {
        return Err(Error::Changed);
    }
    NEXT.store(call.target, Ordering::Release);
    let own: Lookup = lookup;
    let to = u64::try_from(own as usize).map_err(|_| Error::Far)?;
    let stub = near(image, &sound::stub(to)).ok_or(Error::Far)?;
    redirect(call, stub)?;
    Ok(sound::hooked(rva, start, cars))
}
