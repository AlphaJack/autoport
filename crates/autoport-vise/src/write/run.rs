//! One launch on either host: read the packs in `<data>/cars/`, plan, and write the VISE package
//! for vise-vfs, the report and `cars-metadata.json`.

use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use autoport_core::cache::Cache;
use autoport_core::log::{self, Row};
use autoport_core::session::{self, Session};
use autoport_core::signature;
use autoport_core::sound::{self, Table};
use autoport_core::text::{MIB_SHIFT, filled_lines};
use autoport_core::write::{addon_list, metadata, package};
use autoport_io::Disk;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tracing::{Level, error, info, warn};
use vise_plugin::LogLevel;

use crate::read::{game_dir, runner};

/// Autoport's folder in the runner folder.
pub const DATA_DIR: &str = "autoport";
/// The report of the last launch, in the data folder; the one before is `autoport.old.log`.
pub const LOG_FILE: &str = log::FILE_NAME;
/// What marks Autoport's lines in the host's log, which other mods write to too.
pub const SOURCE: &str = "autoport: ";
/// Autoport's version, and the commit it was built from when the build gave it (`AUTOPORT_GIT`).
const VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT: Option<&str> = option_env!("AUTOPORT_GIT");

const README: &str = "\
Put car packs here: the archive as downloaded (zip, 7z, rar) or its extracted folder.
Start the game and Autoport loads them. What it found is in autoport.log, next to this folder.

Packs load in alphabetical order of their names and the first wins; remove a pack from this
folder to turn it off.
";

/// Lines for VISE's log, in order, each starting with [`SOURCE`].
pub type Lines = Vec<(LogLevel, String)>;

/// A local date and time, as the host's clock tells it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The fields of a [`Local`] after its year.
pub const LOCAL_FIELDS: usize = 5;

impl Local {
    /// From the host's fields: the year, then the month (from 1), day, hour, minute and second;
    /// `None` when one is out of range.
    #[must_use]
    pub fn from_fields(year: i64, rest: [i64; LOCAL_FIELDS]) -> Option<Self> {
        let [month, day, hour, minute, second] = rest.map(|v| u8::try_from(v).ok());
        Some(Self {
            year: u16::try_from(year).ok()?,
            month: month?,
            day: day?,
            hour: hour?,
            minute: minute?,
            second: second?,
        })
    }

    /// The host's local date and time now; `None` when its time zone cannot be found (rather than
    /// a UTC time that reads as local).
    #[must_use]
    pub fn now() -> Option<Self> {
        let zone = TimeZone::try_system().ok()?;
        let t = Timestamp::now().to_zoned_datetime(zone).datetime();
        Self::from_fields(
            t.year().into(),
            [t.month(), t.day(), t.hour(), t.minute(), t.second()].map(i64::from),
        )
    }
}

impl fmt::Display for Local {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

/// The run's clock: the host's ([`Started`]), or a test's. Its time since the start stamps each
/// row ([`log::Clock`]).
pub trait Clock: log::Clock {
    /// The local date and time the run started at, when the host can tell.
    fn local(&self) -> Option<Local>;
}

/// The host's clock: started now, with the local time the host read.
#[derive(Debug, Clone, Copy)]
pub struct Started {
    at: Instant,
    local: Option<Local>,
}

impl Started {
    #[must_use]
    pub fn now(local: Option<Local>) -> Self {
        Self {
            at: Instant::now(),
            local,
        }
    }

