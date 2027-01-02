//! The game image's bytes as they are in memory on Windows, for finding code in it.
//!
//! For `autoport_runtime::signature`: its executable sections, a read where it is committed, and
//! another mod's patch over code that is not found, with the module it leads into (`held`).

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use autoport_ir::span::Span;
use autoport_runtime::foreign::{self, Held};
use autoport_runtime::signature::{self, Error, Section};
use vise_plugin::TargetImageInfoV1;

/// The game image VISE matched, from `vise_plugin_start_early`.
#[derive(Debug, Clone, Copy)]
pub struct Image {
    pub base: usize,
    pub size: usize,
}

impl Image {
    /// The image VISE describes in `info`; `None` when its base or size is 0 or does not fit in an
    /// address.
    #[must_use]
    pub fn of(info: &TargetImageInfoV1) -> Option<Self> {
        let base = usize::try_from(info.base_address)
            .ok()
            .filter(|b| *b != 0)?;
        let size = usize::try_from(info.image_size).ok().filter(|s| *s != 0)?;
        Some(Self { base, size })
    }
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
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, file: *mut u16, size: u32) -> u32;
}

const MEM_COMMIT: u32 = 0x1000;
const FROM_ADDRESS: u32 = 0x4;
const UNCHANGED_REFCOUNT: u32 = 0x2;
/// UTF-16 units first lent for a module's file name; more when it does not fit.
const PATH_START: usize = 1024;
/// UTF-16 units past which a module's file name is given up on.
const PATH_MAX: usize = 32 * 1024;

/// A module's file; `module` null means the process's executable.
pub(crate) fn module_file(module: *mut c_void) -> Option<PathBuf> {
    let mut buf = vec![0u16; PATH_START];
    loop {
        let cap = u32::try_from(buf.len()).ok()?;
        // SAFETY: `buf` holds `cap` u16s; a bad module handle makes the call fail, returning 0.
        let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), cap) } as usize;
        if n == 0 {
            return None;
        }
        if n < buf.len() {
            return Some(PathBuf::from(OsString::from_wide(&buf[..n])));
        }
        if buf.len() >= PATH_MAX {
            return None;
        }
        buf.resize(buf.len() * 2, 0);
    }
}

/// The module `address` is in.
pub(crate) fn module_at(address: *const u16) -> Option<*mut c_void> {
    let mut module = std::ptr::null_mut();
    // SAFETY: Windows only looks the address up (a bad one makes the call fail); no reference
    // count is taken.
    let ok =
        unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, address, &raw mut module) };
    (ok != 0).then_some(module)
}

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

/// Another mod's patch over `pattern`, which is not in `image`, and the module it leads into.
///
/// The code found with one short run changed, when the run is a jump or call out of the game or
/// an `int3`; `None` when there is no such patch.
pub(crate) fn held(image: Image, sections: &[Section], pattern: &[u8]) -> Option<Held> {
    let rva = signature::find_patched(sections, pattern, |rva, out| read(image, rva, out)).ok()?;
    let mut now = [0u8; foreign::LOOK];
    if !read(image, rva, &mut now) {
        return None;
    }
    // an indirect jump's address, when it is in the image (next to the jump, as a rule)
    let slot = |at: usize| {
        let rva = at.checked_sub(image.base)?;
        let mut word = [0u8; size_of::<usize>()];
        read(image, rva, &mut word).then(|| usize::from_le_bytes(word))
    };
    let patch = foreign::classify(image.base + rva, now, slot);
    let game = Span {
        at: image.base,
        len: image.size,
    };
    if !patch.foreign(game) {
        return None;
    }
    let file = patch
        .to
        .and_then(|to| module_at(to as *const u16))
        .and_then(module_file);
    let module = file
        .as_deref()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned());
    Some(Held { rva, patch, module })
}
