//! VISE Menu on Windows: `vise-menu.asi`, found by name as vise-vfs does.

use std::ffi::c_void;

use vise_plugin::HostApiV1;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

/// The address of `vise_menu_get_ext_v1` in the loaded `vise-menu.asi`.
pub(super) fn getter(_host: *const HostApiV1) -> Option<*mut c_void> {
    let name: Vec<u16> = "vise-menu.asi".encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated name; no reference count is taken.
    let module = unsafe { GetModuleHandleW(name.as_ptr()) };
    if module.is_null() {
        return None;
    }
    // SAFETY: a loaded module and a NUL-terminated name.
    let f = unsafe { GetProcAddress(module, c"vise_menu_get_ext_v1".as_ptr().cast()) };
    (!f.is_null()).then_some(f)
}