    /// [`Started::now`], as [`run`] and [`run_with`] take it.
    #[must_use]
    pub fn shared(local: Option<Local>) -> Arc<dyn Clock> {
        Arc::new(Self::now(local))
    }
}

impl log::Clock for Started {
    fn elapsed(&self) -> Duration {
        self.at.elapsed()
    }
}

impl Clock for Started {
    fn local(&self) -> Option<Local> {
        self.local
    }
}

/// What a launch did: its lines, and whether the package changed.
#[derive(Debug, Default)]
pub struct Done {
    pub lines: Lines,
    /// The package was written anew or removed: a VISE that already read `packages/` reads it
    /// again only when told (PengVIn's port: `vise:rescan`).
    pub changed: bool,
    /// The donor's engine sound of each add-on that loaded, for the host's hook
    /// (`autoport_core::sound`).
    pub sounds: Table,
}

impl Done {
    /// Adds the line of the engine sound hook (`autoport_core::sound`): what it did, or why it
    /// left the game alone, as a warning.
    pub fn sound(&mut self, hooked: Result<String, sound::Error>) {
        self.lines.push(match hooked {
            Ok(line) => (LogLevel::Info, format!("{SOURCE}{line}")),
            Err(e) => (LogLevel::Warn, format!("{SOURCE}engine sound: {e}")),
        });
    }
}

/// What the plugin knows about the process, for finding the game folder.
#[derive(Debug, Default, Clone)]
pub struct Process {
    /// The game folder, when the host gives it (`PengVIn`); else it is searched for.
    pub game: Option<PathBuf>,
    pub image: Option<PathBuf>,
    pub exe: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    /// The game's signature check turned off in memory at start (a line for the log), or why
    /// not; `None`: not tried. Game files rebuilt whole load only with it off.
    pub signature: Option<Result<String, signature::Error>>,
    /// The game's build, when the host gives it (VISE's early call).
    pub build: Option<String>,
}

/// Where a host keeps what a launch reads and writes.
#[derive(Debug, Clone)]
pub struct Layout {
    /// Autoport's data folder: `cars/`, `cache/`, the log, `cars-metadata.json`.
    pub data: PathBuf,
    pub packages: PathBuf,
    /// Warnings about where VISE reads (`ini.rs`), for the log.
    pub notes: Vec<String>,
    /// The folder of VISE's add-on list (`addon_list.rs`), when known.
    pub addon_list: Option<PathBuf>,
    pub vise: Vise,
}

/// Which VISE, and where its version is found.
#[derive(Debug, Clone)]
pub enum Vise {
    /// Windows: the runner folder, with `vise-bundle.json` and other car loaders' folders.
    Runner(PathBuf),
    /// `PengVIn`'s port: its `mod.toml` version, when read.
    Port(Option<String>),
}

impl Layout {
    /// The Windows layout: everything in the runner folder, `packages` where VISE's config files
    /// put it (`ini.rs`), the add-on list under `local` (`%LOCALAPPDATA%`).
    #[must_use]
    pub fn windows(runner: &Path, local: Option<PathBuf>) -> Self {
        let folders = crate::read::ini::Folders::read(runner);
        Self {
            data: runner.join(DATA_DIR),
            notes: folders.warnings(),
            packages: folders.packages,
            addon_list: local,
            vise: Vise::Runner(runner.to_path_buf()),
        }
    }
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

/// Does the Windows launch's work in `runner_dir`, timed by `clock`. Never panics on bad input;
/// problems become lines.
#[must_use]
pub fn run(runner_dir: &Path, process: &Process, clock: &Arc<dyn Clock>) -> Done {
    let layout = Layout::windows(runner_dir, env_path("LOCALAPPDATA"));
    run_with(&layout, process, &env_path, clock)
}

/// The level VISE's log takes for a row's.
fn host_level(level: Level) -> LogLevel {
    if level == Level::ERROR {
        LogLevel::Error
    } else if level == Level::WARN {
        LogLevel::Warn
    } else if level == Level::INFO {
        LogLevel::Info
    } else if level == Level::DEBUG {
        LogLevel::Debug
    } else {
        LogLevel::Trace
    }
}

/// The rows for the host's log, each marked with [`SOURCE`].
fn host_lines(rows: &[Row]) -> Lines {
    rows.iter()
        .map(|r| (host_level(r.level), format!("{SOURCE}{}", r.text)))
        .collect()
}

/// What the launch did, for [`Done`] and the log's header.
#[derive(Default)]
struct Launched {
    changed: bool,
    sounds: Table,
    /// VISE's version, once read.
    vise: Option<String>,
}

/// One launch in `layout`, with the environment `env`, timed by `clock`. Its rows are what this
/// thread's events say meanwhile ([`log::capture`]).
#[must_use]
pub fn run_with(
    layout: &Layout,
    process: &Process,
    env: &dyn Fn(&str) -> Option<PathBuf>,
    clock: &Arc<dyn Clock>,
) -> Done {
    let own: Arc<dyn Clock> = Arc::clone(clock);
    let stamps: Arc<dyn log::Clock> = own;
    let capture = log::capture(stamps);
    let Some(launched) = launch(layout, process, env) else {
        return Done {
            lines: host_lines(&capture.rows()),
            ..Done::default()
        };
    };
    let header = header(clock.as_ref(), layout, process, launched.vise.as_deref());
    write_log(&capture.rows(), &header, &layout.data);
    Done {
        lines: host_lines(&capture.rows()),
        changed: launched.changed,
        sounds: launched.sounds,
    }
}

/// The launch's work; `None` when the cars folder can't be made.
#[expect(
    clippy::disallowed_methods,
    reason = "the host: the cars folder, its README and the metadata file"
)]
fn launch(
    layout: &Layout,
    process: &Process,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<Launched> {
    let data = &layout.data;
    let cars = data.join("cars");
    if let Err(e) = fs::create_dir_all(&cars) {
        error!(scope = "cars", file = %cars.display(), "not made; {e}");
        return None;
    }
    fs::write(cars.join("README.txt"), README).ok();
    if let Err(e) = log::rotate(&Disk, data) {
        warn!(
            scope = "log",
            "{LOG_FILE} not kept as {}; {e}",
            log::OLD_FILE_NAME
        );
    }

    let mut launched = Launched::default();
    let supported = supported(layout, &mut launched.vise);

    let game = find_game(layout, process, env);
    let cache = data.join("cache");
    let mut s = session::open(&Disk, &cars, Cache(&cache), game.as_deref().ok());
    opened(&mut s, process);
    if let Ok(t) = &game {
        let mut lines = s.ranges_in_package(&Disk, t, Cache(&cache));
        // what vise-vfs does not take as ranges: archive entries rebuilt as loose files
        lines.extend(s.stage_ranges(&Disk, t, Cache(&cache)));
        for line in lines {
            info!("{line}");
        }
    }
    report(&s, game.is_err());
    if let Vise::Runner(runner) = &layout.vise {
        for w in crate::read::loaders::twice(runner, &s) {
            warn!(scope = "loaders", "{w}");
        }
    }
    if supported {
        launched.changed = write_package(&mut s, layout);
        list_addons(layout.addon_list.as_deref(), data, &s.addons());
        launched.sounds = s.sounds(&Disk);
    }
    if let Err(e) = fs::write(data.join(metadata::FILE), s.metadata()) {
        warn!(
            scope = "metadata",
            file = metadata::FILE,
            "not written; {e}"
        );
    }
    Some(launched)
}

/// The opened session's lines; then the game files rebuilt whole staged, or left out, by whether
/// `process` turned the game's signature check off (`Session::unsigned`).
fn opened(s: &mut Session, process: &Process) {
    for line in &s.log {
        info!("{line}");
    }
    let check = process
        .signature
        .clone()
        .unwrap_or(Err(signature::Error::NoImage));
    if let Some(line) = s.unsigned(&check) {
        if check.is_ok() {
            info!("{line}");
        } else {
            warn!("{line}");
        }
    }
}

/// `autoport.log`: `header`, then each row with its level and its time since the start
/// ([`Row::stamped`]).
#[expect(clippy::disallowed_methods, reason = "the host: the log file")]
fn write_log(rows: &[Row], header: &str, data: &Path) {
    let mut text = header.to_owned();
    for row in rows {
        writeln!(text, "{}", row.stamped()).ok();
    }
    if let Err(e) = fs::write(data.join(LOG_FILE), text) {
        warn!(scope = "log", file = LOG_FILE, "not written; {e}");
    }
}

/// The log's first line: when, which Autoport, which VISE and where, which game build.
fn header(clock: &dyn Clock, layout: &Layout, process: &Process, vise: Option<&str>) -> String {
    let when = clock
        .local()
        .map_or_else(|| "unknown time".to_owned(), |t| t.to_string());
    let git = GIT.map_or_else(String::new, |g| format!(" ({g})"));
    let vise = vise.unwrap_or("of unknown version");
    let host = match &layout.vise {
        Vise::Runner(r) => format!("runner {}", r.display()),
        Vise::Port(_) => "PengVIn's port".to_owned(),
    };
    let build = process.build.as_deref().unwrap_or("unknown");
    format!("Autoport {VERSION}{git} started {when}; VISE {vise} ({host}); game build {build}\n")
}

/// Whether this VISE is one Autoport writes for ([`package::MIN_VISE`] or later), its version
/// put in `version`; with the warnings about where it reads (`Layout::notes`) when it is.
fn supported(layout: &Layout, version: &mut Option<String>) -> bool {
    let ok = vise_supported(&layout.vise, version);
    if ok {
        for note in &layout.notes {
            warn!(scope = "vise", "{note}");
        }
    }
    ok
}

/// VISE's version is in the log's header; only its absence or age needs a row.
fn vise_supported(vise: &Vise, version: &mut Option<String>) -> bool {
    let runner_dir = match vise {
        Vise::Runner(r) => r,
        Vise::Port(given) => {
            let v = given.as_deref().unwrap_or("of unknown version");
            if package::vise_supported(v) == Some(false) {
                error!(scope = "vise", "{}", runner::Old(v));
                return false;
            }
            version.clone_from(given);
            return true;
        }
    };
    match runner::version(runner_dir) {
        Ok(found) => {
            if found.is_none() {
                info!(
                    scope = "vise",
                    "no vise-bundle.json: assuming this VISE is recent enough"
                );
            }
            *version = found;
            true
        }
        Err(e) => {
            error!(scope = "vise", "{e}");
            false
        }
    }
}

fn find_game(
    layout: &Layout,
    process: &Process,
    env: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<PathBuf, game_dir::NotFound> {
    let runner = match &layout.vise {
        Vise::Runner(r) => r.as_path(),
        Vise::Port(_) => layout.data.as_path(),
    };
    let game = match &process.game {
        Some(t) => Ok(t.clone()),
        None => game_dir::find(&game_dir::Hints {
            image: process.image.clone(),
            exe: process.exe.clone(),
            runner,
            env,
            cwd: process.cwd.clone(),
        }),
    };
    match &game {
        Ok(t) => info!(scope = "game", file = %t.display(), "found"),
        Err(e) => warn!(
            scope = "game",
            reason = "packs that need the game's files are left out",
            "{e}"
        ),
    }
    game
}

/// The session's report, and the packs left out for want of the game folder.
fn report(s: &Session, no_game: bool) {
    for line in filled_lines(&s.report()) {
        info!("{line}");
    }
    if !no_game {
        return;
    }
    // the game's archives are needed to serve ranges or rebuild their entries
    for at in s.ranges() {
        let c = s.component(at);
        let _pack = log::pack(&s.packs[at.pack].id).entered();
        let _car = log::car(c.format, &c.label).entered();
        warn!(
            reason = "they need the game's folder",
            "byte patches left out"
        );
    }
}

/// What VISE's package rows are about.
const PACKAGE: &str = "package";

/// Writes `<packages>/autoport/`, or removes it when nothing is staged. Whether it changed.
fn write_package(s: &mut Session, layout: &Layout) -> bool {
    let packages = &layout.packages;
    let dir = packages.join(package::ID);
    let written = {
        let _phase = log::phase(PACKAGE).entered();
        s.write_package(&Disk, packages)
    };
    if let Ok(Some((_, w))) = &written {
        for line in w.merged.iter().chain(&w.catalogues) {
            info!("{line}");
        }
        for l in &w.left_out {
            warn!("{l}");
        }
        for line in &w.refused {
            warn!("{line}");
        }
    }
    let _phase = log::phase(PACKAGE).entered();
    match written {
        Ok(None) => false,
        Ok(Some((_, w))) if w.disabled => {
            let off = packages.join(package::DISABLED).join(package::ID);
            let reason = format!(
                "{} exists; turn it on there to load the cars",
                off.display()
            );
            warn!(
                file = %dir.display(),
                reason = reason.as_str(),
                "turned off in VISE Manager, so not written"
            );
            false
        }
        Ok(Some((_, w))) if w.unchanged => {
            info!(file = %dir.display(), "unchanged");
            false
        }
        Ok(Some((files, w))) => {
            info!(file = %dir.display(), "{files} files{}", package::spread(w.packages));
            if w.copied > 0 {
                copied(layout, files, &w);
            }
            true
        }
        Err(e) => {
            error!(file = %dir.display(), "not written; {e}");
            false
        }
    }
}

/// The row of package files copied rather than hard-linked, of the `files` written.
fn copied(layout: &Layout, files: usize, w: &package::Written) {
    let reason = format!(
        "{}; {} MiB more disk used; keep {} and {} on the same drive to avoid it",
        w.link_error.as_deref().unwrap_or("unknown error"),
        w.copied_bytes >> MIB_SHIFT,
        layout.data.display(),
        layout.packages.display()
    );
    warn!(
        reason = reason.as_str(),
        "{} of {files} files copied, not hard-linked", w.copied
    );
}

/// Puts `added` in VISE's add-on list under `local`.
fn list_addons(local: Option<&Path>, data: &Path, added: &[addon_list::Addon]) {
    let _phase = log::phase(addon_list::SCOPE).entered();
    let Some(local) = local else {
        if !added.is_empty() {
            warn!(
                reason = "LOCALAPPDATA is not set",
                "no folder; add-ons are not put in it"
            );
        }
        return;
    };
    match addon_list::update(&Disk, addon_list::Folders { local, data }, added) {
        Ok(None) => {}
        Ok(Some(u)) => u.log(),
        Err(e) => warn!("{e}"),
    }
}

#[cfg(test)]
mod tests {
    #![expect(
        clippy::disallowed_methods,
        reason = "tests write their fixtures to the disk"
    )]
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A test's clock: a quarter of a second more at each look.
    struct Ticks(AtomicU64);

    impl log::Clock for Ticks {
        fn elapsed(&self) -> Duration {
            Duration::from_millis(self.0.fetch_add(1, Ordering::Relaxed) * 250)
        }
    }

    impl Clock for Ticks {
        fn local(&self) -> Option<Local> {
            Some(Local {
                year: 2026,
                month: 12,
                day: 31,
                hour: 9,
                minute: 5,
                second: 7,
            })
        }
    }

    /// The first launch's `autoport.log`, checked: the header, then each row in one layout.
    fn first_log(runner: &Path) -> String {
        let text = fs::read_to_string(runner.join("autoport").join(LOG_FILE)).unwrap();
        let log: Vec<&str> = text.lines().collect();
        assert!(log[0].starts_with("Autoport "), "{log:#?}");
        assert!(
            log[0].ends_with(&format!(
                " started 2026-12-31 09:05:07; VISE 1.2.6 (runner {}); game build unknown",
                runner.display()
            )),
            "{log:#?}"
        );
        // VISE's version only in the header; then each row in one layout.
        assert!(log[1].starts_with("[warn +0.00s] game: "), "{log:#?}");
        assert!(log[2].contains(" +0.25s] "), "{log:#?}");
        assert!(
            log.iter()
                .any(|l| l.starts_with("[info ") && l.contains("] package: ")),
            "{log:#?}"
        );
        assert!(
            !log[1..].iter().any(|l| l.contains("VISE 1.2.6")),
            "{log:#?}"
        );
        text
    }

    #[test]
    fn stages_a_stream_pack_into_the_runner() {
        let runner = std::env::temp_dir().join(format!("autoport-run-{}", std::process::id()));
        fs::remove_dir_all(&runner).ok();
        fs::create_dir_all(runner.join("plugins")).unwrap();
        fs::write(runner.join("plugins").join("vise_table_merge.dll"), b"MZ").unwrap();
        fs::write(
            runner.join("vise-bundle.json"),
            r#"{"version":"1.2.6","features":["packages"]}"#,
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
                let clock: Arc<dyn Clock> = Arc::new(Ticks(AtomicU64::new(0)));
                run_with(
                    &Layout::windows(runner, env("LOCALAPPDATA")),
                    process,
                    env,
                    &clock,
                )
            };

        let lines = run_with_env(&runner, &Process::default(), &none).lines;
        let text: Vec<&str> = lines.iter().map(|(_, l)| l.as_str()).collect();
        assert!(
            text.iter().any(|l| l.contains("not found; tried:")),
            "{text:#?}"
        );
        let pkg = runner.join("packages").join("autoport");
        assert!(pkg.join("vise.mod.json").is_file(), "{text:#?}");
        assert!(!runner.join("autoport").join("settings.json").exists());
        assert!(runner.join("autoport").join("cars-metadata.json").is_file());
        assert!(text.iter().all(|l| l.starts_with(SOURCE)), "{text:#?}");
        let first = first_log(&runner);
        // Nothing changed: the package is left as it is; the last log is kept as the old one.
        let again = run_with_env(&runner, &Process::default(), &none).lines;
        assert!(
            again.iter().any(|(_, l)| l.ends_with(": unchanged")),
            "{again:#?}"
        );
        let old = fs::read_to_string(runner.join("autoport").join(log::OLD_FILE_NAME)).unwrap();
        assert_eq!(old.lines().nth(1), first.lines().nth(1));

        // Taken out of the cars folder: the package goes away at the next launch.
        let celta = runner.join("autoport").join("cars").join("celta");
        fs::remove_dir_all(&celta).unwrap();
        let _lines = run_with_env(&runner, &Process::default(), &none);
        assert!(!pkg.exists());
        fs::create_dir_all(&stream).unwrap();
        fs::write(stream.join("akane.zft"), b"m").unwrap();

        // An older VISE: nothing written there.
        fs::write(
            runner.join("vise-bundle.json"),
            r#"{"version":"1.2.5","features":["packages"]}"#,
        )
        .unwrap();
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
