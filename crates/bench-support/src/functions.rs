//! The cost of each function in a callgrind report.
//!
//! And the functions whose own cost grows faster than their input allows. A stage adds up every function, so a function that grows as n^2 hides
//! there until it outweighs the linear work around it. Its own cost shows the growth at once,
//! whatever its share.

use std::collections::BTreeMap;
use std::path::Path;

/// The crates whose functions are judged. The standard library and libc are not: their algorithms
/// are known, and their counts jump at sizes where a copy or an allocation changes strategy. A
/// quadratic call of them still shows in the stage.
const OWN: [&str; 2] = ["autoport_core::", "bench_support::"];

/// The smallest share of its stage, at the largest size, that a function must have to be judged. A
/// function of a few hundred instructions can jump between sizes for reasons that do not grow with
/// the input.
const FLOOR: f64 = 0.005;

/// Does `function` belong to one of [`OWN`]? A trait method of one of their types looks like
/// `<autoport_core::...>`.
fn own(function: &str) -> bool {
    let name = function.strip_prefix('<').unwrap_or(function);
    OWN.iter().any(|c| name.starts_with(c))
}

/// What one report counted: the instructions of the stage, and of each function in it. A function
/// counts its own instructions and not those of the functions it calls.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub total: u64,
    pub functions: BTreeMap<String, u64>,
}

/// A function whose own cost grew faster than the limit: its stage by index, its name, its steepest
/// step and its share of the stage at the largest size.
#[derive(Debug, Clone)]
pub struct Steep {
    pub phase: usize,
    pub function: String,
    pub exponent: f64,
    pub share: f64,
}

/// Reads the report at `path`: its total, and each function's own count. `None` when there is no
/// report or it has no total.
#[must_use]
#[expect(
    clippy::disallowed_methods,
    reason = "reads the report that callgrind wrote"
)]
pub fn read(path: &Path) -> Option<Report> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(Report {
        total: totals(&text)?,
        functions: own_costs(&text),
    })
}

/// Each function's own count in a callgrind report. `fn=` starts the lines of a function and `cfn=`
/// names the one it calls: both may give a name to an id, `fn=(7) name`, which later lines use
/// alone, `fn=(7)`. A line of cost is a position and then the count. The line after `calls=` is the
/// cost of that call, the callee's, and is left out.
fn own_costs(text: &str) -> BTreeMap<String, u64> {
    let mut names = BTreeMap::new();
    let mut costs = BTreeMap::new();
    let mut current: Option<String> = None;
    let mut callee_next = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("fn=") {
            current = Some(named(&mut names, rest));
        } else if let Some(rest) = line.strip_prefix("cfn=") {
            named(&mut names, rest);
        } else if line.starts_with("calls=") {
            callee_next = true;
        } else if line.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '*')) {
            let count = line
                .split_whitespace()
                .nth(1)
                .and_then(|c| c.parse::<u64>().ok());
            if std::mem::take(&mut callee_next) {
                continue;
            }
            if let (Some(f), Some(count)) = (&current, count) {
                *costs.entry(f.clone()).or_insert(0) += count;
            }
        }
    }
    costs
}

/// The name of `(id) name` or `(id)`: a name given here is kept for its id.
fn named(names: &mut BTreeMap<String, String>, compressed: &str) -> String {
    let Some((id, rest)) = compressed.strip_prefix('(').and_then(|r| r.split_once(')')) else {
        return compressed.to_owned();
    };
    let rest = rest.trim();
    if !rest.is_empty() {
        names.insert(id.to_owned(), rest.to_owned());
    }
    names
        .get(id)
        .cloned()
        .unwrap_or_else(|| compressed.to_owned())
}

/// The `totals:` line of a callgrind report: the instructions of every counted call.
fn totals(report: &str) -> Option<u64> {
    report
        .lines()
        .find_map(|l| l.strip_prefix("totals:"))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}

/// `k` in `y ~ x^k` between two points `(x, y)`, in order.
#[must_use]
pub fn exponent([(x0, y0), (x1, y1)]: [(f64, f64); 2]) -> f64 {
    (y1 / y0).log(x1 / x0)
}

