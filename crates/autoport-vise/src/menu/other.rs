//! VISE Menu on Linux: built into `PengVIn`'s port of VISE, the library whose functions fill the
//! host table. That library is opened `RTLD_LOCAL`, so it is found by the address of its `log`
//! and asked for `vise_menu_get_ext_v1`.

use std::ffi::{c_char, c_int, c_void};

use vise_plugin::HostApiV1;

/// `Dl_info`.
#[repr(C)]
struct DlInfo {
    file: *const c_char,
    base: *mut c_void,
    symbol: *const c_char,
    address: *mut c_void,
}

unsafe extern "C" {
    fn dladdr(address: *const c_void, info: *mut DlInfo) -> c_int;
    fn dlopen(file: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(library: *mut c_void) -> c_int;
}

/// glibc's `RTLD_NOW`.
const NOW: c_int = 2;
/// glibc's `RTLD_NOLOAD`: only a library already loaded.
const NO_LOAD: c_int = 4;

/// The address of `vise_menu_get_ext_v1` in the library behind `host`'s functions.
pub(super) fn getter(host: *const HostApiV1) -> Option<*mut c_void> {
    // SAFETY: the host table is valid until the plugin's shutdown (`ffi::start`).
    let log = unsafe { host.as_ref() }?.log as *const c_void;
    let mut info = DlInfo {
        file: std::ptr::null(),
        base: std::ptr::null_mut(),
        symbol: std::ptr::null(),
        address: std::ptr::null_mut(),
    };
    // SAFETY: `info` outlives the call.
    if unsafe { dladdr(log, &raw mut info) } == 0 || info.file.is_null() {
        return None;
    }
    // SAFETY: `file` is dladdr's NUL-terminated name of a loaded library; NOLOAD loads nothing.
    let library = unsafe { dlopen(info.file, NOW | NO_LOAD) };
    if library.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated name.
    let f = unsafe { dlsym(library, c"vise_menu_get_ext_v1".as_ptr()) };
    // SAFETY: the reference dlopen took; the port stays loaded by PengVIn.
    unsafe { dlclose(library) };
    (!f.is_null()).then_some(f)
}
