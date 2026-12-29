//! How the cost of each stage grows with its input. [`main`] fails when a stage costs more than
//! `n^MAX_EXPONENT`, or a function of the core does on its own. So a quadratic stage shows on the
//! change that adds it.
//!
//! The cost is the count of instructions that the callgrind of Valgrind sees: the same code costs
//! the same on every run, so there is no noise and no retry. Each path runs at each size in a
//! process of its own. The runs go side by side, one per core, the smallest sizes first. Only the
//! stages are counted and not the building of their input: callgrind writes a count each time a
//! stage ([`phase`](crate::path::phase)) ends. The steepest step between two sizes counts, so fixed
//! costs at the small sizes cannot hide growth at the large ones. Needs `valgrind` on the path
//! (Linux).

use std::fmt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::functions::{self, Report, Steep, exponent, to_f64};
use crate::path::Phased;
use crate::table::{Column, Table, widest};

/// The largest `k` in `cost ~ n^k` that a stage may show. n log n fits under it. n^1.5 and n^2 do
/// not.
const MAX_EXPONENT: f64 = 1.3;
/// A step this steep stops a path before its larger sizes. It is quadratic apart from fixed costs.
const STOP_EXPONENT: f64 = 1.8;
/// The name that callgrind gives the function each stage runs in ([`crate::path`]).
const PHASE_FN: &str = "bench_support::path::measured_phase";
/// How many lines of the stderr of a failed run an error quotes: the last ones, where the panic is.
const ERROR_LINES: usize = 5;
/// The argument that runs one path at one size in the process that callgrind watches.
const MEASURE: &str = "--measure";
/// Instructions are shown in millions.
const MILLION: f64 = 1_000_000.0;
/// The longest function name a row shows: a generic Rust path can run to hundreds of characters.
const FUNCTION_WIDTH: usize = 90;

/// Why a path has no count at a size.
#[derive(Debug, Clone)]
enum Failed {
    /// valgrind did not start, with the system's error.
    Start(String),
    /// The run failed: its exit status and the last lines of its stderr.
    Run {
        size: usize,
        status: String,
        stderr: String,
    },
    /// callgrind wrote no count for this stage.
    NoCount { size: usize, stage: &'static str },
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Start(e) => write!(f, "valgrind did not start ({e}); install valgrind"),
            Self::Run {
                size,
                status,
                stderr,
            } => write!(f, "at {size}: the run failed ({status}): {stderr}"),
            Self::NoCount { size, stage } => {
                write!(f, "at {size}: callgrind wrote no count for stage `{stage}`")
            }
        }
    }
}

/// Checks every path at every size. When callgrind runs it with `--measure` it runs one path at one
/// size. Names on the command line (`cargo bench --bench scaling -- cars`) check only those paths.
#[must_use]
pub fn main(paths: &[Phased], sizes: &[usize]) -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [_, MEASURE, name, size] => size
            .parse()
            .map_or(ExitCode::FAILURE, |size| measure(paths, name, size)),
        [program, ref rest @ ..] => {
            let names: Vec<&str> = rest
                .iter()
                .copied()
                .filter(|a| !a.starts_with('-'))
                .collect();
            let picked: Vec<&Phased> = paths
                .iter()
                .filter(|p| names.is_empty() || names.contains(&p.name))
                .collect();
            check(&picked, sizes, program)
        }
        [] => ExitCode::FAILURE,
    }
}