/// The functions whose own cost grew faster than `limit` between two sizes in a row.
///
/// `sizes` holds
/// the input size of each run and `reports` its reports, one per stage. Only a function with
/// `FLOOR` of its stage at the largest size is judged, and only between sizes where it ran at all.
#[must_use]
pub fn steep(sizes: &[f64], reports: &[Vec<Report>], limit: f64) -> Vec<Steep> {
    let Some(last) = reports.last() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (phase, at_last) in last.iter().enumerate() {
        for (name, &count) in &at_last.functions {
            let share = to_f64(count) / to_f64(at_last.total.max(1));
            if share < FLOOR || !own(name) {
                continue;
            }
            let counts: Vec<f64> = reports
                .iter()
                .map(|r| {
                    to_f64(
                        r.get(phase)
                            .and_then(|p| p.functions.get(name))
                            .copied()
                            .unwrap_or(0),
                    )
                })
                .collect();
            let steepest = sizes
                .windows(2)
                .zip(counts.windows(2))
                .filter(|(_, c)| c[0] > 0.0 && c[1] > 0.0)
                .map(|(s, c)| exponent([(s[0], c[0]), (s[1], c[1])]))
                .fold(0.0, f64::max);
            if steepest > limit {
                out.push(Steep {
                    phase,
                    function: name.clone(),
                    exponent: steepest,
                    share,
                });
            }
        }
    }
    out
}

/// A count as a float: the counts here are far below 2^52.
#[expect(
    clippy::cast_precision_loss,
    reason = "counts here are far below 2^52, where f64 is exact"
)]
#[must_use]
pub const fn to_f64(count: u64) -> f64 {
    count as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report with names given once and used by id, a call whose cost is the callee's, and
    /// positions written relative to the line before.
    #[test]
    fn a_report_gives_each_function_its_own_count() {
        let text = "fn=(1) autoport_core::outer\n10 5\ncfn=(2) autoport_core::inner\ncalls=1 0\n11 100\n+1 3\n\nfn=(2)\n0 100\nfn=(1)\n-2 2\n";
        let costs = own_costs(text);
        assert_eq!(costs.get("autoport_core::outer"), Some(&10), "{costs:?}");
        assert_eq!(costs.get("autoport_core::inner"), Some(&100), "{costs:?}");
    }

    /// Reports at size `n`: a linear function and a quadratic one with `square` of the stage's cost
    /// per n^2.
    fn reports(n: u64, square: u64) -> Vec<Report> {
        let functions = [
            ("autoport_core::linear".to_owned(), 1000 * n),
            ("autoport_core::square".to_owned(), square * n * n),
        ];
        vec![Report {
            total: 1000 * n + square * n * n,
            functions: functions.into_iter().collect(),
        }]
    }

    /// A function that grows as n^2 shows at once, at a share of a few percent: the linear rest does
    /// not hide it.
    #[test]
    fn a_quadratic_function_shows_at_any_share() {
        let found = steep(&[16.0, 64.0], &[reports(16, 1), reports(64, 1)], 1.3);
        let names: Vec<&str> = found.iter().map(|s| s.function.as_str()).collect();
        assert_eq!(names, ["autoport_core::square"], "{found:?}");
        assert!(found[0].share < 0.1 && (found[0].exponent - 2.0).abs() < 1e-9);
    }

    /// A function of the standard library or libc is not judged: its count jumps where a copy
    /// changes strategy.
    #[test]
    fn a_function_of_another_crate_is_not_judged() {
        let names = [
            "__memcpy_avx_unaligned_erms",
            "<autoport_core::model::Pack as core::clone::Clone>::clone",
        ];
        let at = |n: u64| {
            vec![Report {
                total: n * n,
                functions: names.iter().map(|f| ((*f).to_owned(), n * n / 2)).collect(),
            }]
        };
        let found: Vec<String> = steep(&[16.0, 64.0], &[at(16), at(64)], 1.3)
            .into_iter()
            .map(|s| s.function)
            .collect();
        assert_eq!(found, [names[1]]);
    }

    /// A function below the floor of its stage is not judged: it is too small to grow for a reason.
    #[test]
    fn a_function_below_the_floor_is_not_judged() {
        let tiny = |n: u64| {
            let mut r = reports(n, 1);
            r[0].total = 100_000_000 * n;
            r
        };
        assert!(steep(&[16.0, 64.0], &[tiny(16), tiny(64)], 1.3).is_empty());
    }

    #[test]
    fn the_exponent_of_linear_and_quadratic_growth() {
        assert!((exponent([(10.0, 50.0), (100.0, 500.0)]) - 1.0).abs() < 1e-9);
        assert!((exponent([(10.0, 50.0), (100.0, 5000.0)]) - 2.0).abs() < 1e-9);
    }
}
