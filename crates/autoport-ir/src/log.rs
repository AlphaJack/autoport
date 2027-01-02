//! What a start says: `tracing` events, and the one layout every host renders them in.
//!
//! # Conventions
//!
//! The core emits `tracing` events where a thing happens and returns no lines: `tracing` is a
//! facade, so the core stays sans-IO and a start with no subscriber says nothing. The hosts and the
//! tests install [`capture`], which turns each event into a [`Row`].
//!
//! Levels:
//! - `error`: a start, the package or a pack could not be done at all.
//! - `warn`: something the user asked for is left out, or needs their action.
//! - `info`: what was loaded, written or chosen.
//! - `debug`: detail for a bug report (not written by the hosts today).
//!
//! Fields, with these names only ([`PACK`], [`FORMAT`], [`CAR`], [`FILE`], [`REASON`], [`SCOPE`]):
//! - `pack`: the pack's id, its name in the cars folder.
//! - `format`: the FORMATS.md row of the pack's layout, from [`format_name`] (never the report's
//!   label).
//! - `car`: the car the row is about: a model's name when it is about one model, else the
//!   component's label.
//! - `file`: the file the row is about, as the pack or the game names it.
//! - `reason`: why something is left out or refused; rendered after `; `.
//! - `scope`: what a row of no pack is about (`package`, `game`, `tables`, `vise`, ...).
//!
//! Spans carry the fields a run of events shares, so no event repeats them: [`pack`] (`pack`),
//! [`car`] (`format`, `car`) and [`phase`] (`scope`). An event's own fields win over its spans'.
//!
//! A row is `<pack> [<format>] <car>: [<file>: ]<message>[; <reason>]`, the parts with no value left
//! out, or `<scope>: [<file>: ]<message>[; <reason>]` with no pack. The hosts stamp it as
//! `[<level> +<secs>s] <row>` in `autoport.log` ([`Row::stamped`]), and send it to their own log
//! after `autoport: `. Many rows of one kind in a pack are one event whose message ends with
//! `crate::text::short_list`'s "and N more".

use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::subscriber::DefaultGuard;
use tracing::{Event, Level, Span, Subscriber};
use tracing_subscriber::Registry;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt as _};
use tracing_subscriber::registry::LookupSpan;

use crate::error::FileError;
use crate::files::{Host, Op};
use crate::ir::Format;

/// The log of the last start, in the host's data folder.
pub const FILE_NAME: &str = "autoport.log";
/// The log of the start before it ([`rotate`]), as ViceHook names its own.
pub const OLD_FILE_NAME: &str = "autoport.old.log";

/// The field of the pack's id.
pub const PACK: &str = "pack";
/// The field of the pack's layout, its FORMATS.md row ([`format_name`]).
pub const FORMAT: &str = "format";
/// The field of the car a row is about.
pub const CAR: &str = "car";
/// The field of the file a row is about.
pub const FILE: &str = "file";
/// The field of why something is left out.
pub const REASON: &str = "reason";
/// The field of what a row of no pack is about.
pub const SCOPE: &str = "scope";
/// The field `tracing` gives an event's message.
const MESSAGE: &str = "message";

/// The span of one pack's rows.
#[must_use]
pub fn pack(id: &str) -> Span {
    tracing::info_span!("pack", pack = id)
}

/// The span of one car's rows, inside its pack's.
#[must_use]
pub fn car(format: Format, car: &str) -> Span {
    tracing::info_span!("car", format = format_name(format), car = car)
}

/// The span of a step of the start whose rows are about no one pack.
#[must_use]
pub fn phase(scope: &'static str) -> Span {
    tracing::info_span!("phase", scope = scope)
}

/// The name of `format`'s row in FORMATS.md, before its files in parentheses.
#[must_use]
pub const fn format_name(format: Format) -> &'static str {
    match format {
        Format::RangeDat => "Kagasaki byte ranges",
        Format::AutoPak => "AUTOPAK1",
        Format::PatchesTxt => "Patch list",
        Format::S21 => "s21carloader",
        Format::S21Shared => "s21 shared lists",
        Format::S21Grafts => "s21 shared grafts",
        Format::ViseStream | Format::LooseModels | Format::ViseTextures | Format::VisePackage => {
            "VISE package"
        }
        Format::CzftReplace | Format::CzftAddon => "Czft",
        Format::Vicerpf => "vicerpf",
        Format::VehicleForge => "Vehicle Forge project",
        Format::Recipe => "Valoria recipe",
        Format::BikePack => "Bikepack",
        Format::S21Dll => "s21 DLL",
        Format::XorDelta => "XOR delta",
        Format::BeforeAfter => "Before/after blocks",
        Format::BuildRecipe => "Multivia recipe",
        Format::OpenSixLite => "OpenSix Lite",
        Format::OpenSixFix => "OpenSix Lite car fix",
        Format::OasisAddon => "OASIS",
        Format::OasisProject => "OASIS project",
        Format::OasisIndependent => "OASIS independent install",
        Format::VmPatch => "VI-VehicleMods car patch",
        Format::CarRecipe => "Car recipe",
        Format::OpenSixVehicle => "OpenSix package",
        Format::Lncar => "LNcarLoader",
        Format::MountedFiles => "ViceHook package",
        Format::LoaderExt => "mod-loader-ext",
        Format::Showroom => "CarsVIMod showroom car",
    }
}

