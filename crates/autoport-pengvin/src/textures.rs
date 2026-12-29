//! Asks the title's texture streamer for the stock textures Czft `.ctex` files name without bytes
//! (`autoport_core::streamer`).

use std::fmt;
use std::sync::Mutex;

use autoport_core::streamer::{self, NameList};
use pengvin_mod::Host;
use pengvin_mod::hooks::MemoryExt;

use crate::signature::original_bytes;

/// `request(out handle, list, priority, kind, flag)` and `wanted(handle, amount)`, Win64.
type RequestFn = unsafe extern "win64" fn(*mut u32, *const NameList, u8, u32, u8);
type WantedFn = unsafe extern "win64" fn(u32, f32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewError {
    NoNames,
    Check(streamer::CheckError),
}

impl fmt::Display for NewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoNames => f.write_str("no texture names to ask for"),
            Self::Check(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for NewError {}

/// The names, then the request made of them.
#[derive(Debug)]
pub struct Request {
    /// Kept for good, as Czft keeps its list: the title may hold on to it.
    names: &'static [u64],
    state: Mutex<State>,
}

#[derive(Debug, Clone, Copy)]
enum State {
    /// Checked, not asked yet.
    Ready {
        request: usize,
        wanted: usize,
    },
    Made {
        wanted: usize,
        handle: u32,
    },
    Off,
}

impl Request {
    /// Checks the title for `names`.
    ///
    /// # Errors
    /// Another build, other bytes, or no names.
    pub fn new(host: Host, names: Vec<u64>) -> Result<Self, NewError> {
        if names.is_empty() {
            return Err(NewError::NoNames);
        }
        let base = host.title_base();
        streamer::check(
            host.title_timestamp(),
            host.title_image_size() as usize,
            |rva, out| original_bytes(host, base + rva, out),
        )
        .map_err(NewError::Check)?;
        Ok(Self {
            names: Vec::leak(names),
            state: Mutex::new(State::Ready {
                request: base + streamer::RVA_REQUEST,
                wanted: base + streamer::RVA_WANTED,
            }),
        })
    }

    /// On the script thread, every tick. A line for the log when something happened.
    pub fn tick(&self, host: Host) -> Option<String> {
        let mut state = self.state.try_lock().ok()?;
        let (next, line) = self.step(*state, host.memory_ext());
        *state = next;
        drop(state);
        line
    }

    #[expect(
        unsafe_code,
        reason = "calls two title functions checked in `new`, under PengVIn's fault guard"
    )]
    fn step(&self, state: State, guard: MemoryExt) -> (State, Option<String>) {
        match state {
            State::Ready { request, wanted } => {
                let Ok(count) = u32::try_from(self.names.len()) else {
                    return (State::Off, None);
                };
                let list = NameList {
                    names: self.names.as_ptr(),
                    count,
                };
                let request = unsafe { std::mem::transmute::<usize, RequestFn>(request) };
                let mut handle = streamer::NO_HANDLE;
                let asked = guard.run_guarded(|| unsafe {
                    request(
                        &raw mut handle,
                        &raw const list,
                        streamer::PRIORITY,
                        streamer::KIND,
                        0,
                    );
                });
                match asked {
                    Err((signal, at)) => (
                        State::Off,
                        Some(format!(
                            "texture names: the request faulted (signal {signal} at 0x{at:x}); turned off"
                        )),
                    ),
                    Ok(()) if !streamer::made(handle) => (
                        State::Off,
                        Some(format!(
                            "texture names: the title made no request for {count}"
                        )),
                    ),
                    Ok(()) => (
                        State::Made { wanted, handle },
                        Some(format!(
                            "texture names: {count} asked of the title (request 0x{handle:x})"
                        )),
                    ),
                }
            }
            State::Made { wanted, handle } => {
                let f = unsafe { std::mem::transmute::<usize, WantedFn>(wanted) };
                match guard.run_guarded(|| unsafe { f(handle, streamer::WHOLE) }) {
                    Ok(()) => (state, None),
                    Err((signal, at)) => (
                        State::Off,
                        Some(format!(
                            "keeping the textures faulted (signal {signal} at 0x{at:x}): off"
                        )),
                    ),
                }
            }
            State::Off => (State::Off, None),
        }
    }
}
