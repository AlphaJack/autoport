//! One launch on either host: read the packs in `<data>/cars/`, plan, and write the VISE package
//! for vise-vfs, the report and `cars-metadata.json`.

use std::fs;
use std::path::{Path, PathBuf};

use autoport_core::cache::Cache;
use autoport_core::model::{Pack, Range};
use autoport_core::plan::Order;
use autoport_core::session::{self, Session};
use autoport_core::signature;
use autoport_core::text::{MIB_SHIFT, filled_lines};
use autoport_core::write::apply::{self, Serve};
use autoport_core::write::{addon_list, metadata, package};
use autoport_io::Disk;
use vise_plugin::LogLevel;

use crate::read::{game_dir, runner, settings::Settings};

/// Autoport's folder in the runner folder.
pub const DATA_DIR: &str = "autoport";
/// The report of the last launch, in the data folder.
pub const LOG_FILE: &str = "autoport.log";

const README: &str = "\
Put car packs here: the archive as downloaded (zip, 7z, rar) or its extracted folder.
Start the game and Autoport loads them. What it found is in autoport.log, next to this folder.

Each pack can be turned off, or given a higher priority when two packs change the same car, on
Autoport's page in VISE Menu or in settings.json next to this folder (keys ending in _on and
_priority; priority 0 to 100). Changes apply at the next start, or after the page's Rescan. Set
\"title_dir\" in settings.json if Autoport cannot find the game's folder.
";

/// Lines for VISE's log, in order.
pub type Lines = Vec<(LogLevel, String)>;

/// What a launch did: its lines, the stock texture names to ask the game for
/// (`autoport_core::streamer`), and whether the package changed.
#[derive(Debug, Default)]
pub struct Done {
    pub lines: Lines,
    pub requests: Vec<u64>,
    /// The package was written anew or removed: a VISE that already read `packages/` reads it
    /// again only when told (PengVIn's port: `vise:rescan`).
    pub changed: bool,
    /// The data folder, for the menu page (`menu.rs`).
    pub data: PathBuf,
    /// Each pack's settings, for the menu page.
    pub packs: Vec<Choice>,
}

/// A pack's settings and the add-ons it adds that the player owns (`owned.rs`).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub on: bool,
    pub priority: i64,
    pub owned: Vec<String>,
}

/// What the plugin knows about the process, for finding the title folder.
#[derive(Debug, Default, Clone)]
pub struct Process {
    /// The title folder, when the host gives it (`PengVIn`); else it is searched for.
    pub title: Option<PathBuf>,
    pub image: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    /// The title's signature check turned off in memory at start (a line for the log), or why
    /// not; `None`: not tried. Title files rebuilt whole load only with it off.
    pub signature: Option<Result<String, signature::Error>>,
}

/// Where a host keeps what a launch reads and writes.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Autoport's data folder: `cars/`, `cache/`, `settings.json`, the log, `cars-metadata.json`.
    pub data: PathBuf,
    pub packages: PathBuf,
    /// VISE's scripts folder (`owned.rs` reads its `vise.storage`).
    pub scripts: PathBuf,
    /// Warnings about where VISE reads (`ini.rs`), for the log.
    pub notes: Vec<String>,
    /// The folder of VISE's add-on list (`addon_list.rs`), when known.
    pub addon_list: Option<PathBuf>,
    pub vise: Vise,
}

/// Which VISE, and how it says whether it reads packages.
#[derive(Debug, Clone)]
pub enum Vise {
    /// Windows: the runner folder, with `vise-bundle.json` and other car loaders' folders.
    Runner(PathBuf),
    /// `PengVIn`'s port: its `mod.toml` version, when read.
    Port(Option<String>),
}

impl Layout {
    /// The Windows layout: everything in the runner folder, `packages` and `scripts` where VISE's
    /// config files put them (`ini.rs`), the add-on list under `local` (`%LOCALAPPDATA%`).
    #[must_use]
    pub fn windows(runner: &Path, local: Option<PathBuf>) -> Self {
        let folders = crate::read::ini::Folders::read(runner);
        Self {
            data: runner.join(DATA_DIR),
            notes: folders.warnings(),
            packages: folders.packages,
            scripts: folders.scripts,
            addon_list: local,
            vise: Vise::Runner(runner.to_path_buf()),
        }
    }
}

