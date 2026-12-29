//! `Autoport` for `PengVIn`: the byte ranges VISE can't serve, and the VISE plugin handed to
//! `PengVIn`'s port of VISE.
//!
//! At init the mod does the launch's work of the VISE plugin (`autoport_vise::write::run`, the
//! same as on Windows: packs, settings, the VISE package, the add-on list) with this mod serving
//! the range packs, then hands the plugin's `vise_plugin_init` to the port with
//! `vise:register_plugin` (as `vise-bridge` mods do), which logs the work to VISE's log, and sends
//! `vise:rescan` when the package changed after the port read `packages/`. A rescan from VISE
//! Menu (`autoport_vise::menu`) serves no new ranges: they wait for the next start.
//!
//! `register_vfs_override` (PengVIn 0.3.3, `pengvin-hle/src/modules/dstorage.rs`) splices raw
//! bytes into `DirectStorage` reads; ranges stack, the newest wins where they overlap, and a read
//! past a file's end works only if one override covers all of it. vise-vfs serves an entry it
//! replaces from the loose file, so a range inside that entry is not read; the plan keeps one
//! pack per car, so both never aim at one entry.
#![cfg(target_os = "linux")]
#![deny(unsafe_code)]

pub mod signature;
pub mod textures;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::{fmt, fs, io};

use autoport_core::cache::Cache;
use autoport_core::model::Range;
use autoport_core::write::apply::{self, Serve};
use autoport_vise::entry::{self, Early};
use autoport_vise::menu::ffi::set_rerun;
use autoport_vise::write::run::{self, Layout, Process, Ranges, Vise};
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

#[derive(Debug)]
struct Refused {
    file: String,
    offset: u64,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "PengVIn refused the override for {} at 0x{:x}",
            self.file, self.offset
        )
    }
}

/// Serves ranges through `PengVIn`, keeping their handles.
struct Served {
    host: Host,
    handles: Vec<u64>,
}

impl Served {
    /// Registers every range or none: their count, or the refused one.
    fn all(&mut self, serve: &[Serve]) -> Result<usize, Refused> {
        let world = self.host.world();
        let mut handles = Vec::with_capacity(serve.len());
        for s in serve {
            if let Some(h) = world.register_vfs_override(&s.file, s.offset, &s.bytes) {
                handles.push(h);
            } else {
                for h in handles {
                    let _ = world.unregister_vfs_override(h);
                }
                return Err(Refused {
                    file: s.file.clone(),
                    offset: s.offset,
                });
            }
        }
        let n = handles.len();
        self.handles.extend(handles);
        Ok(n)
    }
}

impl Ranges for Served {
    fn component(
        &mut self,
        _pack: &str,
        raw: &[&Range],
        title: &Path,
        cache: Cache<'_>,
    ) -> Result<String, String> {
        let p = apply::prepare(&autoport_io::Disk, raw.iter().copied(), title, cache)
            .map_err(|e| e.to_string())?;
        let n = self.all(&p.serve).map_err(|e| e.to_string())?;
        Ok(format!(
            "serving {n} ranges ({} already on disk)",
            p.already_on_disk
        ))
    }

    fn shared(&mut self, serve: &[Serve]) -> Result<String, String> {
        self.all(serve)
            .map(|n| format!("serving {n} ranges"))
            .map_err(|e| e.to_string())
    }
}

/// Ranges on a rescan from VISE Menu: `PengVIn` takes overrides at start.
struct AtStart;

const AT_START: &str = "byte ranges are served at start: restart the game";

impl Ranges for AtStart {
    fn component(
        &mut self,
        _: &str,
        _: &[&Range],
        _: &Path,
        _: Cache<'_>,
    ) -> Result<String, String> {
        Err(AT_START.into())
    }

    fn shared(&mut self, _: &[Serve]) -> Result<String, String> {
        Err(AT_START.into())
    }
}