/// The level as `autoport.log` writes it.
#[must_use]
pub fn level_name(level: Level) -> &'static str {
    if level == Level::ERROR {
        "error"
    } else if level == Level::WARN {
        "warn"
    } else if level == Level::INFO {
        "info"
    } else if level == Level::DEBUG {
        "debug"
    } else {
        "trace"
    }
}

/// The time since the start, for each row.
pub trait Clock: Send + Sync {
    fn elapsed(&self) -> Duration;
}

/// A clock that stays at the start: tests and snapshots, whose rows must not change.
#[derive(Debug, Clone, Copy, Default)]
pub struct Still;

impl Clock for Still {
    fn elapsed(&self) -> Duration {
        Duration::ZERO
    }
}

/// The fields of a span or an event, as rows use them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Fields {
    pub pack: Option<String>,
    pub format: Option<String>,
    pub car: Option<String>,
    pub file: Option<String>,
    pub reason: Option<String>,
    pub scope: Option<String>,
    pub message: Option<String>,
    /// Fields of other names, written after the row as ` <name>=<value>`.
    pub other: Vec<(&'static str, String)>,
}

impl Fields {
    fn set(&mut self, name: &'static str, value: String) {
        let slot = match name {
            PACK => &mut self.pack,
            FORMAT => &mut self.format,
            CAR => &mut self.car,
            FILE => &mut self.file,
            REASON => &mut self.reason,
            SCOPE => &mut self.scope,
            MESSAGE => &mut self.message,
            _ => {
                self.other.push((name, value));
                return;
            }
        };
        *slot = Some(value);
    }

    /// `inner`'s fields over these: an event's over its spans', a car's over its pack's.
    fn cover(&mut self, inner: &Self) {
        let pairs = [
            (&mut self.pack, &inner.pack),
            (&mut self.format, &inner.format),
            (&mut self.car, &inner.car),
            (&mut self.file, &inner.file),
            (&mut self.reason, &inner.reason),
            (&mut self.scope, &inner.scope),
            (&mut self.message, &inner.message),
        ];
        for (mine, theirs) in pairs {
            if theirs.is_some() {
                mine.clone_from(theirs);
            }
        }
        self.other.extend(inner.other.iter().cloned());
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.set(field.name(), value.to_owned());
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        self.set(field.name(), format!("{value:?}"));
    }
}

/// The row's layout (see the module's documentation).
impl fmt::Display for Fields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.pack, &self.scope) {
            (Some(pack), _) => {
                f.write_str(pack)?;
                if let Some(format) = &self.format {
                    write!(f, " [{format}]")?;
                }
                if let Some(car) = &self.car {
                    write!(f, " {car}")?;
                }
                f.write_str(": ")?;
            }
            (None, Some(scope)) => write!(f, "{scope}: ")?,
            (None, None) => {}
        }
        if let Some(file) = &self.file {
            write!(f, "{file}: ")?;
        }
        f.write_str(self.message.as_deref().unwrap_or_default())?;
        if let Some(reason) = &self.reason {
            write!(f, "; {reason}")?;
        }
        for (name, value) in &self.other {
            write!(f, " {name}={value}")?;
        }
        Ok(())
    }
}

/// One event, rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub level: Level,
    /// The time since the start.
    pub at: Duration,
    /// `<pack> [<format>] <car>: <message>`, or `<scope>: <message>`.
    pub text: String,
}

impl Row {
    /// The row as `autoport.log` writes it: `[<level> +<secs>s] <text>`.
    #[must_use]
    pub fn stamped(&self) -> String {
        format!(
            "[{} +{:.2}s] {}",
            level_name(self.level),
            self.at.as_secs_f64(),
            self.text
        )
    }
}

/// The rows a [`Capture`] collects, which its layer adds to.
type Collected = Arc<Mutex<Vec<Row>>>;

fn lock(rows: &Collected) -> MutexGuard<'_, Vec<Row>> {
    rows.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The layer that makes each event a [`Row`].
struct Rows {
    rows: Collected,
    clock: Arc<dyn Clock>,
}

impl<S> Layer<S> for Rows
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        attrs.record(&mut fields);
        if let Some(span) = ctx.span(id) {
            span.extensions_mut().insert(fields);
        }
    }

    fn on_record(&self, id: &Id, values: &Record<'_>, ctx: Context<'_, S>) {
        if let Some(span) = ctx.span(id) {
            let mut extensions = span.extensions_mut();
            if let Some(fields) = extensions.get_mut::<Fields>() {
                values.record(fields);
            }
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let mut fields = Fields::default();
        if let Some(scope) = ctx.event_scope(event) {
            for span in scope.from_root() {
                let extensions = span.extensions();
                if let Some(outer) = extensions.get::<Fields>() {
                    fields.cover(outer);
                }
            }
        }
        let mut own = Fields::default();
        event.record(&mut own);
        fields.cover(&own);
        let row = Row {
            level: *Event::metadata(event).level(),
            at: self.clock.elapsed(),
            text: fields.to_string(),
        };
        lock(&self.rows).push(row);
    }
}