/// Runs `name` once at `size`: each of its stages is counted.
fn measure(paths: &[Phased], name: &str, size: usize) -> ExitCode {
    let Some(path) = paths.iter().find(|p| p.name == name) else {
        return ExitCode::FAILURE;
    };
    let mut work = (path.prepare)(size);
    match work() {
        Some(()) => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}

/// How the cost of a stage grew: the steepest step between two sizes, whether a step was so steep
/// that the larger sizes were left out, and the instructions at the largest size that ran.
#[derive(Debug, Clone, Copy, Default)]
struct Growth {
    steepest: f64,
    stopped: bool,
    last: f64,
}

/// Counts every path at every size, prints how each stage grew and fails if one grew faster than
/// [`MAX_EXPONENT`], or a function of the core did.
fn check(paths: &[&Phased], sizes: &[usize], program: &str) -> ExitCode {
    // In the order of their names, so a path is easy to find. Its stages stay in the order they run.
    let mut paths = paths.to_vec();
    paths.sort_by_key(|p| p.name);
    // Counted first: the header and the rows then print together, however long the runs last.
    let runs = counted(&paths, sizes, program);
    let limit = format!("{MAX_EXPONENT:.2}");
    let table = Table::new(&[
        Column::left("bench", widest(paths.iter().map(|p| p.name))),
        Column::left("stage", widest(paths.iter().flat_map(|p| p.phases))),
        Column::right("n^k", limit.len()),
        Column::right("max", limit.len()),
        Column::right("Minstr", "99999.9".len()),
        Column::left("result", "stopped".len()),
    ]);
    let mut failed = false;
    let mut steep = Vec::new();
    for (path, runs) in paths.iter().zip(&runs) {
        let growths = match growth(path, sizes, runs) {
            Ok(growths) => growths,
            Err(why) => {
                eprintln!("{}: {why}", path.name);
                return ExitCode::FAILURE;
            }
        };
        for (stage, g) in path.phases.iter().zip(growths) {
            let over = g.steepest > MAX_EXPONENT;
            failed |= over;
            let result = match (over, g.stopped) {
                (_, true) => "stopped",
                (true, false) => "FAIL",
                (false, false) => "ok",
            };
            table.row(&[
                path.name.to_owned(),
                (*stage).to_owned(),
                format!("{:.2}", g.steepest),
                limit.clone(),
                format!("{:.1}", g.last / MILLION),
                result.to_owned(),
            ]);
        }
        steep.extend(steep_functions(sizes, runs).into_iter().map(|s| (*path, s)));
    }
    print_functions(&steep);
    if failed || !steep.is_empty() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// An input size as the axis of a growth.
fn axis(size: usize) -> f64 {
    to_f64(u64::try_from(size).unwrap_or(u64::MAX))
}

/// The functions of the core whose own cost grew faster than [`MAX_EXPONENT`], over the sizes that
/// the path ran at.
fn steep_functions(sizes: &[usize], runs: &[Counts]) -> Vec<Steep> {
    let mut ran = Vec::new();
    let mut reports = Vec::new();
    for (&size, run) in sizes.iter().zip(runs) {
        let Some(Ok(r)) = run else { break };
        ran.push(axis(size));
        reports.push(r.clone());
    }
    functions::steep(&ran, &reports, MAX_EXPONENT)
}

/// Returns the start of a function name, at most [`FUNCTION_WIDTH`] characters.
fn cut(function: &str) -> String {
    function.chars().take(FUNCTION_WIDTH).collect()
}

/// The name of the stage of `path` that `s` grew in.
fn stage_of<'a>((path, s): &(&'a Phased, Steep)) -> &'a str {
    path.phases.get(s.phase).copied().unwrap_or_default()
}

/// Prints the functions whose own cost grew faster than the limit, if any: their path, their
/// stage, their name, growth and share of their stage at the largest size.
fn print_functions(steep: &[(&Phased, Steep)]) {
    if steep.is_empty() {
        return;
    }
    println!();
    let table = Table::new(&[
        Column::left("bench", widest(steep.iter().map(|(p, _)| p.name))),
        Column::left("stage", widest(steep.iter().map(stage_of))),
        Column::left(
            "function",
            widest(steep.iter().map(|(_, s)| cut(&s.function))),
        ),
        Column::right("n^k", "9.99".len()),
        Column::right("max", format!("{MAX_EXPONENT:.2}").len()),
        Column::right("share", "100.0%".len()),
        Column::left("result", "FAIL".len()),
    ]);
    for entry in steep {
        let (path, s) = entry;
        table.row(&[
            path.name.to_owned(),
            stage_of(entry).to_owned(),
            cut(&s.function),
            format!("{:.2}", s.exponent),
            format!("{MAX_EXPONENT:.2}"),
            format!("{:.1}%", s.share * 100.0),
            "FAIL".to_owned(),
        ]);
    }
}

/// What one run counted: one report per stage. `None` for a run that a steep step skipped.
type Counts = Option<Result<Vec<Report>, Failed>>;

