//! The plugin's exports on Windows: `vise_plugin_start_early` starts the launch's work on a
//! thread as soon as VISE has found the game, and `vise_plugin_init` waits for it, so the package
//! is complete before `vise-vfs.asi` loads. Without the early call init does the
//! work itself.

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;

use autoport_ir::span::Span;
use autoport_runtime::signature::Error as ScanError;
use autoport_runtime::sound::{self, Error, Lookup};
use vise_plugin::{Host, HostApiV1, LogLevel, PluginInfoV1, Status, StrView, TargetImageInfoV1};

use super::Early;
use crate::image::{Image, held, module_at, module_file, read, sections};
use crate::read::runner;
use crate::write::run::{self, Done, Local, Process, Started};

/// This plugin's own file (VISE may load a copy under `plugins\.vise-hot\`).
fn own_file() -> Option<PathBuf> {
    static MARK: u16 = 0;
    module_file(module_at(&raw const MARK)?)
}

/// The launch's work, in the game of the `build` VISE named; then, with add-ons that loaded, their
/// engine sound's lookup found in `game`, the image VISE found, for VISE to hook at init
/// (`crate::sound`).
fn work(image: Option<PathBuf>, game: Option<Image>, build: Option<String>) -> Done {
    let clock = Started::shared(Local::now());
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
        game: None,
        image,
        exe: module_file(std::ptr::null_mut()),
        cwd: std::env::current_dir().ok(),
        build,
    };
    let mut done = catch_unwind(AssertUnwindSafe(|| run::run(&runner, &process, &clock)))
        .unwrap_or_else(|_| super::stopped());
    if let Some(game) = game
        && !done.sounds.is_empty()
    {
        done.lookup = Some(locate_in(game));
    }
    done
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
        // SAFETY: `image` is null (checked by `as_ref`) or valid for this call (this function's
        // contract); it is only read here, and its size checked before any field is used.
        let info =
            unsafe { image.as_ref() }.filter(|i| i.size as usize >= size_of::<TargetImageInfoV1>());
        let base = info.map_or(0, |i| i.base_address);
        let build = info.and_then(|i| build_of(i.build));
        let image = info.and_then(Image::of);
        // The image's file, when Windows maps the game as a module (a manually mapped image has
        // none and the call fails).
        let file = usize::try_from(base)
            .ok()
            .filter(|b| *b != 0)
            .and_then(|b| module_file(b as *mut c_void));
        if let Ok(h) = std::thread::Builder::new()
            .name("autoport".into())
            .spawn(move || work(file, image, build))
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
    // SAFETY: this function's contract is `plugin_init`'s, which the caller (VISE) upholds.
    unsafe { super::plugin_init(host, info) }
}

/// The sound lookup in the game image VISE matched, found through its call at init: when the
/// early call gave no image ([`locate_in`]).
///
/// # Errors
/// VISE matched no image, or [`locate_in`]'s.
pub(super) fn locate(host: Host<'_>) -> Result<Lookup, Error> {
    let info = host.target_image().map_err(|_| Error::NoImage)?;
    locate_in(Image::of(&info).ok_or(Error::NoImage)?)
}

/// The sound lookup in `image`, found through its call. Done on the early thread when VISE gave
/// the image there, before other mods' loaders are likely to have redirected the call.
///
/// # Errors
/// [`sound::locate`]'s; [`Error::Held`] when another mod's patch is over the code around the call.
fn locate_in(image: Image) -> Result<Lookup, Error> {
    let sections = sections(image)?;
    let span = Span {
        at: image.base,
        len: image.size,
    };
    match sound::locate(&sections, span, |rva, out| read(image, rva, out)) {
        Err(Error::Scan(ScanError::Found(0))) => {
            let patch = held(image, &sections, &sound::PATTERN);
            Err(patch.map_or(Error::Scan(ScanError::Found(0)), Error::Held))
        }
        found => found,
    }
}

/// The work when VISE did not call `vise_plugin_start_early`.
pub(super) fn late() -> Done {
    work(None, None, None)
}

/// The game's build VISE names in its early call, when it names one.
fn build_of(build: StrView) -> Option<String> {
    if build.data.is_null() || build.len == 0 {
        return None;
    }
    // SAFETY: VISE's view of `len` bytes, valid for its early call, which this runs in; copied
    // out before it returns.
    let bytes = unsafe { std::slice::from_raw_parts(build.data, build.len) };
    Some(String::from_utf8_lossy(bytes).into_owned())
}