/// A host that serves byte ranges of the title's files (`PengVIn`). Without one, range packs are
/// rebuilt as loose files and staged.
pub trait Ranges {
    /// Serves all of one component's ranges (`raw`: its cars', [`Session::raw`]) or none. A line
    /// for the log, or why not.
    ///
    /// # Errors
    /// Why the ranges are not served.
    fn component(
        &mut self,
        pack: &str,
        raw: &[&Range],
        title: &Path,
        cache: Cache<'_>,
    ) -> Result<String, String>;
    /// Serves the new cars' shared tables as ranges. A line for the log, or why not.
    ///
    /// # Errors
    /// Why the ranges are not served.
    fn shared(&mut self, serve: &[Serve]) -> Result<String, String>;
}

#[expect(
    clippy::disallowed_methods,
    reason = "the host: VISE's folders come from the environment"
)]
fn env_path(k: &str) -> Option<PathBuf> {
    std::env::var_os(k)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Does the Windows launch's work in `runner_dir`. Never panics on bad input; problems become
/// lines.
#[must_use]
pub fn run(runner_dir: &Path, process: &Process) -> Done {
    let layout = Layout::windows(runner_dir, env_path("LOCALAPPDATA"));
    run_with(&layout, process, &env_path, None)
}

/// Lines collected for `vise.log` and `autoport.log`.
#[derive(Default)]
struct Out(Lines);

impl Out {
    fn say(&mut self, level: LogLevel, s: impl AsRef<str>) {
        self.0.push((level, format!("autoport: {}", s.as_ref())));
    }
}

/// Logs whether the settings file got the new packs.
fn said_saved(out: &mut Out, saved: std::io::Result<bool>, data: &Path) {
    match saved {
        Ok(true) => out.say(
            LogLevel::Info,
            format!(
                "added new packs to {}",
                data.join(crate::read::settings::FILE).display()
            ),
        ),
        Ok(false) => {}
        Err(e) => out.say(
            LogLevel::Warn,
            format!("{}: {e}", crate::read::settings::FILE),
        ),
    }
}

/// One launch in `layout`, with the environment `env` and, on a host that serves byte ranges,
/// `ranges`.
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "the host: the cars folder, its README and the metadata file"
)]
pub fn run_with(
    layout: &Layout,
    process: &Process,
    env: &dyn Fn(&str) -> Option<PathBuf>,
    ranges: Option<&mut dyn Ranges>,
) -> Done {
    let mut out = Out::default();
    let data = &layout.data;
    let cars = data.join("cars");
    if let Err(e) = fs::create_dir_all(&cars) {
        out.say(LogLevel::Error, format!("{}: {e}", cars.display()));
        return Done {
            lines: out.0,
            ..Done::default()
        };
    }
    fs::write(cars.join("README.txt"), README).ok();

    let reads = reads_packages(&mut out, layout);

    let mut settings = Settings::load(data);
    if let Some(e) = &settings.error {
        out.say(LogLevel::Warn, format!("{e}; using defaults"));
    }
    let title = find_title(&mut out, &settings, layout, process, env);
    let mut saved = Ok(false);
    let mut owned = Vec::new();
    let mut choices = Vec::new();
    let cache = data.join("cache");
    let mut s = session::open(
        &Disk,
        &cars,
        Cache(&cache),
        title.as_deref().ok(),
        |packs| {
            saved = settings.save_new_keys(data, packs);
            let mut order = settings.order(packs);
            owned = order.add_owned(&Disk, packs, data, Some(&layout.scripts));
            choices = choices_of(&settings, &order, packs);
            order
        },
    );
    opened(&mut out, &mut s, &owned, process);
    if let Ok(t) = &title {
        if let Some(r) = ranges {
            serve(&mut out, &mut s, r, t, Cache(&cache));
        } else {
            let mut lines = if reads.ranges {
                s.ranges_in_package(&Disk, t, Cache(&cache))
            } else {
                Vec::new()
            };
            // the rest: archive entries rebuilt as loose files
            lines.extend(s.stage_ranges(&Disk, t, Cache(&cache)));
            for line in lines {
                out.say(LogLevel::Info, line);
            }
        }
    }
    said_saved(&mut out, saved, data);
    report(&mut out, &s, title.is_err());
    if let Vise::Runner(runner) = &layout.vise {
        for w in crate::read::loaders::twice(runner, &s) {
            out.say(LogLevel::Warn, w);
        }
    }
    let mut changed = false;
    if reads.packages {
        changed = write_package(&mut out, &mut s, layout, reads.needs);
        list_addons(&mut out, layout.addon_list.as_deref(), data, &s.addons());
    }
    if let Err(e) = fs::write(data.join(metadata::FILE), s.metadata()) {
        out.say(LogLevel::Warn, format!("{}: {e}", metadata::FILE));
    }
    write_log(&mut out, data);
    Done {
        lines: out.0,
        // a VISE that reads `.needs` holds them itself
        requests: if reads.needs {
            Vec::new()
        } else {
            s.texture_requests()
        },
        changed,
        data: data.clone(),
        packs: choices,
    }
}

