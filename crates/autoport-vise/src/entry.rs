//! The plugin's entry points, on both hosts.
//!
//! On Windows VISE finds them by their exported names
//! (`entry/windows.rs`); on Linux Autoport's `PengVIn` mod hands [`plugin_init`] to `PengVIn`'s
//! port of VISE with `vise:register_plugin`, and has done the launch's work by then (the port
//! has no `vise_plugin_start_early`). At init, with add-ons that loaded, VISE hooks their engine
//! sound (`sound.rs`).

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::thread::JoinHandle;

use vise_plugin::{
    ABI_MAJOR, ABI_MINOR, ERR_ABI_MISMATCH, ERR_INTERNAL, ERR_INVALID_ARG, Host, HostApiV1,
    LogLevel, OK, PluginInfoV1, Status, StrView,
};

use crate::write::run::Done;

#[cfg(not(windows))]
mod other;
#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
use other as system;
#[cfg(windows)]
use windows as system;

/// The launch's work, started before VISE calls [`plugin_init`].
#[derive(Debug)]
pub enum Early {
    /// On a thread (Windows, from `vise_plugin_start_early`).
    Running(JoinHandle<Done>),
    /// Already done (`PengVIn`, in the mod's init).
    Done(Done),
}

static EARLY: Mutex<Option<Early>> = Mutex::new(None);

/// Keeps the launch's work for [`plugin_init`].
pub fn started(early: Early) {
    if let Ok(mut slot) = EARLY.lock() {
        *slot = Some(early);
    }
}

/// The log of a run that panicked.
pub(crate) fn stopped() -> Done {
    Done {
        lines: vec![(
            LogLevel::Error,
            "autoport: stopped by an internal error".into(),
        )],
        ..Done::default()
    }
}

/// The work [`started`], waited for.
fn take() -> Option<Done> {
    let early = EARLY.lock().ok()?.take()?;
    Some(match early {
        Early::Running(h) => h.join().unwrap_or_else(|_| stopped()),
        Early::Done(d) => d,
    })
}

/// VISE's entry point, `vise_plugin_init`: logs the launch's work.
///
/// # Safety
/// `host` and `info` are null or valid, per VISE's contract.
pub unsafe extern "C" fn plugin_init(host: *const HostApiV1, info: *mut PluginInfoV1) -> Status {
    catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: `info` is null (checked by `as_mut`) or points to a `PluginInfoV1` that VISE
        // lends for this call only (this function's contract); it is not kept past it.
        let Some(info) = (unsafe { info.as_mut() }) else {
            return ERR_INVALID_ARG;
        };
        *info = PluginInfoV1 {
            size: u32::try_from(size_of::<PluginInfoV1>()).unwrap_or(0),
            abi_major: ABI_MAJOR,
            abi_minor: ABI_MINOR,
            name: StrView::new("Autoport"),
            version: StrView::new(env!("CARGO_PKG_VERSION")),
            author: StrView::new("AlphaJack"),
        };
        // SAFETY: per the contract; VISE keeps the table valid until shutdown.
        let Some(checked) = (unsafe { Host::from_ptr(host) }) else {
            return ERR_ABI_MISMATCH;
        };
        let mut done = take().unwrap_or_else(system::late);
        if !done.sounds.is_empty() {
            let found = done
                .lookup
                .take()
                .unwrap_or_else(|| system::locate(checked));
            let hooked = found.and_then(|l| crate::sound::hook(checked, l, done.sounds.clone()));
            done.sound(hooked);
        }
        for (level, line) in &done.lines {
            checked.log(*level, line);
        }
        OK
    }))
    .unwrap_or(ERR_INTERNAL)
}
