//! Tables of the game (entry type [`TABLE`]) that several kept cars change: merged into one.
//!
//! Two cars can change the same table (hazey's S65 and M5 E39 both change one in `levels.rpf`, the
//! one his loader calls the light dots). Their raw ranges overlap, but each only changes some of
//! the table's decoded bytes, so the plan keeps both ([`autoport_ir::ir::Range::table`]). Here each
//! car's table is decoded, and the stock table gets every car's changed bytes, lowest priority
//! first, so the higher priority car's win where two change the same byte. The merged table is
//! served once, through the shared tables: as byte ranges recompressed in its stock room, and as a
//! loose file for vise-vfs. The cars' own ranges of that table are taken out of their
//! [`autoport_ir::ir::Car::raw`], so hosts serve, and rebuild, the rest.
//!
//! When a table can't be merged (a car's table is another size, or the merged one doesn't fit its
//! stock room), only the highest priority car's ranges of it are kept, as hazey's loader keeps a car
//! whose light dots another mod changed.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use vicerpf_core::rpf::Entry;

use crate::write::overlay::{Change, Owners, changed};
use crate::write::rebuild::Rebuild as _;
use crate::write::rebuild::RewriteError;
use autoport_ir::cache::Cache;
use autoport_ir::error::FileError;
use autoport_ir::files;
use autoport_ir::files::{Files, Host, Op};
use autoport_ir::game;
use autoport_ir::game::Error as GameError;
use autoport_ir::game::{Archives, Hit, Patches, TABLE, loose};
use autoport_ir::ir::shared::Serve;
use autoport_ir::ir::{Car, Range};
use autoport_ir::vise::Staged;

/// The cache folder the merged tables are written to, and their package folder under `stream/`.
pub const FOLDER: &str = "_tables";

/// What [`merge`] made: the merged tables for the package and as byte ranges, and the log.
#[derive(Debug, Default)]
pub struct Merged {
    pub staged: Vec<Staged>,
    pub serve: Vec<Serve>,
    pub log: Vec<String>,
}

/// A kept component whose cars change a table: its name (`pack / component`), its file or folder,
/// and its cars, whose ranges of a merged table are taken out.
#[derive(Debug)]
pub struct Sharer<'a> {
    pub label: String,
    pub path: PathBuf,
    pub cars: &'a mut [Car],
}

impl Sharer<'_> {
    /// Its cars' byte ranges.
    fn raw(&self) -> impl Iterator<Item = &Range> {
        self.cars.iter().flat_map(|car| &car.raw)
    }
}

/// Bytes where two cars both change a table: where, the car kept, the car laid under it.
pub type Overlap = (usize, String, String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unmerged {
    /// This car's table is not the stock size.
    Size(String),
}

impl std::fmt::Display for Unmerged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Size(w) => write!(f, "{w}'s table is another size"),
        }
    }
}

#[derive(Debug)]
enum MergeError {
    /// The stock table, or a car's, does not decode.
    Archives(GameError),
    Unmerged(Unmerged),
    /// The merged table does not fit the stock room as byte ranges.
    Rewrite(RewriteError),
    File(FileError),
}

impl std::fmt::Display for MergeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Archives(e) => write!(f, "{e}"),
            Self::Unmerged(e) => write!(f, "{e}"),
            Self::Rewrite(e) => write!(f, "{e}"),
            Self::File(e) => write!(f, "{e}"),
        }
    }
}

/// `stock` with each writer's changed bytes laid over, lowest priority first, and where two
/// overlapped. `writers` (name, decoded table) are highest priority first.
///
/// # Errors
/// A writer's table is not the stock size.
pub fn lay(
    stock: &[u8],
    writers: &[(String, Vec<u8>)],
) -> Result<(Vec<u8>, Vec<Overlap>), Unmerged> {
    let mut out = stock.to_vec();
    let mut owner = Owners::default();
    let mut overlaps = Vec::new();
    for (name, table) in writers.iter().rev() {
        let runs =
            changed(Change { stock, new: table }).ok_or_else(|| Unmerged::Size(name.clone()))?;
        for r in &runs {
            out[r.clone()].copy_from_slice(&table[r.clone()]);
            if let Some((o, low)) = owner.first(r) {
                overlaps.push((r.start.max(o.start), name.clone(), low.to_owned()));
            }
        }
        for r in runs {
            owner.add(r, name);
        }
    }
    Ok((out, overlaps))
}