/// `version = "..."` of a `mod.toml`.
fn mod_version(toml: &str) -> Option<&str> {
    toml.lines().find_map(|l| {
        let (k, v) = l.split_once('=')?;
        (k.trim() == "version").then(|| v.trim().trim_matches('"'))
    })
}

/// Where the launch reads and writes: this mod's data folder, and VISE's (`.pengvin/data/vise/`)
/// for `packages/`, `scripts/` and the add-on list (the port's README).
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
        scripts: vise.join("scripts"),
        notes: Vec::new(),
        addon_list: Some(vise),
        vise: Vise::Port(version),
    }
}

#[derive(Debug)]
enum InitError {
    /// PengVIn gave no data or title folder.
    NoFolders,
    /// The data folder can't be made.
    Data { path: PathBuf, source: io::Error },
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFolders => f.write_str("PengVIn gave no data or title folder"),
            Self::Data { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

struct Autoport {
    host: Host,
    handles: Mutex<Vec<u64>>,
    textures: Option<textures::Request>,
    ready: Mutex<Option<u64>>,
}

/// The request for the stock textures the kept packs name (`autoport_core::streamer`), when
/// there are any.
fn texture_request(host: Host, names: Vec<u64>) -> Option<textures::Request> {
    if names.is_empty() {
        return None;
    }
    let count = names.len();
    match textures::Request::new(host, names) {
        Ok(r) => Some(r),
        Err(e) => {
            host.log(
                LogLevel::Warn,
                &format!("autoport: {count} texture names not asked for: {e}"),
            );
            None
        }
    }
}

impl Autoport {
    /// What [`NativeMod::init`] does, with an error it can match on.
    #[expect(
        clippy::disallowed_methods,
        reason = "the host: this mod's data folder"
    )]
    fn start(host: Host) -> Result<Self, InitError> {
        let data = PathBuf::from(host.data_dir());
        let title = PathBuf::from(host.title_dir());
        if data.as_os_str().is_empty() || title.as_os_str().is_empty() {
            return Err(InitError::NoFolders);
        }
        if let Err(source) = fs::create_dir_all(&data) {
            return Err(InitError::Data { path: data, source });
        }
        // during init, before the title reads its archives: rebuilt ones load only with it off
        let process = Process {
            title: Some(title),
            signature: Some(signature::off(host)),
            ..Process::default()
        };
        let mut served = Served {
            host,
            handles: Vec::new(),
        };
        let none = |_: &str| None;
        let layout = layout(host, &data);
        let mut done = run::run_with(&layout, &process, &none, Some(&mut served));
        // vise-vfs is told through VISE Menu (`menu/ffi.rs`)
        set_rerun(Box::new(move || {
            run::run_with(&layout, &process, &|_: &str| None, Some(&mut AtStart))
        }));
        host.log(
            LogLevel::Info,
            &format!(
                "autoport: {} ranges served; what loaded is in VISE's log and {}",
                served.handles.len(),
                data.join(run::LOG_FILE).display()
            ),
        );
        if done.changed {
            host.events().emit(RESCAN, "{}", 0);
        }
        let textures = texture_request(host, std::mem::take(&mut done.requests));
        entry::started(Early::Done(done));
        Ok(Self {
            host,
            handles: Mutex::new(served.handles),
            textures,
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

    fn tick(&self, _frame: u32, _dt: f64, _player_ready: bool) {
        if let Some(line) = self.textures.as_ref().and_then(|t| t.tick(self.host)) {
            self.host.log(LogLevel::Info, &format!("autoport: {line}"));
        }
    }

    fn shutdown(&self) {
        if let Some(h) = self.ready.lock().ok().and_then(|mut r| r.take()) {
            self.host.events().unsubscribe(h);
        }
        let world = self.host.world();
        let handles = std::mem::take(
            &mut *self
                .handles
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        for h in handles {
            let _ = world.unregister_vfs_override(h);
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
