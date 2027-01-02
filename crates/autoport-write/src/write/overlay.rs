//! Whole game files several packs change by ranges, built once with every pack's ranges.
//!
//! vise-vfs's loose mount (`overrides/<path>`) takes one whole file per path, so two packs that
//! change the same game file by ranges (two sound packs and the shared audio metadata
//! `game_common.dat581.rel`) would each write it whole, and only one would load. A rebuild notes
//! the ranges its file changes against the stock one ([`note`]); the package then gets one file:
//! the stock bytes with every pack's ranges laid over in priority order, the higher priority pack's
//! winning where two overlap ([`merge`]), as when a host serves the ranges.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::write::package::OVERRIDES;
use autoport_ir::error::FileError;
use autoport_ir::files;
use autoport_ir::files::{Files, Host};
use autoport_ir::ir::{Asset, Car};
use autoport_ir::text::HEX;
use autoport_ir::vise::Staged;

/// The cache folder merged files are written to.
pub const MERGED: &str = "merged";
/// The folder of a rebuild (beside `overrides/`) holding each file's changed ranges, by its path.
pub const NOTES: &str = ".ranges";

/// A rebuilt file's bytes against the stock file's.
#[derive(Debug, Clone, Copy)]
pub struct Change<'a> {
    pub stock: &'a [u8],
    pub new: &'a [u8],
}

/// The runs of bytes where the new file differs from the stock one; `None` when their sizes
/// differ.
#[must_use]
pub fn changed(change: Change<'_>) -> Option<Vec<Range<usize>>> {
    let Change { stock, new } = change;
    if stock.len() != new.len() {
        return None;
    }
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, _) in stock
        .iter()
        .zip(new)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
    {
        match out.last_mut() {
            Some(r) if r.end == i => r.end = i + 1,
            _ => out.push(i..i + 1),
        }
    }
    Some(out)
}

/// Writes the ranges `change` makes for the rebuilt file `rel` (its path under `overrides/`) of
/// the rebuild in `out`; nothing when the sizes differ (that file can only load whole).
///
/// # Errors
/// A disk error.
pub fn note(host: &dyn Host, out: &Path, rel: &str, change: Change<'_>) -> Result<(), FileError> {
    let Some(ranges) = changed(change) else {
        return Ok(());
    };
    let path = out.join(NOTES).join(rel);
    let text = ranges.iter().fold(String::new(), |mut t, r| {
        writeln!(t, "{:x} {:x}", r.start, r.len()).ok();
        t
    });
    files::write(host, &path, text)
}

/// The ranges noted for the rebuilt file `file`, staged as `name` (`overrides/<path>`): in the
/// notes of its rebuild, the folder `name`'s depth above it.
fn noted(fs: &dyn Files, file: &Path, name: &str) -> Option<Vec<Range<usize>>> {
    let built = name.split('/').try_fold(file, |dir, _| dir.parent())?;
    // the notes are by the path under `overrides/`
    let path = name
        .split('/')
        .skip(1)
        .fold(built.join(NOTES), |p, part| p.join(part));
    let text = fs.read_string(&path).ok()?;
    text.lines()
        .map(|l| {
            let (at, len) = l.split_once(' ')?;
            let at = usize::from_str_radix(at, HEX).ok()?;
            let len = usize::from_str_radix(len, HEX).ok()?;
            Some(at..at.checked_add(len)?)
        })
        .collect()
}

/// One pack's rebuilt copy of a shared file.
struct Writer {
    name: String,
    /// The pack, whose package the merged file goes in when it is the only one.
    pack: String,
    file: PathBuf,
    ranges: Option<Vec<Range<usize>>>,
}

