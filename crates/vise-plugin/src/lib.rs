//! The ABI 1.0 part of VISE's native plugin interface, translated from `sdk/include/vise.h`
//! (VISE `45bc296`, MIT): the entry point's two structs, logging and capability queries.
//!
//! Later ABI minors only append fields to [`HostApiV1`], so a plugin that declares minor 0 and
//! reads only this prefix loads on every 1.x host (`docs/abi.md`, "Versioning"). Nothing here
//! depends on PengVIn or on Windows; the plugin's exports live in the plugin crate.

use std::ffi::c_void;

/// `VISE_ABI_MAJOR`: must match the host's.
pub const ABI_MAJOR: u16 = 1;
/// The minor this crate's [`HostApiV1`] prefix needs: 1.0.
pub const ABI_MINOR: u16 = 0;

/// `vise_status_t`.
pub type Status = i32;
pub const OK: Status = 0;
pub const ERR_INVALID_ARG: Status = 1;
pub const ERR_ABI_MISMATCH: Status = 2;
pub const ERR_INTERNAL: Status = 8;

/// `vise_log_level_t`.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Trace = 0,
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
}

/// `vise_str_view_t`: borrowed bytes, not NUL-terminated.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct StrView {
    pub data: *const u8,
    pub len: usize,
}

impl StrView {
    /// A view of `s`; valid as long as `s`.
    #[must_use]
    pub const fn new(s: &str) -> Self {
        Self {
            data: s.as_ptr(),
            len: s.len(),
        }
    }
}

/// `vise_handle_t`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct Handle {
    pub id: u32,
    pub generation: u32,
}

/// `vise_tick_fn`.
pub type TickFn = unsafe extern "C" fn(user: *mut c_void, dt_seconds: f64);
/// `vise_ui_fn`.
pub type UiFn = unsafe extern "C" fn(user: *mut c_void);

/// `vise_host_api_v1`, up to the last ABI 1.0 field. A newer host's table is longer; only this
/// prefix is read.
#[repr(C)]
#[derive(Debug)]
pub struct HostApiV1 {
    pub size: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub ctx: *mut c_void,
    pub log: unsafe extern "C" fn(ctx: *mut c_void, level: LogLevel, message: StrView),
    pub register_tick: unsafe extern "C" fn(
        ctx: *mut c_void,
        f: TickFn,
        user: *mut c_void,
        out: *mut Handle,
    ) -> Status,
    pub unregister_tick: unsafe extern "C" fn(ctx: *mut c_void, handle: Handle) -> Status,
    pub query_capability:
        unsafe extern "C" fn(ctx: *mut c_void, name: StrView, out_present: *mut i32) -> Status,
    pub register_ui: unsafe extern "C" fn(
        ctx: *mut c_void,
        tab: StrView,
        f: UiFn,
        user: *mut c_void,
        out: *mut Handle,
    ) -> Status,
    pub unregister_ui: unsafe extern "C" fn(ctx: *mut c_void, handle: Handle) -> Status,
}

/// `vise_plugin_info_v1`. The views must stay valid while the module is loaded: use literals.
#[repr(C)]
#[derive(Debug)]
pub struct PluginInfoV1 {
    pub size: u32,
    pub abi_major: u16,
    pub abi_minor: u16,
    pub name: StrView,
    pub version: StrView,
    pub author: StrView,
}

/// `vise_target_image_info_v1`, passed to `vise_plugin_start_early`.
#[repr(C)]
#[derive(Debug)]
pub struct TargetImageInfoV1 {
    pub size: u32,
    pub coff_timestamp: u32,
    pub base_address: u64,
    pub image_size: u64,
    pub build: StrView,
}

/// `vise_host_compatible` for this crate's prefix: same major, and a table at least as long as
/// the ABI 1.0 fields.
#[must_use]
pub fn host_compatible(host: &HostApiV1) -> bool {
    host.abi_major == ABI_MAJOR && host.size as usize >= size_of::<HostApiV1>()
}

/// A checked host table.
#[derive(Clone, Copy, Debug)]
pub struct Host<'a>(&'a HostApiV1);

