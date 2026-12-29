//! Asks the game's texture streamer for the stock textures Czft `.ctex` files name without bytes
//! (`autoport_core::streamer`), on Windows. No code of the game is changed.

use std::ffi::c_void;
use std::sync::Mutex;

use autoport_core::streamer::{self, NameList};
use vise_plugin::{Host, HostApiV1, LogLevel};

/// `request(out handle, list, priority, kind, flag)` and `wanted(handle, amount)`, Win64.
type RequestFn = unsafe extern "win64" fn(*mut u32, *const NameList, u8, u32, u8);
type WantedFn = unsafe extern "win64" fn(u32, f32);

/// The game image VISE matched, from `vise_plugin_start_early`.
#[derive(Debug, Clone, Copy)]
pub struct Image {
    pub base: usize,
    pub size: usize,
    pub timestamp: u32,
}

#[derive(Debug, Clone, Copy)]
enum State {
    Ready,
    Made(u32),
    Off,
}

struct Asking {
    host: *const HostApiV1,
    /// Kept for good, as Czft keeps its list: the game may hold on to it.
    names: &'static [u64],
    request: usize,
    wanted: usize,
    state: Mutex<State>,
}

/// Checks `image` and registers the tick that asks for `names`. A line for the log.
pub fn start(
    host: Host<'_>,
    raw: *const HostApiV1,
    image: Option<Image>,
    names: Vec<u64>,
) -> String {
    let count = names.len();
    let Some(image) = image else {
        return format!(
            "{count} texture names not asked for: VISE gave no game image (update VISE)"
        );
    };
    let checked = streamer::check(image.timestamp, image.size, |rva, out| {
        // SAFETY: `check` keeps `rva + out.len()` within the image VISE matched, which is mapped.
        let own = unsafe { std::slice::from_raw_parts((image.base + rva) as *const u8, out.len()) };
        out.copy_from_slice(own);
        true
    });
    if let Err(e) = checked {
        return format!("{count} texture names not asked for: {e}");
    }
    let request: &'static Asking = Box::leak(Box::new(Asking {
        host: raw,
        names: Vec::leak(names),
        request: image.base + streamer::RVA_REQUEST,
        wanted: image.base + streamer::RVA_WANTED,
        state: Mutex::new(State::Ready),
    }));
    let user = std::ptr::from_ref(request).cast_mut().cast::<c_void>();
    // SAFETY: `tick` takes `user` as the leaked `Asking`, which lives for the process.
    match unsafe { host.register_tick(tick, user) } {
        Ok(_) => format!("{count} texture names will be asked for on the first script tick"),
        Err(status) => {
            format!("{count} texture names not asked for: VISE refused the tick ({status})")
        }
    }
}

/// VISE's tick: before the script hook exists VISE drives ticks itself, off the game's thread, so
/// nothing is asked until `script_tick` is live.
unsafe extern "C" fn tick(user: *mut c_void, _dt: f64) {
    // SAFETY: the leaked `Asking` given in `start`; VISE keeps its host table valid until shutdown.
    let r = unsafe { &*user.cast::<Asking>() };
    let Some(host) = (unsafe { Host::from_ptr(r.host) }) else {
        return;
    };
    let Ok(mut state) = r.state.try_lock() else {
        return;
    };
    match *state {
        State::Ready => {
            if !host.has("script_tick") {
                return;
            }
            let Ok(count) = u32::try_from(r.names.len()) else {
                *state = State::Off;
                return;
            };
            let list = NameList {
                names: r.names.as_ptr(),
                count,
            };
            let mut handle = streamer::NO_HANDLE;
            // SAFETY: the game's function, checked in `start`, called as Czft's loader calls it.
            unsafe {
                let request = std::mem::transmute::<usize, RequestFn>(r.request);
                request(
                    &raw mut handle,
                    &raw const list,
                    streamer::PRIORITY,
                    streamer::KIND,
                    0,
                );
            }
            if streamer::made(handle) {
                *state = State::Made(handle);
                host.log(
                    LogLevel::Info,
                    &format!(
                        "autoport: texture names: {count} asked of the game (request 0x{handle:x})"
                    ),
                );
            } else {
                *state = State::Off;
                host.log(
                    LogLevel::Warn,
                    &format!("autoport: texture names: the game made no request for {count}"),
                );
            }
        }
        State::Made(handle) => {
            // SAFETY: as above; the request is never released.
            unsafe { std::mem::transmute::<usize, WantedFn>(r.wanted)(handle, streamer::WHOLE) };
        }
        State::Off => {}
    }
}
