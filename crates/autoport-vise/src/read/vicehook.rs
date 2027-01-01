//! ViceHook (`0x000NULL/vicehook`), a script hook and plugin loader that also hosts VISE plugins, in
//! the same process as Autoport.
//!
//! - ViceHook loads an `.asi` from its own mods folder and, when it exports `vise_plugin_init`, calls
//!   only that, on its own VISE host table (`src/visehost.cpp`, `viseLoad`). It never calls
//!   `vise_plugin_start_early` (`docs/wiki/cpp-compatibility.md`) and has no vise-vfs, so on that
//!   host no archive signature check is turned off early and no `packages\` folder is served: the
//!   cars would not reach the game. Autoport says so and does nothing there.
//! - With VISE in the process, ViceHook leaves a VISE plugin in VISE's plugins folder to VISE
//!   (`src/core.cpp`, `viseModLoads`), and skips a copy in its mods folder of the same name as one
//!   VISE runs (`viseRuns`): Autoport runs once, on VISE.
//! - ViceHook's add-on car guard (`src/addoncars.cpp`) hooks the game's car register and unregister
//!   functions, which Autoport does not touch, and reads the vehicle model pool's size from memory,
//!   so the pool Autoport raises in `data/gameconfig` is the room it counts.

use std::ffi::CStr;
use std::path::Path;

/// ViceHook's DLL, which holds its VISE host table.
pub const DLL: &str = "ViceHook.dll";
/// The export of the DLL of that name that VISE ships to run ViceHook's mods on VISE, which is not
/// ViceHook (ViceHook's `src/core.cpp`, `visesHook`).
pub const VISE_OWN: &CStr = c"vise_compat_vicehook_init";

/// Whether `module`, the file of the module that holds the host table's functions, is ViceHook's.
#[must_use]
pub fn hosts(module: &Path) -> bool {
    module
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(DLL))
}

/// The line when ViceHook's VISE host runs Autoport.
#[must_use]
pub fn refusal() -> String {
    "autoport: started by ViceHook's VISE host, which has no early start and no vise-vfs: nothing \
     loaded, as the cars would not reach the game; put autoport.asi in VISE's plugins folder (VISE \
     1.2.6 or later) and take it out of ViceHook's mods folder (ViceHook itself can stay)"
        .to_owned()
}

/// The line when ViceHook is loaded beside VISE, which runs Autoport.
#[must_use]
pub fn beside() -> String {
    "autoport: ViceHook is loaded too: Autoport's cars load through VISE as usual; ViceHook's \
     add-on car guard counts the vehicle model pool Autoport raises. A car installed through \
     ViceHook (a vicerpf mod) and also in Autoport's cars folder is two mods for one car: keep one"
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vicehook_s_dll_is_told_by_its_file_name() {
        assert!(hosts(&Path::new("mods").join("vicehook.DLL")));
        assert!(hosts(Path::new("ViceHook.dll")));
        assert!(!hosts(Path::new("C:\\vise\\vise_core.dll")));
        assert!(!hosts(Path::new("")));
        assert!(refusal().starts_with("autoport: started by ViceHook"));
        assert!(beside().contains("keep one"));
    }
}
