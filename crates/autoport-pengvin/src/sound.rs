//! Finds the sound lookup that the port's VISE hooks to give add-on cars their donor's engine sound
//! (`autoport_runtime::sound`, `autoport_vise::sound`).
//!
//! The function is found through its call, by the bytes around it as the game's executable holds
//! them (`detours_more.original_bytes`), so another mod's patch there does not hide it. The port's
//! VISE hooks it when it starts the plugin (`register_hook`, a link in `PengVIn`'s detour chain of
//! the function).

use autoport_ir::span::Span;
use autoport_runtime::sound::{self, Error, Lookup};
use pengvin_mod::Host;

use crate::image::{image, read, sections};

/// The sound lookup in the game's image.
///
/// # Errors
/// No image, or [`sound::locate`]'s.
pub fn locate(host: Host) -> Result<Lookup, Error> {
    let (base, size) = image(host).ok_or(Error::NoImage)?;
    let sections = sections(host)?;
    let span = Span {
        at: base,
        len: size,
    };
    sound::locate(&sections, span, |rva, out| read(host, rva, out))
}