/// The opened session's lines and the `owned` add-ons' warnings; then the title files rebuilt
/// whole staged, or left out, by whether `process` turned the title's signature check off
/// (`Session::unsigned`).
fn opened(out: &mut Out, s: &mut Session, owned: &[String], process: &Process) {
    for line in owned {
        out.say(LogLevel::Warn, line);
    }
    for line in &s.log {
        out.say(LogLevel::Info, line);
    }
    let check = process
        .signature
        .clone()
        .unwrap_or(Err(signature::Error::NoImage));
    if let Some(line) = s.unsigned(&Disk, &check) {
        let level = if check.is_ok() {
            LogLevel::Info
        } else {
            LogLevel::Warn
        };
        out.say(level, line);
    }
}

fn choices_of(settings: &Settings, order: &Order, packs: &[Pack]) -> Vec<Choice> {
    settings
        .packs(packs)
        .into_iter()
        .zip(packs)
        .map(|((id, on, priority), p)| Choice {
            id,
            on,
            priority,
            owned: order.owned_in(p).into_iter().map(str::to_owned).collect(),
        })
        .collect()
}

#[expect(clippy::disallowed_methods, reason = "the host: the log file")]
fn write_log(out: &mut Out, data: &Path) {
    let text = out.0.iter().fold(String::new(), |mut t, (_, l)| {
        t.push_str(l);
        t.push('\n');
        t
    });
    if let Err(e) = fs::write(data.join(LOG_FILE), text) {
        out.say(LogLevel::Warn, format!("{LOG_FILE}: {e}"));
    }
}

fn serve(out: &mut Out, s: &mut Session, r: &mut dyn Ranges, title: &Path, cache: Cache<'_>) {
    for at in s.ranges() {
        let (id, c) = (&s.packs[at.pack].id, s.component(at));
        let served = r.component(id, &s.raw(at), title, cache);
        match served {
            Ok(line) => {
                out.say(LogLevel::Info, format!("{id} / {}: {line}", c.label));
                s.served(at);
            }
            Err(why) => out.say(
                LogLevel::Warn,
                format!(
                    "{id} / {}: not loaded: {}",
                    c.label,
                    apply::explain(&Disk, why, &s.packs, at.pack, c)
                ),
            ),
        }
    }
    // for a title without vise-vfs
    if !s.shared_ranges().is_empty() {
        match r.shared(s.shared_ranges()) {
            Ok(line) => out.say(LogLevel::Info, format!("shared tables: {line}")),
            Err(why) => out.say(LogLevel::Warn, format!("shared tables: not loaded: {why}")),
        }
    }
}

/// What this VISE reads from Autoport's package.
#[derive(Debug, Clone, Copy, Default)]
struct Reads {
    packages: bool,
    /// Byte ranges (`ranges/`), on Windows: `PengVIn` serves Autoport's own.
    ranges: bool,
    /// `<model>.needs` sidecars, in place of asking the texture streamer.
    needs: bool,
}

/// What this VISE reads; with the warnings about where (`Layout::notes`) when it reads packages.
fn reads_packages(out: &mut Out, layout: &Layout) -> Reads {
    let reads = vise_reads_packages(out, &layout.vise);
    if reads.packages {
        for note in &layout.notes {
            out.say(LogLevel::Warn, note);
        }
    }
    reads
}