/// One table several cars change: the entry, and each car's bytes of it, highest priority first.
struct Group {
    archive: usize,
    entry: Entry,
    /// The game file and where the entry's stored bytes are in it.
    file: String,
    start: u64,
    /// Each writer, by its place in the sharing cars, and its bytes.
    writers: Vec<(usize, Patches)>,
}

impl Group {
    const fn end(&self) -> u64 {
        self.start + self.entry.stored
    }
}

/// A car's ranges of a table taken out of it: the table's stored bytes, and the car.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Taken {
    file: String,
    start: u64,
    end: u64,
    writer: String,
}

/// Merges the tables the kept components `sharing` change.
///
/// They come in load order, each with a range of a table ([`autoport_ir::ir::Range::table`]); their
/// ranges of them are taken out of their cars ([`autoport_ir::ir::Car::raw`]), and the merged tables
/// are in the result.
///
/// Made again only when a car sharing a table, its files or the game's change (`cache/_tables`).
pub fn merge(
    host: &dyn Host,
    sharing: &mut [Sharer<'_>],
    game_dir: &Path,
    cache: Cache<'_>,
) -> Merged {
    if sharing.len() < 2 {
        return Merged::default();
    }
    let dir = cache.join(FOLDER);
    let inputs = stamp(host, sharing, game_dir);
    if let Some((mut out, taken)) = cached(host, &dir, &inputs) {
        take(sharing, &taken);
        out.log
            .push("tables shared by cars merged earlier".to_owned());
        return out;
    }
    // what is left of it is made again below
    files::apply(host, &dir, vec![Op::Remove(dir.clone())]).ok();
    let (mut out, taken) = fresh(host, sharing, (game_dir, cache), &dir);
    take(sharing, &taken);
    if let Err(e) = save(host, &dir, &inputs, &out, &taken) {
        out.log.push(format!(
            "tables shared by cars: not kept for the next start: {e}"
        ));
    }
    out
}

/// What the merge is made from: the cars sharing tables, in priority order, and the sizes and
/// times of their files and the game's.
fn stamp(fs: &dyn Files, sharing: &[Sharer<'_>], game_dir: &Path) -> String {
    let mut text = String::new();
    let mut paths = vec![game_dir.join(game::EXE)];
    for s in sharing {
        text.push_str(&s.label);
        text.push('\n');
        paths.push(s.path.clone());
        paths.extend(s.raw().map(|r| r.data.path.clone()));
        paths.extend(
            s.raw()
                .filter_map(|r| game::find_game_file(fs, game_dir, &r.file)),
        );
    }
    paths.sort();
    paths.dedup();
    text + &files::file_stamps(fs, paths)
}

/// The tables merged now, written into `dir`, and the ranges to take out of the cars.
fn fresh(
    host: &dyn Host,
    sharing: &[Sharer<'_>],
    (game_dir, cache): (&Path, Cache<'_>),
    dir: &Path,
) -> (Merged, Vec<Taken>) {
    let mut out = Merged::default();
    let mut taken = Vec::new();
    let mut game = match Archives::open(host, game_dir) {
        Ok(t) => t,
        Err(e) => {
            out.log.push(format!("tables shared by cars: {e}"));
            return (out, taken);
        }
    };
    let groups = groups(host, sharing, &mut game, (game_dir, cache), &mut out.log);
    for g in groups.into_iter().filter(|g| g.writers.len() > 1) {
        let key = format!("{}/{:016x}", game.label(g.archive), g.entry.name);
        let names: Vec<String> = g
            .writers
            .iter()
            .map(|(i, _)| sharing[*i].label.clone())
            .collect();
        let kept = match merged(host, &game, &g, &names, dir) {
            Ok((staged, serve, overlaps)) => {
                out.log.push(format!(
                    "{key}: a table changed by {}: merged",
                    names.join(", ")
                ));
                out.log.extend(overlaps.into_iter().map(|(at, high, low)| {
                    format!("{key}: {high} and {low} both change byte 0x{at:x}: {high}'s kept")
                }));
                out.staged.push(staged);
                out.serve.extend(serve);
                0
            }
            Err(why) => {
                out.log.push(format!(
                    "{key}: a table changed by {}; not merged ({why}), so only {}'s loads",
                    names.join(", "),
                    names[0]
                ));
                1
            }
        };
        taken.extend(names.into_iter().skip(kept).map(|writer| Taken {
            file: g.file.clone(),
            start: g.start,
            end: g.end(),
            writer,
        }));
    }
    (out, taken)
}

/// Takes the ranges `taken` names out of the cars of `sharing`.
fn take(sharing: &mut [Sharer<'_>], taken: &[Taken]) {
    for s in sharing {
        for t in taken.iter().filter(|t| t.writer == s.label) {
            for car in s.cars.iter_mut() {
                car.raw.retain(|r| {
                    !(r.table && r.file == t.file && (t.start..t.end).contains(&r.offset))
                });
            }
        }
    }
}

/// The cache's files in `dir`, beside the merged tables.
const INPUTS: &str = ".inputs";
const LOG: &str = ".log";
const TAKEN: &str = ".taken";
const STAGED: &str = ".staged";
const SERVE: &str = ".serve";
/// Fields of a `.taken` line: file, start, end, the car.
const TAKEN_FIELDS: usize = 4;

/// Writes the merge into `dir` for the next start.
fn save(
    host: &dyn Host,
    dir: &Path,
    inputs: &str,
    out: &Merged,
    taken: &[Taken],
) -> Result<(), FileError> {
    let write = |name: &str, bytes: &[u8]| files::write(host, &dir.join(name), bytes);
    write(LOG, out.log.join("\n").as_bytes())?;
    let taken = taken.iter().fold(String::new(), |mut s, t| {
        writeln!(s, "{}\t{}\t{}\t{}", t.file, t.start, t.end, t.writer).ok();
        s
    });
    write(TAKEN, taken.as_bytes())?;
    let staged: String = out
        .staged
        .iter()
        .filter_map(|s| Some(format!("{}\t{}\n", s.src.file_name()?.to_str()?, s.rel)))
        .collect();
    write(STAGED, staged.as_bytes())?;
    let mut list = String::new();
    for (i, s) in out.serve.iter().enumerate() {
        write(&format!("{SERVE}/{i}"), &s.bytes)?;
        writeln!(list, "{i}\t{}\t{}", s.file, s.offset).ok();
    }
    write(&format!("{SERVE}.tsv"), list.as_bytes())?;
    // last: a merge cut short is made again
    write(INPUTS, inputs.as_bytes())
}

/// The merge in `dir` from an earlier start, when nothing it is made from changed.
fn cached(fs: &dyn Files, dir: &Path, inputs: &str) -> Option<(Merged, Vec<Taken>)> {
    let read = |name: &str| fs.read_string(&dir.join(name)).ok();
    if read(INPUTS)? != inputs {
        return None;
    }
    let mut out = Merged {
        log: read(LOG)?
            .lines()
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect(),
        ..Merged::default()
    };
    for line in read(STAGED)?.lines() {
        let (name, rel) = line.split_once('\t')?;
        let src = dir.join(name);
        if !fs.is_file(&src) {
            return None;
        }
        out.staged.push(Staged {
            src,
            rel: rel.to_owned(),
            pack: None,
        });
    }
    for line in read(&format!("{SERVE}.tsv"))?.lines() {
        let mut f = line.split('\t');
        let (Some(i), Some(file), Some(offset)) = (f.next(), f.next(), f.next()) else {
            return None;
        };
        let offset = offset.parse().ok()?;
        out.serve.push(Serve {
            file: file.to_owned(),
            offset,
            bytes: fs.read(&dir.join(SERVE).join(i)).ok()?,
        });
    }
    let mut taken = Vec::new();
    for line in read(TAKEN)?.lines() {
        // the writer's name is the rest of the line
        let mut f = line.splitn(TAKEN_FIELDS, '\t');
        let (Some(file), Some(start), Some(end), Some(writer)) =
            (f.next(), f.next(), f.next(), f.next())
        else {
            return None;
        };
        taken.push(Taken {
            file: file.to_owned(),
            start: start.parse().ok()?,
            end: end.parse().ok()?,
            writer: writer.to_owned(),
        });
    }
    Some((out, taken))
}

/// The tables `sharing` (highest priority first) change, with each one's bytes of them.
fn groups(
    host: &dyn Host,
    sharing: &[Sharer<'_>],
    game: &mut Archives,
    (game_dir, cache): (&Path, Cache<'_>),
    log: &mut Vec<String>,
) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for (at, sharer) in sharing.iter().enumerate() {
        let prepared = match crate::write::apply::prepare(host, sharer.raw(), game_dir, cache) {
            Ok(p) => p,
            Err(e) => {
                log.push(format!("{}: tables not merged: {e}", sharer.label));
                continue;
            }
        };
        for s in prepared.serve {
            let Ok(Hit::Entry {
                archive,
                entry,
                start,
            }) = game.hit(&s.file, s.offset)
            else {
                continue;
            };
            if entry.ty != Some(TABLE) || s.offset + s.bytes.len() as u64 > start + entry.stored {
                continue;
            }
            let i = groups
                .iter()
                .position(|g| g.archive == archive && g.entry.name == entry.name)
                .unwrap_or_else(|| {
                    groups.push(Group {
                        archive,
                        entry,
                        file: s.file.clone(),
                        start,
                        writers: Vec::new(),
                    });
                    groups.len() - 1
                });
            let g = &mut groups[i];
            if let Some((_, p)) = g.writers.iter_mut().find(|(w, _)| *w == at) {
                p.push((s.offset, s.bytes.to_vec()));
            } else {
                g.writers.push((at, vec![(s.offset, s.bytes.to_vec())]));
            }
        }
    }
    groups
}

/// `g`'s table merged: the loose file (written into `dir`), its byte ranges, the overlaps.
fn merged(
    host: &dyn Host,
    game: &Archives,
    g: &Group,
    names: &[String],
    dir: &Path,
) -> Result<(Staged, Vec<Serve>, Vec<Overlap>), MergeError> {
    let stock = game
        .read_entry(g.archive, &g.entry)
        .map_err(MergeError::Archives)?;
    let mut writers = Vec::new();
    for ((_, patches), name) in g.writers.iter().zip(names) {
        let table = game
            .read_patched(g.archive, &g.entry, patches.clone())
            .map_err(MergeError::Archives)?;
        writers.push((name.clone(), table));
    }
    let (bytes, overlaps) = lay(&stock, &writers).map_err(MergeError::Unmerged)?;
    let (file, patches) = game
        .rewrite_entry(g.archive, &g.entry, &bytes)
        .map_err(MergeError::Rewrite)?;
    let serve = patches
        .into_iter()
        .map(|(offset, bytes)| Serve {
            file: file.clone(),
            offset,
            bytes: bytes.into(),
        })
        .collect();
    let ext = game.ext(TABLE).unwrap_or("zmt");
    let name = game::stock::resource_name(g.entry.name, [])
        .unwrap_or_else(|| format!("0x{:016x}", g.entry.name));
    let rel = format!("{name}.{ext}");
    let path = dir.join(&rel);
    let data = loose(&g.entry, &bytes).map_err(MergeError::Archives)?;
    if host.read(&path).ok().as_deref() != Some(&data[..]) {
        files::write(host, &path, data).map_err(MergeError::File)?;
    }
    let staged = Staged {
        src: path,
        rel: format!("stream/{FOLDER}/{rel}"),
        pack: None,
    };
    Ok((staged, serve, overlaps))
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_core::plan::{self, Plan};
    use autoport_core::session::table_sharers;
    use autoport_ir::files;
    use autoport_ir::ir::Aspects;
    use autoport_read::model::Pack;
    use autoport_testkit::fixture;

    /// [`table_sharers`] as this crate's `Sharer`s: the core that makes them links its own build of
    /// the writers.
    fn sharers<'p>(packs: &[Pack], plan: &'p mut Plan) -> Vec<Sharer<'p>> {
        (table_sharers(packs, plan).into_iter())
            .map(|s| Sharer {
                label: s.label,
                path: s.path,
                cars: s.cars,
            })
            .collect()
    }

    #[test]
    fn lays_both_cars_and_keeps_the_higher_on_a_shared_byte() {
        let stock = b"0000000000".to_vec();
        // highest priority first
        let writers = [
            ("high".to_owned(), b"00HH000000".to_vec()),
            ("low".to_owned(), b"0LLL00000L".to_vec()),
        ];
        let (bytes, overlaps) = lay(&stock, &writers).unwrap();
        assert_eq!(bytes, b"0LHH00000L");
        assert_eq!(overlaps, [(2, "high".to_owned(), "low".to_owned())]);
    }

    #[test]
    fn refuses_a_table_of_another_size() {
        let writers = [("short".to_owned(), b"000".to_vec())];
        assert_eq!(
            lay(b"0000", &writers),
            Err(Unmerged::Size("short".to_owned()))
        );
    }

    #[test]
    fn takes_a_merged_table_s_ranges_out_of_the_cars_not_the_component() {
        use autoport_ir::ir::{DataRef, Format};
        use autoport_read::model::{Component, Support};
        let range = |offset| Range {
            file: "levels.rpf".into(),
            offset,
            len: 1,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: true,
            aspects: Aspects::ALL,
            data: DataRef {
                path: PathBuf::new(),
                offset: 0,
                len: 1,
                zlib: false,
                xor: false,
            },
        };
        let mut c = Component::new(Format::RangeDat, PathBuf::from("c"), "car");
        c.support = Support::Ready;
        c.ranges = vec![range(16), range(128)];
        let packs = vec![Pack {
            id: "p".into(),
            root: PathBuf::new(),
            components: vec![c],
            skipped: Vec::new(),
            errors: Vec::new(),
        }];
        let mut plan = plan::plan(&packs);
        let at = plan.kept[0];
        let taken = [Taken {
            file: "levels.rpf".into(),
            start: 0,
            end: 64,
            writer: "p / car".into(),
        }];
        take(&mut sharers(&packs, &mut plan), &taken);
        let left: Vec<u64> = plan.raw(at).map(|r| r.offset).collect();
        assert_eq!((left, packs[0].components[0].ranges.len()), (vec![128], 2));
    }

    #[test]
    fn keeps_a_merge_for_the_next_start() {
        let host = files::Memory::new();
        let dir = PathBuf::from("tables");
        host.put(&dir.join("0x1.zmt"), *b"table");
        let out = Merged {
            staged: vec![Staged {
                src: dir.join("0x1.zmt"),
                rel: format!("stream/{FOLDER}/0x1.zmt"),
                pack: None,
            }],
            serve: vec![Serve {
                file: "levels.rpf".into(),
                offset: 16,
                bytes: b"raw".to_vec().into(),
            }],
            log: vec!["merged".into()],
        };
        let taken = vec![Taken {
            file: "levels.rpf".into(),
            start: 0,
            end: 64,
            writer: "low / car".into(),
        }];
        save(&host, &dir, "inputs", &out, &taken).unwrap();
        let (back, back_taken) = cached(&host, &dir, "inputs").unwrap();
        assert_eq!(
            (back.staged, back.serve, back.log, back_taken),
            (out.staged, out.serve, out.log, taken)
        );
        assert!(cached(&host, &dir, "other inputs").is_none());
    }
    /// A pack of two cars each changing the handling table of the test game in `dir` as byte
    /// ranges of `data.rpf`: `high` byte 2, `low` bytes 2 and 5, each to other values.
    fn two_cars(host: &files::Memory, dir: &Path) -> Vec<Pack> {
        use autoport_ir::ir::Format;
        use autoport_read::model::{Component, Support};
        use autoport_testkit::fixture::table_ranges;
        let car = |name: &str, changes: &[(usize, u8)]| {
            let mut c = Component::new(Format::RangeDat, dir.join("packs").join(name), name);
            c.support = Support::Ready;
            c.ranges = table_ranges(host, dir, name, changes).unwrap();
            c
        };
        let components = vec![car("high", &[(2, 1)]), car("low", &[(2, 2), (5, 4)])];
        vec![Pack {
            id: "p".into(),
            root: dir.join("packs"),
            components,
            skipped: Vec::new(),
            errors: Vec::new(),
        }]
    }

    /// Two cars changing one table: merged into one table staged once with its byte ranges, the
    /// shared byte said, each car's ranges of it taken out of its cars; at the next start the
    /// same merge comes from the cache.
    #[test]
    fn two_cars_changing_one_table_are_merged_then_cached() {
        let host = files::Memory::new();
        let dir = fixture::game_with_exe(&host, "tables_merge").unwrap();
        let cache = dir.join("cache");
        let packs = two_cars(&host, &dir);
        let mut plan = plan::plan(&packs);
        assert_eq!(plan.kept.len(), 2);
        let out = merge(&host, &mut sharers(&packs, &mut plan), &dir, Cache(&cache));
        assert!(
            out.log.iter().any(|l| l.starts_with("data.rpf/")
                && l.contains("a table changed by p / ")
                && l.ends_with(": merged")),
            "{:?}",
            out.log
        );
        assert!(
            out.log
                .iter()
                .any(|l| l.contains(" both change byte 0x2: ")),
            "{:?}",
            out.log
        );
        let [staged] = &out.staged[..] else {
            panic!("{:?}", out.staged);
        };
        assert!(
            staged.rel.starts_with(&format!("stream/{FOLDER}/")),
            "{}",
            staged.rel
        );
        let (game, a, e) = fixture::handling(&host, &dir).unwrap();
        let stock = game.read_entry(a, &e).unwrap();
        let table = host.get(&staged.src).unwrap();
        // both cars' bytes, one of them at the byte both change
        assert_eq!(table[5], stock[5] ^ 4);
        assert!([stock[2] ^ 1, stock[2] ^ 2].contains(&table[2]));
        assert_ne!(out.serve.len(), 0);
        for &at in &plan.kept {
            assert_eq!(plan.raw(at).count(), 0);
        }
        let mut again = plan::plan(&packs);
        let cached = merge(&host, &mut sharers(&packs, &mut again), &dir, Cache(&cache));
        assert_eq!(
            cached.log.last().map(String::as_str),
            Some("tables shared by cars merged earlier")
        );
        assert_eq!(cached.staged, out.staged);
        assert_eq!(cached.serve, out.serve);
        for &at in &again.kept {
            assert_eq!(again.raw(at).count(), 0);
        }
    }

    /// With no game to read the tables from, nothing is merged and the cars keep their ranges;
    /// with one car changing a table, nothing is merged at all.
    #[test]
    fn no_game_or_one_car_merges_nothing() {
        let host = files::Memory::new();
        let dir = fixture::game(&host, "tables_noexe").unwrap();
        let cache = dir.join("cache");
        let packs = two_cars(&host, &dir);
        let mut plan = plan::plan(&packs);
        let out = merge(&host, &mut sharers(&packs, &mut plan), &dir, Cache(&cache));
        assert_eq!(out.log.len(), 1, "{:?}", out.log);
        assert!(
            out.log[0].starts_with("tables shared by cars: "),
            "{:?}",
            out.log
        );
        assert_eq!(out.staged, Vec::new());
        assert_ne!(plan.raw(plan.kept[0]).count(), 0);
        let mut alone = plan::plan(&packs);
        alone.kept.truncate(1);
        let out = merge(&host, &mut sharers(&packs, &mut alone), &dir, Cache(&cache));
        assert_eq!(out.log, Vec::<String>::new());
    }
}