/// The counts of every path at every size. Each core starts the next run (a path at a size) as soon
/// as it is free, the sizes of a path side by side. The smallest sizes go first: a path's largest
/// run starts last, and is skipped when a step that already finished is steeper than
/// [`STOP_EXPONENT`].
fn counted(paths: &[&Phased], sizes: &[usize], program: &str) -> Vec<Vec<Counts>> {
    let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let runs: Vec<(usize, usize)> = (0..sizes.len())
        .flat_map(|s| (0..paths.len()).map(move |p| (p, s)))
        .collect();
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<Vec<Counts>>> = Mutex::new(vec![vec![None; sizes.len()]; paths.len()]);
    std::thread::scope(|scope| {
        for _ in 0..cores.min(runs.len()) {
            scope.spawn(|| {
                while let Some(&(p, s)) = runs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let steep = {
                        let d = done.lock().unwrap_or_else(PoisonError::into_inner);
                        growth(paths[p], sizes, &d[p])
                            .is_ok_and(|g| g.iter().any(|g| g.steepest > STOP_EXPONENT))
                    };
                    if !steep {
                        let counts = instructions(program, paths[p], sizes[s]);
                        done.lock().unwrap_or_else(PoisonError::into_inner)[p][s] = Some(counts);
                    }
                }
            });
        }
    });
    done.into_inner().unwrap_or_else(PoisonError::into_inner)
}

/// How `path` grew over the runs that counted it, in the order of `sizes`, each stage apart. A run
/// that did not count (skipped, or not yet done) ends it: the path is marked stopped.
fn growth(path: &Phased, sizes: &[usize], runs: &[Counts]) -> Result<Vec<Growth>, Failed> {
    let mut growths = vec![Growth::default(); path.phases.len()];
    let mut before: Option<(f64, Vec<f64>)> = None;
    for (&size, run) in sizes.iter().zip(runs) {
        let Some(counts) = run else {
            for g in &mut growths {
                g.stopped = true;
            }
            break;
        };
        let reports = counts.as_ref().map_err(Clone::clone)?;
        let counts: Vec<f64> = reports.iter().map(|r| to_f64(r.total)).collect();
        let n = axis(size);
        if let Some((n0, y0)) = &before {
            for (g, (y0, y1)) in growths.iter_mut().zip(y0.iter().zip(&counts)) {
                g.steepest = g.steepest.max(exponent((*n0, *y0), (n, *y1)));
            }
        }
        for (g, c) in growths.iter_mut().zip(&counts) {
            g.last = *c;
        }
        before = Some((n, counts));
    }
    Ok(growths)
}

/// The instructions that `path` costs at `size` as callgrind counts them in a run of this program:
/// one count per stage, in the order they ran.
#[expect(
    clippy::disallowed_methods,
    reason = "runs the bench under valgrind and removes the reports it read"
)]
fn instructions(program: &str, path: &Phased, size: usize) -> Result<Vec<Report>, Failed> {
    let out = std::env::temp_dir().join(format!(
        "callgrind-{}-{size}-{}",
        path.name,
        std::process::id()
    ));
    // Each stage is a call of `measured_phase`: its count is written as it ends, to `<out>.1`,
    // `<out>.2` and on. `--dump-after` expects the exact name that callgrind gives the function.
    let run = Command::new("valgrind")
        .args(["--tool=callgrind", "--collect-atstart=no"])
        .arg(format!("--toggle-collect={PHASE_FN}"))
        .arg(format!("--dump-after={PHASE_FN}"))
        .arg(format!("--callgrind-out-file={}", out.display()))
        .args([program, MEASURE, path.name, size.to_string().as_str()])
        .output()
        .map_err(|e| Failed::Start(e.to_string()))?;
    let mut counts = Vec::new();
    for i in 1..=path.phases.len() {
        let report = PathBuf::from(format!("{}.{i}", out.display()));
        counts.push(functions::read(&report));
        std::fs::remove_file(&report).ok();
    }
    std::fs::remove_file(&out).ok();
    if !run.status.success() {
        let stderr = String::from_utf8_lossy(&run.stderr);
        let last: Vec<&str> = stderr.lines().rev().take(ERROR_LINES).collect();
        return Err(Failed::Run {
            size,
            status: run.status.to_string(),
            stderr: last.join(" | "),
        });
    }
    counts
        .into_iter()
        .zip(path.phases)
        .map(|(c, &stage)| c.ok_or(Failed::NoCount { size, stage }))
        .collect()
}