/// The rows of this thread's events while it lives, timed by the clock it was made with.
pub struct Capture {
    rows: Collected,
    _guard: DefaultGuard,
}

/// Collects this thread's events as [`Row`]s until the [`Capture`] is dropped.
#[must_use]
pub fn capture(clock: Arc<dyn Clock>) -> Capture {
    let rows = Collected::default();
    let layer = Rows {
        rows: Arc::clone(&rows),
        clock,
    };
    let guard = tracing::subscriber::set_default(Registry::default().with(layer));
    Capture {
        rows,
        _guard: guard,
    }
}

impl fmt::Debug for Capture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Capture({} rows)", lock(&self.rows).len())
    }
}

impl Capture {
    /// The rows so far.
    #[must_use]
    pub fn rows(&self) -> Vec<Row> {
        lock(&self.rows).clone()
    }
}

/// Keeps the last start's log as [`OLD_FILE_NAME`] in `data`, over an older one, before a start
/// writes its own: a run that crashed the game keeps its log.
///
/// # Errors
/// The host can't remove the older one or rename the last.
pub fn rotate(host: &dyn Host, data: &Path) -> Result<(), FileError> {
    let (last, old) = (data.join(FILE_NAME), data.join(OLD_FILE_NAME));
    if !host.exists(&last) {
        return Ok(());
    }
    let ops = vec![
        Op::Remove(old.clone()),
        Op::Rename {
            from: last.clone(),
            to: old,
        },
    ];
    crate::files::apply(host, &last, ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{Files as _, Memory};

    fn rows(f: impl FnOnce()) -> Vec<String> {
        let rows = capture(Arc::new(Still));
        f();
        rows.rows().iter().map(Row::stamped).collect()
    }

    #[test]
    fn a_row_takes_its_pack_format_and_car_from_its_spans() {
        let got = rows(|| {
            let _pack = pack("celta").entered();
            tracing::info!("read");
            let _car = car(Format::CzftAddon, "akane").entered();
            tracing::warn!(file = "akane.ytd", reason = "no room", "left out");
        });
        assert_eq!(
            got,
            [
                "[info +0.00s] celta: read",
                "[warn +0.00s] celta [Czft] akane: akane.ytd: left out; no room",
            ]
        );
    }

    #[test]
    fn a_row_of_no_pack_names_its_scope() {
        let got = rows(|| {
            let _phase = phase("package").entered();
            tracing::info!("12 files");
            tracing::error!(scope = "game", "not found");
            tracing::info!(pack = "celta", "an event's own pack wins");
        });
        assert_eq!(
            got,
            [
                "[info +0.00s] package: 12 files",
                "[error +0.00s] game: not found",
                "[info +0.00s] celta: an event's own pack wins",
            ]
        );
    }

    #[test]
    fn only_the_events_while_capturing_are_rows() {
        tracing::info!(scope = "package", "unseen");
        let got = rows(|| tracing::info!(scope = "package", "seen"));
        assert_eq!(got, ["[info +0.00s] package: seen"]);
    }

    /// Each format's name starts a row of FORMATS.md's table.
    #[test]
    fn format_names_are_rows_of_formats_md() {
        let table = include_str!("../../../FORMATS.md");
        let all = [
            Format::RangeDat,
            Format::AutoPak,
            Format::PatchesTxt,
            Format::S21,
            Format::S21Shared,
            Format::S21Grafts,
            Format::ViseStream,
            Format::CzftReplace,
            Format::Vicerpf,
            Format::VehicleForge,
            Format::Recipe,
            Format::BikePack,
            Format::S21Dll,
            Format::XorDelta,
            Format::BeforeAfter,
            Format::BuildRecipe,
            Format::OpenSixLite,
            Format::OpenSixFix,
            Format::OasisAddon,
            Format::OasisProject,
            Format::OasisIndependent,
            Format::VmPatch,
            Format::CarRecipe,
            Format::OpenSixVehicle,
            Format::Lncar,
            Format::MountedFiles,
            Format::LoaderExt,
            Format::Showroom,
            Format::VisePackage,
        ];
        for f in all {
            let row = format!("| [{} (", format_name(f));
            assert!(table.contains(&row), "{row}");
        }
    }

    #[test]
    fn the_last_log_is_kept_as_the_old_one() {
        let host = Memory::new();
        let data = Path::new("data");
        rotate(&host, data).unwrap();
        assert!(!host.exists(&data.join(OLD_FILE_NAME)));
        host.put(&data.join(FILE_NAME), "first");
        rotate(&host, data).unwrap();
        host.put(&data.join(FILE_NAME), "second");
        rotate(&host, data).unwrap();
        assert!(!host.exists(&data.join(FILE_NAME)));
        assert_eq!(
            host.read_string(&data.join(OLD_FILE_NAME)).unwrap(),
            "second"
        );
    }
}
