//! The parts of VISE's native plugin interface that Autoport uses, translated from
//! `sdk/include/vise.h` (VISE 1.3.0, ABI 1.11, MIT): the entry point's two structs, logging,
//! capability queries, the matched game image (ABI 1.2) and function hooks (ABI 1.6).
//!
//! The plugin declares ABI 1.11, that of VISE 1.3.0 (`MIN_VISE`), and takes a host of that minor or
//! later whose table is at least as long as [`HostApiV1`] (`docs/abi.md`, "Versioning"). Nothing
//! here depends on PengVIn or on Windows; the plugin's exports live in the plugin crate.

use std::ffi::c_void;
use std::marker::PhantomData;

/// `VISE_ABI_MAJOR`: must match the host's.
pub const ABI_MAJOR: u16 = 1;
/// The minor the plugin declares and requires: VISE 1.3.0's.
pub const ABI_MINOR: u16 = 11;

/// `vise_status_t`.
pub type Status = i32;
pub const OK: Status = 0;
pub const ERR_INVALID_ARG: Status = 1;
pub const ERR_ABI_MISMATCH: Status = 2;
pub const ERR_NOT_SUPPORTED: Status = 3;
pub const ERR_ALREADY_REGISTERED: Status = 4;
pub const ERR_OUT_OF_MEMORY: Status = 5;
pub const ERR_NOT_FOUND: Status = 6;
pub const ERR_UNAVAILABLE: Status = 7;
pub const ERR_INTERNAL: Status = 8;

/// `vise_status_name`.
#[must_use]
pub const fn status_name(status: Status) -> &'static str {
    match status {
        OK => "ok",
        ERR_INVALID_ARG => "invalid_arg",
        ERR_ABI_MISMATCH => "abi_mismatch",
        ERR_NOT_SUPPORTED => "not_supported",
        ERR_ALREADY_REGISTERED => "already_registered",
        ERR_OUT_OF_MEMORY => "out_of_memory",
        ERR_NOT_FOUND => "not_found",
        ERR_UNAVAILABLE => "unavailable",
        ERR_INTERNAL => "internal",
        _ => "unknown",
    }
}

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

/// A host function Autoport does not call: only its place in the table matters.
pub type Unused = Option<unsafe extern "C" fn()>;

/// `VISE_HOOK_MAX_EXPECTED_BYTES`.
pub const HOOK_MAX_EXPECTED_BYTES: usize = 32;

/// `vise_hook_desc_v1` (ABI 1.6): a hook on the function at `target_rva` of the matched game image.
#[repr(C)]
#[derive(Debug)]
pub struct HookDescV1 {
    /// `sizeof(vise_hook_desc_v1)`.
    pub size: u32,
    /// Reserved: 0.
    pub flags: u32,
    /// The function's entry, from the image base.
    pub target_rva: u64,
    /// Called instead of the function, with its exact signature.
    pub detour: *const c_void,
    /// Receives the way to call the function as it was, before the hook goes live.
    pub original: *mut *mut c_void,
    /// Bytes the function must start with, or null.
    pub expected: *const u8,
    pub expected_len: u32,
    /// Reserved: 0.
    pub reserved: u32,
}

/// `vise_host_api_v1` as of ABI 1.11, up to the last field Autoport reads past; a host's table may
/// be longer.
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
    // ABI 1.1
    pub invoke_native: Unused,
    pub invoke_interface: Unused,
    pub resolve_native_name: Unused,
    // ABI 1.2
    pub is_menu_open: Unused,
    pub target_image:
        Option<unsafe extern "C" fn(ctx: *mut c_void, out: *mut TargetImageInfoV1) -> Status>,
    // ABI 1.3
    pub subscribe_event: Unused,
    pub unsubscribe_event: Unused,
    pub emit_event: Unused,
    // ABI 1.4
    pub register_script: Unused,
    pub unregister_script: Unused,
    pub script_wait: Unused,
    pub register_hud: Unused,
    pub unregister_hud: Unused,
    pub register_key: Unused,
    pub unregister_key: Unused,
    // ABI 1.5
    pub register_pause_entry: Unused,
    pub unregister_pause_entry: Unused,
    pub set_pause_page_active: Unused,
    pub return_to_pause_entry: Unused,
    // ABI 1.6
    pub register_hook: Option<
        unsafe extern "C" fn(ctx: *mut c_void, desc: *const HookDescV1, out: *mut Handle) -> Status,
    >,
    pub unregister_hook: Option<unsafe extern "C" fn(ctx: *mut c_void, handle: Handle) -> Status>,
    // ABI 1.7
    pub read_log: Unused,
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

