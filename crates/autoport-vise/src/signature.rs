//! Turns the game's archive signature check off in memory on Windows.
//!
//! As s21carloader's loader does (`signature_check_off`, s21carloader by S21, MIT): the pattern
//! found once in the game image's executable sections (`autoport_core::signature`), made
//! writable, written, protected again and the instruction cache flushed. Done in
//! `vise_plugin_start_early`, before the game reads its archives. Bytes another loader turned off
//! the same way already (vicerpf's `vicerpf_mods.dll`, which ViceHook installs) are left as they are
//! and logged as theirs.

use std::ffi::c_void;

use autoport_core::signature::{self, Error, Live, Section};
use autoport_core::span::Span;

/// The game image VISE matched, from `vise_plugin_start_early`.
#[derive(Debug, Clone, Copy)]
pub struct Image {
    pub base: usize,
    pub size: usize,
}

/// `MEMORY_BASIC_INFORMATION` (64-bit).
#[repr(C)]
#[derive(Default)]
struct MemoryInfo {
    base: usize,
    allocation_base: usize,
    allocation_protect: u32,
    partition: u16,
    size: usize,
    state: u32,
    protect: u32,
    kind: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn VirtualQuery(address: *const c_void, info: *mut MemoryInfo, length: usize) -> usize;
    fn VirtualProtect(address: *mut c_void, size: usize, protect: u32, old: *mut u32) -> i32;
    fn FlushInstructionCache(process: *mut c_void, address: *const c_void, size: usize) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
}

const MEM_COMMIT: u32 = 0x1000;
const PAGE_EXECUTE_READWRITE: u32 = 0x40;

/// Whether the bytes of `span` are committed memory, region by region as `VirtualQuery` says.
fn committed(span: Span) -> bool {
    let end = span.at.saturating_add(span.len);
    let mut p = span.at;
    while p < end {
        let mut info = MemoryInfo::default();
        // SAFETY: any address may be queried; `info` is a live `MEMORY_BASIC_INFORMATION` of the
        // length given, the only memory the call writes.
        let n = unsafe { VirtualQuery(p as *const c_void, &raw mut info, size_of::<MemoryInfo>()) };
        let next = info.base.saturating_add(info.size);
        if n == 0 || info.state != MEM_COMMIT || next <= p {
            return false;
        }
        p = next;
    }
    true
}

/// Fills `out` with the bytes of `image` at `rva`, as they are now; `false` outside the image or
/// where it is not committed.
pub(crate) fn read(image: Image, rva: usize, out: &mut [u8]) -> bool {
    let end = rva.checked_add(out.len()).filter(|e| *e <= image.size);
    let span = Span {
        at: image.base + rva,
        len: out.len(),
    };
    if end.is_none() || !committed(span) {
        return false;
    }
    // SAFETY: `rva + out.len() <= image.size` (checked above), so the range is inside the image
    // VISE matched, and `committed` found each of its pages committed; the game's image stays
    // mapped while it runs.
    let own = unsafe { std::slice::from_raw_parts((image.base + rva) as *const u8, out.len()) };
    out.copy_from_slice(own);
    true
}

/// The executable sections of `image`, from its headers.
///
/// # Errors
/// The headers can't be read or are not a PE image's.
pub(crate) fn sections(image: Image) -> Result<Vec<Section>, Error> {
    let mut headers = vec![0u8; signature::HEADERS.min(image.size)];
    if !read(image, 0, &mut headers) {
        return Err(Error::Unread(0));
    }
    signature::executable_sections(&headers)
}

/// Turns the check off in `image`: a line for the log, or why it was left on. Off already (another
/// loader was first): left so, and said.
///
/// # Errors
/// The pattern is not there exactly once, on or off, a section can't be read, or `VirtualProtect`
/// fails.
pub fn off(image: Image) -> Result<String, Error> {
    let sections = sections(image)?;
    let (rva, now) = signature::find_live(&sections, |rva, out| read(image, rva, out))?;
    if now == Live::Off {
        return Ok(signature::found_off(rva));
    }
    let at = (image.base + rva) as *mut c_void;
    let len = signature::OFF.len();
    let mut old = 0u32;
    // SAFETY: `at..at + len` is in the image's committed code (`find` read it there above);
    // `old` is a live out value.
    if unsafe { VirtualProtect(at, len, PAGE_EXECUTE_READWRITE, &raw mut old) } == 0 {
        return Err(Error::Refused("VirtualProtect"));
    }
    // SAFETY: `at..at + len` was made writable just above and cannot overlap `OFF`, a constant of
    // the same length; its old protection is put back and the cache flushed for the same range.
    unsafe {
        std::ptr::copy_nonoverlapping(signature::OFF.as_ptr(), at.cast::<u8>(), len);
        VirtualProtect(at, len, old, &raw mut old);
        FlushInstructionCache(GetCurrentProcess(), at, len);
    }
    Ok(signature::turned_off(rva))
}