/// Merges each `overrides/` file more than one kept component rebuilt; lines for the log.
///
/// `cars` are the kept components' cars with the files the package stages
/// (`autoport_core::plan::assets::cars`), highest priority first; their rebuilt files are their
/// assets staged under `overrides/`. One with all their ranges is written under `dir`: it replaces
/// the file of `files` (their [`crate::write::package::stage`]) when they are of one pack, and is
/// staged in the shared package when they are of several, which loads before the packs' packages,
/// the first pack's keeping its own file. The log names the packs and any overlap; when a pack's file
/// has no noted ranges (its size changed), only the higher priority pack's loads.
pub fn merge(host: &dyn Host, cars: &[Car], files: &mut Vec<Staged>, dir: &Path) -> Vec<String> {
    let mut by_rel: BTreeMap<String, Vec<Writer>> = BTreeMap::new();
    for car in cars {
        for n in &car.assets {
            let Asset::File {
                path, offset: 0, ..
            } = &n.asset
            else {
                continue;
            };
            if n.name.split('/').next() != Some(OVERRIDES) {
                continue;
            }
            let writers = by_rel.entry(n.name.clone()).or_default();
            // the cars of one component share its files
            if writers.iter().any(|w| w.file == *path) {
                continue;
            }
            writers.push(Writer {
                name: car.from.name(),
                pack: car.from.pack.clone(),
                file: path.clone(),
                ranges: noted(host, path, &n.name),
            });
        }
    }
    let mut log = Vec::new();
    for (rel, writers) in by_rel.into_iter().filter(|(_, w)| w.len() > 1) {
        let names: Vec<&str> = writers.iter().map(|w| w.name.as_str()).collect();
        let names = names.join(", ");
        match laid(host, &writers) {
            Ok((bytes, overlaps)) => {
                let path = dir.join(&rel);
                // the same bytes keep their file (and time): the package stays unchanged
                let same = host.read(&path).is_ok_and(|b| b == bytes);
                let written = if same {
                    Ok(())
                } else {
                    files::write(host, &path, bytes).map_err(|e| e.source)
                };
                if let Err(e) = written {
                    log.push(format!(
                        "{rel}: changed by {names}; not merged ({e}), so only the first loads"
                    ));
                    continue;
                }
                let one = writers.iter().all(|w| w.pack == writers[0].pack);
                if one && let Some(s) = files.iter_mut().find(|s| s.rel == rel) {
                    s.src = path;
                } else {
                    files.push(Staged {
                        src: path,
                        rel: rel.clone(),
                        pack: None,
                    });
                }
                log.push(format!("{rel}: changed by {names}; their ranges merged"));
                log.extend(overlaps.into_iter().map(|(at, high, low)| {
                    format!("{rel}: {high} and {low} both change 0x{at:x}: {high}'s kept")
                }));
            }
            Err(why) => log.push(format!(
                "{rel}: changed by {names}; {why}, so only the first loads"
            )),
        }
    }
    log
}

/// An overlap: where, the pack kept, the pack laid under it.
type Overlap = (usize, String, String);

#[derive(Debug)]
enum Unmerged {
    Read(std::io::Error),
    /// This pack's file has no noted ranges: its size changes.
    NoRanges(String),
    /// This pack's file is not the size of the others.
    Size(String),
    /// This pack's noted ranges pass its file's end.
    PastEnd(String),
}

impl std::fmt::Display for Unmerged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read(e) => write!(f, "{e}"),
            Self::NoRanges(w) => write!(f, "{w}'s file has no noted ranges (it changes size)"),
            Self::Size(w) => write!(f, "{w}'s file is another size"),
            Self::PastEnd(w) => write!(f, "{w}'s noted ranges pass its file's end"),
        }
    }
}

/// Byte ranges and who changed them, in the order they were added.
///
/// Each byte is kept as a segment labelled with the first range that covered it, so the first range
/// overlapping a query is found among the segments it overlaps, not by scanning every range.
#[derive(Debug, Default)]
pub(crate) struct Owners<'a> {
    /// Disjoint segments by start.
    segments: BTreeMap<usize, Segment<'a>>,
    added: usize,
}

#[derive(Debug)]
struct Segment<'a> {
    end: usize,
    /// When its range was added.
    order: usize,
    range: Range<usize>,
    name: &'a str,
}

impl<'a> Owners<'a> {
    /// Adds `r`, changed by `name`: the bytes no earlier range covers become its segments.
    pub(crate) fn add(&mut self, r: Range<usize>, name: &'a str) {
        let order = self.added;
        self.added += 1;
        let mut at = r.start;
        if let Some((_, s)) = self.segments.range(..=at).next_back() {
            at = at.max(s.end);
        }
        let covered: Vec<(usize, usize)> = self
            .segments
            .range(at..r.end)
            .map(|(&start, s)| (start, s.end))
            .collect();
        let mut gaps = Vec::new();
        for (start, end) in covered {
            if start > at {
                gaps.push(at..start);
            }
            at = at.max(end);
        }
        if at < r.end {
            gaps.push(at..r.end);
        }
        for g in gaps {
            self.segments.insert(
                g.start,
                Segment {
                    end: g.end,
                    order,
                    range: r.clone(),
                    name,
                },
            );
        }
    }

    /// The first added range overlapping `r`, and who changed it.
    pub(crate) fn first(&self, r: &Range<usize>) -> Option<(&Range<usize>, &'a str)> {
        let before = self
            .segments
            .range(..r.start)
            .next_back()
            .filter(|(_, s)| s.end > r.start);
        before
            .into_iter()
            .chain(self.segments.range(r.start..r.end))
            .map(|(_, s)| s)
            .min_by_key(|s| s.order)
            .map(|s| (&s.range, s.name))
    }
}

