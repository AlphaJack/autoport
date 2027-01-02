//! The game image's own bytes through `PengVIn`'s mod ABI, for finding code in it.
//!
//! For `autoport_core::signature`: its executable sections, read as its executable holds them
//! (`detours_more.original_bytes`) where the regions query says they are committed, and what holds
//! a place another mod patched (`held`).

use autoport_core::foreign::{self, Held, Kind, Patch};
use autoport_core::signature::{self, Error, Section};
use autoport_core::span::Span;
use pengvin_mod::Host;
use pengvin_mod::regions::{MEM_COMMIT, MemoryRegion, OWNER_HOST, OWNER_IMAGE};

/// The game's own bytes at `addr` (not another mod's jump), through ABI 1.6 `detours_more`.
#[expect(unsafe_code, reason = "a raw ABI 1.6 call writing into `out` only")]
pub(crate) fn original_bytes(host: Host, addr: usize, out: &mut [u8]) -> bool {
    let d = &host.raw().detours_more;
    // SAFETY: `out` is borrowed mutably for the call and the host writes at most `out.len()` bytes
    // into it; it reads only the title's image and returns false outside it.
    unsafe { (d.original_bytes)(d.ctx, addr, out.as_mut_ptr(), out.len()) }
}

/// The region of memory holding `addr`, as the regions query says; `None` when the host has no
/// answer.
#[expect(unsafe_code, reason = "a raw ABI 1.6 call writing into `out` only")]
fn region(host: Host, addr: usize) -> Option<MemoryRegion> {
    let r = &host.raw().regions;
    let mut out = MemoryRegion {
        size: MemoryRegion::SIZE_V1_6,
        ..MemoryRegion::default()
    };
    // SAFETY: `out` is a v1.6 answer with its size set.
    unsafe { (r.query)(r.ctx, addr, &raw mut out) }.then_some(out)
}

/// Whether the bytes of `span` are committed, region by region as the regions query says; true
/// when the host has no answer (an older host: `original_bytes` still checks the range is in the
/// image).
fn committed(host: Host, span: Span) -> bool {
    let end = span.at.saturating_add(span.len);
    let mut p = span.at;
    while p < end {
        let Some(out) = region(host, p) else {
            return true;
        };
        let size = usize::try_from(out.region_size).unwrap_or(usize::MAX);
        let next = out.base.saturating_add(size);
        if out.state != MEM_COMMIT || next <= p {
            return false;
        }
        p = next;
    }
    true
}

/// What memory `addr` is in, as the regions query tells it; `None` when it is free or the host has
/// no answer. The host names no module.
fn memory_at(host: Host, addr: usize) -> Option<String> {
    let out = region(host, addr)?;
    let owner = match out.owner {
        0 => return None,
        OWNER_IMAGE => "PengVIn's stubs or a host library",
        OWNER_HOST => "memory a mod allocated",
        _ => "the game's own allocations",
    };
    Some(format!("{owner} at 0x{:x}", out.allocation_base))
}

/// What holds the place at `rva`: `PengVIn` refused to patch it, or its bytes are another mod's.
///
/// The bytes there now read as a patch when it leads out of the game or is an `int3`, with the
/// memory it leads into; else another mod's patch staged with `PengVIn`, named by its place.
#[expect(unsafe_code, reason = "a guarded read of an indirect jump's address")]
pub(crate) fn held(host: Host, rva: usize) -> Held {
    let staged = Held {
        rva,
        patch: Patch {
            kind: Kind::Staged,
            to: None,
        },
        module: None,
    };
    let Some((base, size)) = image(host) else {
        return staged;
    };
    let mut now = [0u8; foreign::LOOK];
    if !host.memory().read(base + rva, &mut now) {
        return staged;
    }
    // SAFETY: a guarded read; any bits are a valid integer.
    let slot = |at: usize| unsafe { host.memory().read_val::<usize>(at) };
    let patch = foreign::classify(base + rva, now, slot);
    if !patch.foreign(Span {
        at: base,
        len: size,
    }) {
        return staged;
    }
    let module = patch.to.and_then(|to| memory_at(host, to));
    Held { rva, patch, module }
}

/// The game image's base and size; `None` when the host gives none.
pub(crate) fn image(host: Host) -> Option<(usize, usize)> {
    let base = host.title_base();
    let size = usize::try_from(host.title_image_size()).unwrap_or(0);
    (base != 0 && size != 0).then_some((base, size))
}

/// Fills `out` with the game's own bytes at `rva` (as its executable holds them), where the image
/// is committed; `false` outside it.
pub(crate) fn read(host: Host, rva: usize, out: &mut [u8]) -> bool {
    let Some((base, size)) = image(host) else {
        return false;
    };
    rva.checked_add(out.len()).is_some_and(|e| e <= size)
        && committed(
            host,
            Span {
                at: base + rva,
                len: out.len(),
            },
        )
        && original_bytes(host, base + rva, out)
}

/// The executable sections of the game image, from its headers.
///
/// # Errors
/// No image, or its headers can't be read or are not a PE image's.
pub(crate) fn sections(host: Host) -> Result<Vec<Section>, Error> {
    let (_, size) = image(host).ok_or(Error::NoImage)?;
    let mut headers = vec![0u8; signature::HEADERS.min(size)];
    if !read(host, 0, &mut headers) {
        return Err(Error::Unread(0));
    }
    signature::executable_sections(&headers)
}
