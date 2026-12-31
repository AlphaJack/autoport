//! `Autoport` for `PengVIn`: the VISE plugin handed to `PengVIn`'s port of VISE, with the work
//! the port gives a plugin no place for.
//!
//! At init, before the game reads its archives, the mod turns the game's archive signature check
//! off through `PengVIn`'s mod ABI (`signature.rs`; rebuilt archives load only with it off) and does
//! the launch's work of the VISE plugin (`autoport_vise::write::run`, the same as on Windows: packs,
//! the VISE package with its byte ranges and `.needs` sidecars, the add-on list): the
//! port has no `vise_plugin_start_early`. With add-ons that loaded, it then stages the call hook
//! that gives them their donor's engine sound (`sound.rs`). Then it hands the plugin's `vise_plugin_init` to the port
//! with `vise:register_plugin` (as `vise-bridge` mods do), which logs the work to VISE's log, and
//! sends `vise:rescan` when the package changed after the port read `packages/`.
#![cfg(target_os = "linux")]
#![deny(unsafe_code)]

pub mod signature;
pub mod sound;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{fmt, fs, io};

use autoport_vise::entry::{self, Early};
use autoport_vise::write::run::{self, Layout, Local, Process, Started, Vise};
use pengvin_mod::events::{EVENT_EXCLUDE_SELF, Events};
use pengvin_mod::{Host, LogLevel, NativeMod, Utf8, declare_mod};

/// The port's events: it reads `packages/` again on [`RESCAN`] (payload ignored), takes a plugin
/// on [`REGISTER`], and says [`READY`] when it starts after this mod.
const RESCAN: &str = "vise:rescan";
const REGISTER: &str = "vise:register_plugin";
const READY: &str = "vise:ready";
/// The plugin's name for the port (it takes one plugin per name).
const NAME: &str = "Autoport";

autoport_core::names! {
    /// A key of the `vise:register_plugin` payload (`vise-bridge`'s fields).
    RegisterKey {
        Name = "name",
        Dir = "dir",
        Init = "init",
        Shutdown = "shutdown",
    }
}

/// The `vise:register_plugin` payload for this mod's plugin.
fn register_payload(dir: &str) -> String {
    let init: unsafe extern "C" fn(_, _) -> _ = entry::plugin_init;
    serde_json::json!({
        (RegisterKey::Name.as_str()): NAME,
        (RegisterKey::Dir.as_str()): dir,
        (RegisterKey::Init.as_str()): format!("{:#x}", init as usize),
        (RegisterKey::Shutdown.as_str()): "0x0",
    })
    .to_string()
}

/// What the port is sent again on [`READY`].
static REGISTRATION: Mutex<Option<(Events, String)>> = Mutex::new(None);

/// Sends the registration, once more when the port says it is ready.
fn emit_registration() {
    if let Ok(r) = REGISTRATION.lock()
        && let Some((events, payload)) = r.as_ref()
    {
        events.emit(REGISTER, payload, EVENT_EXCLUDE_SELF);
    }
}

#[expect(unsafe_code, reason = "the event bus's callback ABI")]
unsafe extern "C" fn on_ready(_user: usize, _name: Utf8, _payload: Utf8) {
    std::panic::catch_unwind(emit_registration).ok();
}

/// The local date and time, for the log's first line.
#[expect(unsafe_code, reason = "the C library's clock and time zone")]
fn local_now() -> Option<Local> {
    // SAFETY: `time` with a null pointer only returns the time; `localtime_r` writes `tm` only.
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    // SAFETY: all zeroes is a valid `tm` (integers and a null pointer).
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `now` and `tm` are valid for the call, which keeps neither.
    if unsafe { libc::localtime_r(&raw const now, &raw mut tm) }.is_null() {
        return None;
    }
    Local::from_fields(
        i64::from(tm.tm_year) + TM_YEAR,
        [tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec].map(i64::from),
    )
}

/// The year `tm_year` counts from.
const TM_YEAR: i64 = 1900;

/// `version = "..."` of a `mod.toml`.
fn mod_version(toml: &str) -> Option<&str> {
    toml.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "version").then(|| v.trim().trim_matches('"'))
    })
}