/// The lowest priority writer's file (stock bytes with its ranges) with each higher one's ranges
/// laid over in turn, and where they overlapped. `writers` are highest priority first.
fn laid(fs: &dyn Files, writers: &[Writer]) -> Result<(Vec<u8>, Vec<Overlap>), Unmerged> {
    let Some((base, higher)) = writers.split_last() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let mut bytes = Vec::from(fs.read(&base.file).map_err(Unmerged::Read)?);
    let mut owner = Owners::default();
    for r in base.ranges.iter().flatten() {
        owner.add(r.clone(), &base.name);
    }
    let mut overlaps = Vec::new();
    for w in higher.iter().rev() {
        let Some(ranges) = &w.ranges else {
            return Err(Unmerged::NoRanges(w.name.clone()));
        };
        let theirs = fs.read(&w.file).map_err(Unmerged::Read)?;
        if theirs.len() != bytes.len() {
            return Err(Unmerged::Size(w.name.clone()));
        }
        for r in ranges {
            let Some(new) = theirs.get(r.clone()) else {
                return Err(Unmerged::PastEnd(w.name.clone()));
            };
            bytes[r.clone()].copy_from_slice(new);
            if let Some((o, low)) = owner.first(r) {
                overlaps.push((r.start.max(o.start), w.name.clone(), low.to_owned()));
            }
        }
        for r in ranges {
            owner.add(r.clone(), &w.name);
        }
    }
    Ok((bytes, overlaps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_core::plan::assets;
    use autoport_ir::files::Memory;

    #[test]
    fn the_first_added_owner_of_a_range_is_found() {
        let mut o = Owners::default();
        o.add(10..20, "low");
        o.add(5..30, "mid");
        o.add(40..50, "high");
        assert_eq!(o.first(&(25..26)), Some((&(5..30), "mid")));
        assert_eq!(o.first(&(0..12)), Some((&(10..20), "low")));
        assert_eq!(o.first(&(19..45)), Some((&(10..20), "low")));
        assert_eq!(o.first(&(30..40)), None);
    }

    #[test]
    fn finds_changed_runs() {
        assert_eq!(
            changed(Change {
                stock: b"abcdef",
                new: b"aXcYYf"
            }),
            Some(vec![1..2, 3..5])
        );
        assert_eq!(
            changed(Change {
                stock: b"abc",
                new: b"abc"
            }),
            Some(vec![])
        );
        assert_eq!(
            changed(Change {
                stock: b"abc",
                new: b"ab"
            }),
            None
        );
    }

    #[test]
    fn lays_every_pack_in_priority_order() {
        let host = Memory::new();
        let dir = PathBuf::from("overlay");
        let stock = b"0000000000".to_vec();
        let write = |name: &str, new: &[u8]| {
            let file = dir.join(name);
            host.put(&file, new);
            Writer {
                name: name.to_owned(),
                pack: name.to_owned(),
                file,
                ranges: changed(Change { stock: &stock, new }),
            }
        };
        // highest priority first, as the plan keeps them
        let writers = [write("high", b"00HH000000"), write("low", b"0LLL00000L")];
        let (bytes, overlaps) = laid(&host, &writers).unwrap();
        assert_eq!(bytes, b"0LHH00000L");
        assert_eq!(overlaps, [(2, "high".to_owned(), "low".to_owned())]);
        let sized = [write("high", b"00HH00000"), write("low", b"0LLL00000L")];
        assert!(laid(&host, &sized).is_err());
    }

    /// Two packs' rebuilds of one audio metadata file: the package gets one file with both.
    #[test]
    fn merges_two_packs_rebuilds() {
        use autoport_core::plan::plan;
        use autoport_ir::ir::Format;
        use autoport_read::model::{Component, Pack, Support};
        let host = Memory::new();
        let dir = PathBuf::from("merge");
        let rel = "audio/config/a.dat1.rel";
        let stock = b"stock bytes".to_vec();
        let pack = |id: &str, new: &[u8]| {
            let built = dir.join(id);
            let file = built.join(OVERRIDES).join(rel);
            host.put(&file, new);
            note(&host, &built, rel, Change { stock: &stock, new }).unwrap();
            let mut c = Component::new(Format::RangeDat, dir.join(id), "sound");
            c.support = Support::Ready;
            c.built = Some(built);
            Pack {
                id: id.into(),
                root: dir.clone(),
                components: vec![c],
                skipped: Vec::new(),
                errors: Vec::new(),
            }
        };
        let packs = vec![pack("a", b"Atock bytes"), pack("b", b"stock byteB")];
        let cars = assets::cars(&host, &packs, &plan(&packs));
        let mut files = crate::write::package::stage(&cars);
        assert_eq!(files.len(), 1);
        let log = merge(&host, &cars, &mut files, &dir.join(MERGED));
        assert_eq!(
            log,
            [format!(
                "{OVERRIDES}/{rel}: changed by a / sound, b / sound; their ranges merged"
            )]
        );
        // the first pack keeps its own file, and the merged one goes in the shared package
        assert_eq!(files.len(), 2);
        assert_eq!(&host.read(&files[1].src).unwrap()[..], b"Atock byteB");
        assert_eq!(files[1].pack, None);
        assert_eq!(&host.read(&files[0].src).unwrap()[..], b"Atock bytes");
    }
}