fn vise_reads_packages(out: &mut Out, vise: &Vise) -> Reads {
    let runner_dir = match vise {
        Vise::Runner(r) => r,
        Vise::Port(version) => {
            let v = version.as_deref().unwrap_or("of unknown version");
            if package::vise_reads_packages(v) == Some(false) {
                let [a, b, c] = package::MIN_VISE;
                out.say(
                    LogLevel::Error,
                    format!(
                        "VISE {v}: does not read packages; update VISE to {a}.{b}.{c} or later"
                    ),
                );
                return Reads::default();
            }
            out.say(LogLevel::Info, format!("VISE {v}"));
            return Reads {
                packages: true,
                ..Reads::default()
            };
        }
    };
    match runner::reads_packages(runner_dir) {
        Ok(bundle) => {
            out.say(
                LogLevel::Info,
                bundle.as_ref().map_or_else(
                    || "no vise-bundle.json: assuming this VISE reads packages".to_owned(),
                    |b| format!("VISE {}", b.version),
                ),
            );
            Reads {
                packages: true,
                // without a bundle, files rebuilt from ranges load on any VISE
                ranges: bundle.as_ref().is_some_and(|b| b.ranges),
                needs: bundle.is_some_and(|b| b.needs),
            }
        }
        Err(e) => {
            out.say(LogLevel::Error, e.to_string());
            Reads::default()
        }
    }
}