/// `vise_target_image_info_v1`: passed to `vise_plugin_start_early`, and filled by the host's
/// `target_image` (ABI 1.2).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TargetImageInfoV1 {
    pub size: u32,
    pub coff_timestamp: u32,
    pub base_address: u64,
    pub image_size: u64,
    pub build: StrView,
}

/// `vise_host_compatible`: same major, a minor at least [`ABI_MINOR`] and a table at least as long
/// as [`HostApiV1`].
#[must_use]
pub const fn host_compatible(size: u32, abi_major: u16, abi_minor: u16) -> bool {
    abi_major == ABI_MAJOR && abi_minor >= ABI_MINOR && size as usize >= size_of::<HostApiV1>()
}

/// A checked host table.
#[derive(Clone, Copy, Debug)]
pub struct Host<'a> {
    table: *const HostApiV1,
    ctx: *mut c_void,
    lives: PhantomData<&'a HostApiV1>,
}

impl Host<'_> {
    /// The host behind `ptr`, when it is non-null and compatible.
    ///
    /// # Safety
    /// `ptr` is null or points to a host table of at least its `size` bytes that outlives the
    /// returned value (VISE keeps it valid until the plugin's shutdown).
    #[must_use]
    pub unsafe fn from_ptr(ptr: *const HostApiV1) -> Option<Self> {
        if ptr.is_null() {
            return None;
        }
        // SAFETY: non-null and valid per the caller; the header fields are read one by one, before
        // the size says how much more there is.
        let (size, major, minor, ctx) = unsafe {
            (
                (&raw const (*ptr).size).read(),
                (&raw const (*ptr).abi_major).read(),
                (&raw const (*ptr).abi_minor).read(),
                (&raw const (*ptr).ctx).read(),
            )
        };
        host_compatible(size, major, minor).then_some(Self {
            table: ptr,
            ctx,
            lives: PhantomData,
        })
    }

    /// One line in `vise.log`.
    pub fn log(&self, level: LogLevel, message: &str) {
        // SAFETY: a compatible host's table covers the field.
        let log = unsafe { (&raw const (*self.table).log).read() };
        // SAFETY: a compatible host's `log` is valid with its own `ctx`; the view lives for the call.
        unsafe { log(self.ctx, level, StrView::new(message)) }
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
        let mut handle = Handle::default();
        // SAFETY: a compatible host's table covers the field.
        let register = unsafe { (&raw const (*self.table).register_tick).read() };
        // SAFETY: as in `log`; `handle` outlives the call; the caller vouches for `f` and `user`.
        let status = unsafe { register(self.ctx, f, user, &raw mut handle) };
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
        // SAFETY: a compatible host's table covers the field.
        let query = unsafe { (&raw const (*self.table).query_capability).read() };
        // SAFETY: as in `log`; `present` outlives the call.
        let status = unsafe { query(self.ctx, StrView::new(name), &raw mut present) };
        status == OK && present != 0
    }

    /// The game image the host matched (ABI 1.2). Its `build` view lives as long as the host.
    ///
    /// # Errors
    /// [`ERR_NOT_SUPPORTED`] when the host's table has no function there, else the host's status
    /// ([`ERR_UNAVAILABLE`]: no image matched).
    pub fn target_image(&self) -> Result<TargetImageInfoV1, Status> {
        // SAFETY: a compatible host's table covers the field.
        let f =
            unsafe { (&raw const (*self.table).target_image).read() }.ok_or(ERR_NOT_SUPPORTED)?;
        let mut info = TargetImageInfoV1 {
            size: u32::try_from(size_of::<TargetImageInfoV1>()).unwrap_or(0),
            coff_timestamp: 0,
            base_address: 0,
            image_size: 0,
            build: StrView::new(""),
        };
        // SAFETY: the host's own function with its `ctx`; `info` is a live struct of the size it
        // says, the only memory the call writes.
        let status = unsafe { f(self.ctx, &raw mut info) };
        if status == OK { Ok(info) } else { Err(status) }
    }

    /// Hooks the function at `target_rva` of the matched game image (ABI 1.6, `"hooks"`).
    ///
    /// `detour` runs in its place, and `*original` receives the way to call it as it was, before
    /// the hook goes live. It must start with `expected` (at most [`HOOK_MAX_EXPECTED_BYTES`]).
    /// The handle, or why not.
    ///
    /// # Errors
    /// [`ERR_NOT_SUPPORTED`] when the host's table has no function there, [`ERR_INVALID_ARG`] for
    /// too many expected bytes, else the host's status.
    ///
    /// # Safety
    /// `detour` is a function with the game function's exact signature and calling convention,
    /// callable from any game thread for the life of the process; `original` is null or stays
    /// valid, and is read only atomically, for the life of the process.
    pub unsafe fn register_hook(
        &self,
        target_rva: u64,
        detour: *const c_void,
        original: *mut *mut c_void,
        expected: &[u8],
    ) -> Result<Handle, Status> {
        // SAFETY: as in `target_image`.
        let f =
            unsafe { (&raw const (*self.table).register_hook).read() }.ok_or(ERR_NOT_SUPPORTED)?;
        if expected.len() > HOOK_MAX_EXPECTED_BYTES {
            return Err(ERR_INVALID_ARG);
        }
        let desc = HookDescV1 {
            size: u32::try_from(size_of::<HookDescV1>()).unwrap_or(0),
            flags: 0,
            target_rva,
            detour,
            original,
            expected: if expected.is_empty() {
                std::ptr::null()
            } else {
                expected.as_ptr()
            },
            expected_len: u32::try_from(expected.len()).unwrap_or(0),
            reserved: 0,
        };
        let mut handle = Handle::default();
        // SAFETY: the host's own function with its `ctx`; `desc`, the bytes it points to and
        // `handle` live for the call; the caller vouches for `detour` and `original`.
        let status = unsafe { f(self.ctx, &raw const desc, &raw mut handle) };
        if status == OK {
            Ok(handle)
        } else {
            Err(status)
        }
    }

    /// Removes a hook [`Host::register_hook`] made (ABI 1.6).
    ///
    /// # Errors
    /// [`ERR_NOT_SUPPORTED`] when the host's table has no function there, else the host's status
    /// ([`ERR_UNAVAILABLE`]: the hook stays, and so does the handle).
    pub fn unregister_hook(&self, handle: Handle) -> Result<(), Status> {
        // SAFETY: as in `target_image`.
        let f = unsafe { (&raw const (*self.table).unregister_hook).read() }
            .ok_or(ERR_NOT_SUPPORTED)?;
        // SAFETY: the host's own function with its `ctx` and a plain handle.
        let status = unsafe { f(self.ctx, handle) };
        if status == OK { Ok(()) } else { Err(status) }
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

    unsafe extern "C" fn image(_: *mut c_void, out: *mut TargetImageInfoV1) -> Status {
        // SAFETY: the caller passes a live struct.
        let out = unsafe { &mut *out };
        assert_eq!(out.size as usize, size_of::<TargetImageInfoV1>());
        out.base_address = 0x1_4000_0000;
        out.image_size = 0x800_0000;
        OK
    }
    unsafe extern "C" fn hook(
        ctx: *mut c_void,
        desc: *const HookDescV1,
        out: *mut Handle,
    ) -> Status {
        // SAFETY: the test passes a `Seen` as ctx, and the caller a live descriptor and handle.
        let (seen, desc) = unsafe { (&mut *ctx.cast::<Seen>(), &*desc) };
        // SAFETY: `expected_len` bytes at `expected`, as the descriptor says.
        let expected =
            unsafe { std::slice::from_raw_parts(desc.expected, desc.expected_len as usize) };
        seen.0.push((
            LogLevel::Info,
            format!("hook +0x{:x} {expected:02x?}", desc.target_rva),
        ));
        assert_eq!(desc.size as usize, size_of::<HookDescV1>());
        assert_eq!((desc.flags, desc.reserved), (0, 0));
        // SAFETY: the caller's slot for the original.
        unsafe { *desc.original = desc.detour.cast_mut() };
        // SAFETY: a live handle.
        unsafe {
            *out = Handle {
                id: 7,
                generation: 1,
            }
        };
        OK
    }
    unsafe extern "C" fn unhook(_: *mut c_void, handle: Handle) -> Status {
        if handle.id == 7 { OK } else { ERR_NOT_FOUND }
    }

    fn table(seen: &mut Seen, size: u32, major: u16) -> HostApiV1 {
        HostApiV1 {
            size,
            abi_major: major,
            abi_minor: ABI_MINOR,
            ctx: std::ptr::from_mut(seen).cast(),
            log,
            register_tick: reg_tick,
            unregister_tick: unreg,
            query_capability: query,
            register_ui: reg_ui,
            unregister_ui: unreg,
            invoke_native: None,
            invoke_interface: None,
            resolve_native_name: None,
            is_menu_open: None,
            target_image: Some(image),
            subscribe_event: None,
            unsubscribe_event: None,
            emit_event: None,
            register_script: None,
            unregister_script: None,
            script_wait: None,
            register_hud: None,
            unregister_hud: None,
            register_key: None,
            unregister_key: None,
            register_pause_entry: None,
            unregister_pause_entry: None,
            set_pause_page_active: None,
            return_to_pause_entry: None,
            register_hook: Some(hook),
            unregister_hook: Some(unhook),
            read_log: None,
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
        for (size, major, minor) in [(full - 8, 1, 11), (full, 2, 11), (full, 1, 10)] {
            let mut t = table(&mut other, size, major);
            t.abi_minor = minor;
            // SAFETY: `t` lives until the end of this iteration, past the call.
            assert!(unsafe { Host::from_ptr(&raw const t) }.is_none());
        }
        // SAFETY: null is allowed.
        assert!(unsafe { Host::from_ptr(std::ptr::null()) }.is_none());
    }

    /// The matched image and a hook, from the host's table.
    #[test]
    fn calls_the_image_and_the_hooks() {
        let mut seen = Seen(Vec::new());
        let full = u32::try_from(size_of::<HostApiV1>()).unwrap();
        let t = table(&mut seen, full, 1);
        // SAFETY: `t` lives for the block.
        let host = unsafe { Host::from_ptr(&raw const t) }.unwrap();
        let info = host.target_image().unwrap();
        assert_eq!(
            (info.base_address, info.image_size),
            (0x1_4000_0000, 0x800_0000)
        );
        let mut original: *mut c_void = std::ptr::null_mut();
        let detour = 0x1234usize as *const c_void;
        // SAFETY: the fake host only stores the detour into `original`.
        let handle =
            unsafe { host.register_hook(0xDE_F480, detour, &raw mut original, &[0x56, 0x57]) }
                .unwrap();
        assert_eq!((handle.id, original.cast_const()), (7, detour));
        assert_eq!(host.unregister_hook(handle), Ok(()));
        assert_eq!(host.unregister_hook(Handle::default()), Err(ERR_NOT_FOUND));
        // SAFETY: as above; refused before the host is called.
        let long = unsafe { host.register_hook(1, detour, &raw mut original, &[0; 33]) };
        assert_eq!(long.unwrap_err(), ERR_INVALID_ARG);
        assert_eq!(
            seen.0,
            vec![(LogLevel::Info, "hook +0xdef480 [56, 57]".to_owned())]
        );
        assert_eq!(status_name(ERR_NOT_FOUND), "not_found");
        assert_eq!(status_name(99), "unknown");
    }
}