/// Where the launch reads and writes: this mod's data folder, and VISE's (`.pengvin/data/vise/`)
/// for `packages/` and the add-on list (the port's README).
#[expect(
    clippy::disallowed_methods,
    reason = "the host: VISE's mod manifest beside this mod"
)]
fn layout(host: Host, data: &Path) -> Layout {
    let vise = data.parent().unwrap_or(data).join("vise");
    let version = Path::new(host.mod_dir())
        .parent()
        .and_then(|mods| fs::read_to_string(mods.join("vise").join("mod.toml")).ok())
        .and_then(|t| mod_version(&t).map(str::to_owned));
    Layout {
        data: data.to_path_buf(),
        packages: vise.join("packages"),
        notes: Vec::new(),
        addon_list: Some(vise),
        vise: Vise::Port(version),
    }
}

#[derive(Debug)]
enum InitError {
    /// PengVIn gave no data or game folder.
    NoFolders,
    /// The data folder can't be made.
    Data { path: PathBuf, source: io::Error },
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFolders => f.write_str("PengVIn gave no data or game folder"),
            Self::Data { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

struct Autoport {
    host: Host,
    ready: Mutex<Option<u64>>,
}

impl Autoport {
    /// What [`NativeMod::init`] does, with an error it can match on.
    #[expect(
        clippy::disallowed_methods,
        reason = "the host: this mod's data folder"
    )]
    fn start(host: Host) -> Result<Self, InitError> {
        let clock = Started::now(local_now());
        let data = PathBuf::from(host.data_dir());
        let game = PathBuf::from(host.title_dir());
        if data.as_os_str().is_empty() || game.as_os_str().is_empty() {
            return Err(InitError::NoFolders);
        }
        if let Err(source) = fs::create_dir_all(&data) {
            return Err(InitError::Data { path: data, source });
        }
        // during init, before the game reads its archives: rebuilt ones load only with it off
        let process = Process {
            game: Some(game),
            signature: Some(signature::off(host)),
            ..Process::default()
        };
        let none = |_: &str| None;
        let layout = layout(host, &data);
        let mut done = run::run_with(&layout, &process, &none, &clock);
        if !done.sounds.is_empty() {
            // during init too: a call hook is staged before the game runs
            let hooked = sound::hook(host, done.sounds.clone());
            if let Err(e) = &hooked {
                host.log(LogLevel::Warn, &format!("{}engine sound: {e}", run::SOURCE));
            }
            done.sound(hooked);
        }
        host.log(
            LogLevel::Info,
            &format!(
                "{}what loaded is in VISE's log and {}",
                run::SOURCE,
                data.join(run::LOG_FILE).display()
            ),
        );
        if done.changed {
            host.events().emit(RESCAN, "{}", 0);
        }
        entry::started(Early::Done(done));
        Ok(Self {
            host,
            ready: Mutex::new(None),
        })
    }
}

impl NativeMod for Autoport {
    /// The trait's signature takes the error as text: [`Autoport::start`]'s, shown.
    fn init(host: Host) -> Result<Self, String> {
        Self::start(host).map_err(|e| e.to_string())
    }

    /// Hands the plugin to the port, now and when it says it is ready (it takes a name once).
    fn register(&self, host: Host) -> Result<(), String> {
        if let Ok(mut r) = REGISTRATION.lock() {
            *r = Some((host.events(), register_payload(host.mod_dir())));
        }
        if let Ok(mut ready) = self.ready.lock() {
            *ready = host.events().subscribe(READY, on_ready, 0);
        }
        emit_registration();
        Ok(())
    }

    fn shutdown(&self) {
        if let Some(h) = self.ready.lock().ok().and_then(|mut r| r.take()) {
            self.host.events().unsubscribe(h);
        }
    }
}

declare_mod!(Autoport);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registration_has_vise_bridge_s_fields() {
        let v: serde_json::Value = serde_json::from_str(&register_payload("/m/\"a\"")).unwrap();
        assert_eq!(v["name"], NAME);
        assert_eq!(v["dir"], "/m/\"a\"");
        assert!(v["init"].as_str().unwrap().starts_with("0x"));
        assert_eq!(v["shutdown"], "0x0");
        assert_eq!(
            mod_version("name = \"VISE\"\nversion = \"1.2.0\"\n"),
            Some("1.2.0")
        );
    }
}