fn find_title(
    out: &mut Out,
    settings: &Settings,
    layout: &Layout,
    process: &Process,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<PathBuf, game_dir::NotFound> {
    let runner = match &layout.vise {
        Vise::Runner(r) => r.as_path(),
        Vise::Port(_) => layout.data.as_path(),
    };
    let title = match &process.title {
        Some(t) => Ok(t.clone()),
        None => game_dir::find(&game_dir::Hints {
            setting: settings.title_dir(),
            image: process.image.clone(),
            exe: process.exe.clone(),
            runner,
            env,
            cwd: process.cwd.clone(),
        }),
    };
    match &title {
        Ok(t) => out.say(LogLevel::Info, format!("{}: title folder", t.display())),
        Err(e) => out.say(
            LogLevel::Warn,
            format!("{e}; packs that need the title's files are left out"),
        ),
    }
    title
}

/// The session's report, and the packs left out for want of the title folder.
fn report(out: &mut Out, s: &Session, no_title: bool) {
    for line in filled_lines(&s.report()) {
        out.say(LogLevel::Info, line);
    }
    if !no_title {
        return;
    }
    // the title's archives are needed to serve ranges or rebuild their entries
    for at in s.ranges() {
        let c = s.component(at);
        out.say(
            LogLevel::Warn,
            format!(
                "{} / {}: byte patches need the game's folder: set \"title_dir\" in settings.json",
                s.packs[at.pack].id, c.label
            ),
        );
    }
}

/// Writes `<packages>/autoport/`, or removes it when nothing is staged. Whether it changed.
fn write_package(out: &mut Out, s: &mut Session, layout: &Layout, needs: bool) -> bool {
    let (packages, data) = (&layout.packages, &layout.data);
    let dir = packages.join(package::ID);
    let written = s.write_package(&Disk, packages, needs);
    if let Ok(Some((_, w))) = &written {
        for line in &w.merged {
            out.say(LogLevel::Info, line);
        }
        for l in &w.left_out {
            out.say(LogLevel::Warn, l.to_string());
        }
    }
    match written {
        Ok(None) => false,
        Ok(Some((_, w))) if w.disabled => {
            out.say(
                LogLevel::Warn,
                format!(
                    "VISE package {}: turned off in VISE Manager ({} exists), so not written: turn it on there to load the cars",
                    dir.display(),
                    packages.join(package::DISABLED).join(package::ID).display()
                ),
            );
            false
        }
        Ok(Some((_, w))) if w.unchanged => {
            out.say(
                LogLevel::Info,
                format!("VISE package {}: unchanged", dir.display()),
            );
            false
        }
        Ok(Some((files, w))) => {
            out.say(
                LogLevel::Info,
                format!("VISE package {}: {files} files", dir.display()),
            );
            if w.copied > 0 {
                out.say(
                    LogLevel::Warn,
                    format!(
                        "VISE package: {} of {files} files copied, not hard-linked ({}): {} MiB more disk used; keep {} and {} on the same drive to avoid it",
                        w.copied,
                        w.link_error.as_deref().unwrap_or("unknown error"),
                        w.copied_bytes >> MIB_SHIFT,
                        data.display(),
                        packages.display()
                    ),
                );
            }
            true
        }
        Err(e) => {
            out.say(LogLevel::Error, format!("VISE package: not written: {e}"));
            false
        }
    }
}

/// Puts `added` in VISE's add-on list under `local`.
fn list_addons(out: &mut Out, local: Option<&Path>, data: &Path, added: &[addon_list::Addon]) {
    let Some(local) = local else {
        if !added.is_empty() {
            out.say(
                LogLevel::Warn,
                "VISE add-on list: no folder, LOCALAPPDATA is not set; add-ons are not put in it",
            );
        }
        return;
    };
    match addon_list::update(&Disk, addon_list::Folders { local, data }, added) {
        Ok(None) => {}
        Ok(Some(u)) => {
            let (line, warnings) = u.report();
            out.say(LogLevel::Info, line);
            for w in warnings {
                out.say(LogLevel::Warn, w);
            }
        }
        Err(e) => out.say(LogLevel::Warn, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use super::*;
    use autoport_core::names::SettingKey;
    use autoport_core::plan;

    #[test]
    fn stages_a_stream_pack_into_the_runner() {
        let runner = std::env::temp_dir().join(format!("autoport-run-{}", std::process::id()));
        fs::remove_dir_all(&runner).ok();
        fs::create_dir_all(&runner).unwrap();
        fs::write(
            runner.join("vise-bundle.json"),
            r#"{"version":"1.0.0","features":["packages"]}"#,
        )
        .unwrap();
        let stream = runner
            .join("autoport")
            .join("cars")
            .join("celta")
            .join("mods")
            .join("stream");
        fs::create_dir_all(&stream).unwrap();
        fs::write(stream.join("akane.zft"), b"m").unwrap();
        let none = |_: &str| None;
        let run_with_env =
            |runner: &Path, process: &Process, env: &dyn Fn(&str) -> Option<PathBuf>| {
                run_with(
                    &Layout::windows(runner, env("LOCALAPPDATA")),
                    process,
                    env,
                    None,
                )
            };

        let lines = run_with_env(&runner, &Process::default(), &none).lines;
        let text: Vec<&str> = lines.iter().map(|(_, l)| l.as_str()).collect();
        assert!(
            text.iter()
                .any(|l| l.contains("not found; set \"title_dir\"")),
            "{text:#?}"
        );
        let pkg = runner.join("packages").join("autoport");
        assert!(pkg.join("vise.mod.json").is_file(), "{text:#?}");
        assert!(runner.join("autoport").join("settings.json").is_file());
        assert!(runner.join("autoport").join("cars-metadata.json").is_file());
        assert!(
            fs::read_to_string(runner.join("autoport").join("autoport.log"))
                .unwrap()
                .contains("VISE package")
        );
        // Nothing changed: the package is left as it is.
        let again = run_with_env(&runner, &Process::default(), &none).lines;
        assert!(
            again.iter().any(|(_, l)| l.ends_with(": unchanged")),
            "{again:#?}"
        );

        // Turned off in settings.json: the package goes away at the next launch.
        let key = plan::setting_key("celta", SettingKey::On);
        let s = fs::read_to_string(runner.join("autoport").join("settings.json")).unwrap();
        fs::write(
            runner.join("autoport").join("settings.json"),
            s.replace(&format!("\"{key}\": true"), &format!("\"{key}\": false")),
        )
        .unwrap();
        let _lines = run_with_env(&runner, &Process::default(), &none);
        assert!(!pkg.exists());

        // A VISE without packages: nothing written there.
        fs::write(
            runner.join("vise-bundle.json"),
            r#"{"version":"0.1.0","features":[]}"#,
        )
        .unwrap();
        fs::write(runner.join("autoport").join("settings.json"), "{}").unwrap();
        let lines = run_with_env(&runner, &Process::default(), &none).lines;
        assert!(
            lines
                .iter()
                .any(|(lv, l)| *lv == LogLevel::Error && l.contains("update VISE"))
        );
        assert!(!pkg.exists());
        fs::remove_dir_all(&runner).unwrap();
    }
}