impl Host<'_> {
    /// The host behind `ptr`, when it is non-null and compatible.
    ///
    /// # Safety
    /// `ptr` is null or points to a host table that outlives the returned value (VISE keeps it valid until
    /// the plugin's shutdown).
    #[must_use]
    pub unsafe fn from_ptr(ptr: *const HostApiV1) -> Option<Self> {
        // SAFETY: the caller guarantees `ptr` is null or valid for `'a`.
        let host = unsafe { ptr.as_ref() }?;
        host_compatible(host).then_some(Self(host))
    }

    /// One line in `vise.log`.
    pub fn log(&self, level: LogLevel, message: &str) {
        // SAFETY: a compatible host's `log` is valid with its own `ctx`; the view lives for the call.
        unsafe { (self.0.log)(self.0.ctx, level, StrView::new(message)) }
    }

    /// Registers `f` to run with `user` on every tick (on the script thread once VISE's script hook
    /// exists). The handle, or the host's status.
    ///
    /// # Errors
    /// The host's status when it refuses.
    ///
    /// # Safety
    /// `f` must be safe to call with `user` from VISE's tick thread until the plugin's shutdown.
    pub unsafe fn register_tick(&self, f: TickFn, user: *mut c_void) -> Result<Handle, Status> {
        let mut handle = Handle {
            id: 0,
            generation: 0,
        };
        // SAFETY: as in `log`; `handle` outlives the call; the caller vouches for `f` and `user`.
        let status = unsafe { (self.0.register_tick)(self.0.ctx, f, user, &raw mut handle) };
        if status == OK {
            Ok(handle)
        } else {
            Err(status)
        }
    }

    /// Whether the host reports the capability `name` as live.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        let mut present = 0;
        // SAFETY: as in `log`; `present` outlives the call.
        let status =
            unsafe { (self.0.query_capability)(self.0.ctx, StrView::new(name), &raw mut present) };
        status == OK && present != 0
    }
}

/// The layout of `vise.h` with 8-byte pointers; 32-bit pointers move every offset.
#[cfg(all(test, target_pointer_width = "64"))]
mod layout_x64;

#[cfg(test)]
mod tests {
    use super::*;

    struct Seen(Vec<(LogLevel, String)>);

    unsafe extern "C" fn log(ctx: *mut c_void, level: LogLevel, m: StrView) {
        // SAFETY: the test passes a `Seen` as ctx and a valid view.
        let seen = unsafe { &mut *ctx.cast::<Seen>() };
        // SAFETY: `m` views a live `&str`.
        let s = unsafe { std::str::from_utf8(std::slice::from_raw_parts(m.data, m.len)) };
        seen.0.push((level, s.unwrap().to_owned()));
    }
    unsafe extern "C" fn reg_tick(
        _: *mut c_void,
        _: TickFn,
        _: *mut c_void,
        _: *mut Handle,
    ) -> Status {
        ERR_INTERNAL
    }
    unsafe extern "C" fn unreg(_: *mut c_void, _: Handle) -> Status {
        ERR_INTERNAL
    }
    unsafe extern "C" fn query(_: *mut c_void, name: StrView, out: *mut i32) -> Status {
        // SAFETY: the view and `out` are valid for the call.
        unsafe {
            *out = i32::from(std::slice::from_raw_parts(name.data, name.len) == b"natives");
        }
        OK
    }
    unsafe extern "C" fn reg_ui(
        _: *mut c_void,
        _: StrView,
        _: UiFn,
        _: *mut c_void,
        _: *mut Handle,
    ) -> Status {
        ERR_INTERNAL
    }

    fn table(seen: &mut Seen, size: u32, major: u16) -> HostApiV1 {
        HostApiV1 {
            size,
            abi_major: major,
            abi_minor: 10,
            ctx: std::ptr::from_mut(seen).cast(),
            log,
            register_tick: reg_tick,
            unregister_tick: unreg,
            query_capability: query,
            register_ui: reg_ui,
            unregister_ui: unreg,
        }
    }

    #[test]
    fn checks_and_calls_the_host() {
        let mut seen = Seen(Vec::new());
        let full = u32::try_from(size_of::<HostApiV1>()).unwrap();
        let t = table(&mut seen, full + 64, 1);
        // SAFETY: `t` lives for the block.
        let host = unsafe { Host::from_ptr(&raw const t) }.unwrap();
        host.log(LogLevel::Warn, "hi");
        assert!(host.has("natives") && !host.has("overlay"));
        assert_eq!(seen.0, vec![(LogLevel::Warn, "hi".to_owned())]);

        let mut other = Seen(Vec::new());
        for (size, major) in [(full - 8, 1), (full, 2)] {
            let t = table(&mut other, size, major);
            // SAFETY: `t` lives until the end of this iteration, past the call.
            assert!(unsafe { Host::from_ptr(&raw const t) }.is_none());
        }
        // SAFETY: null is allowed.
        assert!(unsafe { Host::from_ptr(std::ptr::null()) }.is_none());
    }
}
