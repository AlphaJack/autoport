//! The plugin's exports on Windows: `vise_plugin_start_early` starts the launch's work on a
//! thread as soon as VISE has found the game, and `vise_plugin_init` waits for it, so the package
//! is complete before `vise-vfs.asi` loads. Without the early call (older VISE) init does the
//! work itself.

use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;

use autoport_core::signature;
use vise_plugin::{Host, HostApiV1, LogLevel, PluginInfoV1, Status, TargetImageInfoV1};

use super::Early;
use crate::menu::ffi::set_rerun;
use crate::read::runner;
use crate::textures::{self, Image};
use crate::write::run::{self, Done, Process};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, address: *const u16, module: *mut *mut c_void) -> i32;
    fn GetModuleFileNameW(module: *mut c_void, file: *mut u16, size: u32) -> u32;
}
const FROM_ADDRESS: u32 = 0x4;
const UNCHANGED_REFCOUNT: u32 = 0x2;
/// UTF-16 units first lent for a module's file name; more when it does not fit.
const PATH_START: usize = 1024;
/// UTF-16 units past which a module's file name is given up on.
const PATH_MAX: usize = 32 * 1024;

/// The game image VISE matched, from the early call.
static IMAGE: Mutex<Option<Image>> = Mutex::new(None);
/// The signature check turned off in it, from the early call ([`crate::signature::off`]).
static SIGNATURE: Mutex<Option<Result<String, signature::Error>>> = Mutex::new(None);

/// A module's file; `module` null means the process's executable.
fn module_file(module: *mut c_void) -> Option<PathBuf> {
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

/// This plugin's own file (VISE may load a copy under `plugins\.vise-hot\`).
fn own_file() -> Option<PathBuf> {
    static MARK: u16 = 0;
    let mut module = std::ptr::null_mut();
    // SAFETY: the address is inside this module; no reference count is taken.
    let ok = unsafe {
        GetModuleHandleExW(
            FROM_ADDRESS | UNCHANGED_REFCOUNT,
            &raw const MARK,
            &raw mut module,
        )
    };
    if ok == 0 { None } else { module_file(module) }
}

fn work(image: Option<PathBuf>) -> Done {
    let Some(runner) = own_file().as_deref().and_then(runner::runner_dir) else {
        return Done {
            lines: vec![(
                LogLevel::Error,
                "autoport: no vise_core.dll above autoport.asi: put it in VISE's plugins folder"
                    .into(),
            )],
            ..Done::default()
        };
    };
    let process = Process {
        title: None,
        image,
        exe: module_file(std::ptr::null_mut()),
        cwd: std::env::current_dir().ok(),
        signature: SIGNATURE.lock().ok().and_then(|s| s.clone()),
    };
    catch_unwind(AssertUnwindSafe(|| run::run(&runner, &process)))
        .unwrap_or_else(|_| super::stopped())
}

/// Called by VISE as soon as it has found the game, before any plugin's init. No host table yet.
///
/// # Safety
/// `image` is null or valid for the call (VISE's contract).
#[unsafe(no_mangle)]
#[expect(
    unreachable_pub,
    reason = "VISE finds it by its exported name, not through Rust"
)]
pub unsafe extern "C" fn vise_plugin_start_early(image: *const TargetImageInfoV1) {
    catch_unwind(|| {
        // SAFETY: valid for the call, per the contract; only read here.
        let info =
            unsafe { image.as_ref() }.filter(|i| i.size as usize >= size_of::<TargetImageInfoV1>());
        let base = info.map_or(0, |i| i.base_address);
        let image = info.and_then(|i| {
            usize::try_from(i.base_address)
                .ok()
                .zip(usize::try_from(i.image_size).ok())
                .filter(|&(b, _)| b != 0)
                .map(|(base, size)| Image {
                    base,
                    size,
                    timestamp: i.coff_timestamp,
                })
        });
        if let Ok(mut slot) = IMAGE.lock() {
            *slot = image;
        }
        // before the game reads its archives: rebuilt ones load only with it off
        if let (Some(image), Ok(mut slot)) = (image, SIGNATURE.lock()) {
            *slot = Some(crate::signature::off(image));
        }
        // The image's file, when Windows maps the game as a module (a manually mapped image has
        // none and the call fails).
        let file = usize::try_from(base)
            .ok()
            .filter(|b| *b != 0)
            .and_then(|b| module_file(b as *mut c_void));
        let again = file.clone();
        set_rerun(Box::new(move || work(again.clone())));
        if let Ok(h) = std::thread::Builder::new()
            .name("autoport".into())
            .spawn(move || work(file))
        {
            super::started(Early::Running(h));
        }
    })
    .ok();
}

/// VISE's entry point: [`super::plugin_init`] under its exported name.
///
/// # Safety
/// As [`super::plugin_init`].
#[unsafe(no_mangle)]
#[expect(
    unreachable_pub,
    reason = "VISE finds it by its exported name, not through Rust"
)]
pub unsafe extern "C" fn vise_plugin_init(
    host: *const HostApiV1,
    info: *mut PluginInfoV1,
) -> Status {
    // SAFETY: the same contract.
    unsafe { super::plugin_init(host, info) }
}

/// The work when VISE did not call `vise_plugin_start_early` (an older VISE).
pub(super) fn late() -> Done {
    set_rerun(Box::new(|| work(None)));
    work(None)
}

/// Starts the texture requests `names` (`textures.rs`), with a line for the log.
pub(super) fn after(host: Host<'_>, raw: *const HostApiV1, names: &mut Vec<u64>) {
    if names.is_empty() {
        return;
    }
    let names = std::mem::take(names);
    let image = IMAGE.lock().ok().and_then(|i| *i);
    let line = textures::start(host, raw, image, names);
    host.log(LogLevel::Info, &format!("autoport: {line}"));
}
