//! Which components load: packs in load order, each component kept unless its cars
//! ([`Car::of`]) clash with those of one kept before it.
//!
//! They clash on the same part of the same car, the same bytes outside a table or the same add-on
//! name.
//!
//! Two replacements of one stock car clash only on what both change of it ([`Car::changes`], as
//! their readers tell: models, sound, handling, catalogue, class sheets, lamps, labels, the other
//! lists, the rest; everything when a reader does not tell): a pack of the car's sounds and one of
//! its models both load, as do one of its handling and one of its catalogue record. A clash sets
//! aside the whole component, but for one that only replaces models with files, whose cars' models
//! can go alone (`drops`), and one whose byte ranges alone change the parts both change
//! (`range_drops`): each range tells what it changes ([`Range::changes`]), so the ranges of those
//! parts go and the rest loads. The report says what it left out. A car copy's kit, shop
//! items and text code are named after its id (vicerpf `newcar.rs`: `<id>_kit`, `<id>_<item>`,
//! `<id>_name`), so one id clash covers them; the game hashes names without case, so ids that
//! differ only in case clash too. An s21 car's register records have names of their own (its
//! kits, texts and the rest, [`Car::records`]): they clash with another s21 car's and with a
//! car copy's kit and text code. An add-on cloned from a stock car another pack replaces is cloned
//! from the unchanged stock bytes, which Autoport still has: it only overrides reads.
//!
//! Packs load in the order of their names in `cars/` (`order`); a pack is turned off by moving it
//! out of that folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use autoport_ir::ir::Range;
use autoport_ir::ir::{Aspect, Aspects, Car, Kind, ModelName};
use autoport_ir::vise::without_extension;
use autoport_read::model::{Pack, Support};
use autoport_read::read::cars::CarOf;

pub mod assets;
#[cfg(test)]
mod scan_tests;

/// Pack indexes in load order, the first winning a clash: by name without the archive
/// extension, lowercase (`_` before letters); on a tie the archive first, as it is usually the
/// newer download, then by the whole id.
fn order(packs: &[Pack]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..packs.len()).collect();
    idx.sort_by_cached_key(|&i| {
        let id = &packs[i].id;
        let (name, archive) = without_extension(id);
        (name.to_lowercase(), !archive, id.clone())
    });
    idx
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Why {
    /// Both replace this stock model, changing what of it no reader tells apart.
    SameModel(ModelName),
    /// Both change these parts of this stock model.
    SameParts { model: ModelName, aspects: Aspects },
    /// Both add a model with this name.
    SameAddon(ModelName),
    /// Both change these bytes of a game file.
    Bytes { file: String, at: u64 },
    /// Both put a record of this 32-bit name in the game's vehicle register.
    SameRecord(u32),
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SameModel(m) => write!(f, "both replace `{m}`"),
            Self::SameParts { model, aspects } => write!(f, "both change `{model}` ({aspects})"),
            Self::SameAddon(m) => write!(f, "both add `{m}`"),
            Self::Bytes { file, at } => write!(f, "both change {file} at 0x{at:x}"),
            Self::SameRecord(n) => write!(
                f,
                "both name a vehicle register record 0x{n:08x} (a kit, a text or another record)"
            ),
        }
    }
}

/// Points at `packs[pack].components[component]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At {
    pub pack: usize,
    pub component: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clash {
    pub kept: At,
    pub skipped: At,
    pub why: Why,
}

/// A car, or a part of it, left out of a component that loads: a pack kept before it changes that
/// of the same stock model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub at: At,
    pub stock: ModelName,
    /// The parts of the car left out; `None`: the whole car.
    pub aspects: Option<Aspects>,
    pub kept: At,
    /// The byte ranges left out with them (`range_drops`); none for files left out.
    pub ranges: Vec<Range>,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// Components that load, in load order.
    pub kept: Vec<At>,
    pub clashes: Vec<Clash>,
    /// Cars, or their parts, left out of kept components: models of components that only replace
    /// models with files (`drops`), the ranges of parts another pack changes first
    /// (`range_drops`).
    pub dropped: Vec<Dropped>,
    /// Understood but not loadable yet: they claim nothing, so they can't push out a car that loads.
    pub waiting: Vec<At>,
    /// Every component's cars ([`Car::in_pack`]), by pack and component. The write side reads
    /// their byte ranges ([`Car::raw`]) here; merging tables takes ranges out of them
    /// ([`autoport_write::write::tables::merge`]).
    pub cars: Vec<Vec<Vec<Car>>>,
}

impl Plan {
    /// The cars of component `at`; none when the plan was not made from its pack.
    #[must_use]
    pub fn cars(&self, at: At) -> &[Car] {
        self.cars
            .get(at.pack)
            .and_then(|p| p.get(at.component))
            .map_or(&[], Vec::as_slice)
    }

    /// The cars of the components `ats`, in their order: each one's replacements, then what it
    /// adds, as its files list them.
    #[must_use]
    pub fn listed(&self, ats: &[At]) -> Vec<&Car> {
        let replaces = |c: &&Car| matches!(c.kind, Kind::Replace { .. });
        let mut out = Vec::new();
        for &at in ats {
            let of = self.cars(at);
            out.extend(of.iter().filter(replaces));
            out.extend(of.iter().filter(|c| !replaces(c)));
        }
        out
    }

    /// The cars of component `at`, to change.
    pub fn cars_mut(&mut self, at: At) -> &mut [Car] {
        self.cars
            .get_mut(at.pack)
            .and_then(|p| p.get_mut(at.component))
            .map_or(&mut [], Vec::as_mut_slice)
    }

    /// The cars of the components `ats`, each to change, in their order (`ats` apart).
    pub fn cars_of_mut(&mut self, ats: &[At]) -> Vec<&mut [Car]> {
        let mut all: BTreeMap<(usize, usize), &mut Vec<Car>> = (self.cars.iter_mut().enumerate())
            .flat_map(|(p, of)| {
                of.iter_mut()
                    .enumerate()
                    .map(move |(c, cars)| ((p, c), cars))
            })
            .collect();
        ats.iter()
            .map(|at| {
                all.remove(&(at.pack, at.component))
                    .map_or_default(Vec::as_mut_slice)
            })
            .collect()
    }

    /// The byte ranges of component `at`'s cars.
    pub fn raw(&self, at: At) -> impl Iterator<Item = &Range> {
        self.cars(at).iter().flat_map(|car| &car.raw)
    }
}

/// Ranges that can't both be served.
trait Overlap {
    /// Raw ranges clash when their bytes overlap; a decoded range is served to the read that
    /// starts at its offset, so it clashes with any range covering that offset. Two ranges in a
    /// table don't: both cars load and the table is merged ([`autoport_write::write::tables`]).
    fn clashes(&self, b: &Self) -> bool;
}

impl Overlap for Range {
    fn clashes(&self, b: &Self) -> bool {
        let a = self;
        if a.file != b.file || (a.table && b.table) {
            return false;
        }
        match (a.raw, b.raw) {
            (true, true) => a.offset < b.end() && b.offset < a.end(),
            (true, false) => a.offset <= b.offset && b.offset < a.end(),
            (false, true) => b.offset <= a.offset && a.offset < b.end(),
            (false, false) => a.offset == b.offset,
        }
    }
}

/// The cars of a component, against another's.
trait Cars {
    /// Why these cars (of one component) and `b` (of another) can't both load.
    fn clash(&self, b: &Self) -> Option<Why>;
    /// The first (car of these, car of `b`, range of the one of these) whose ranges clash: a sweep
    /// over each file's spans by start, so only ranges whose spans meet are compared.
    fn first_range_clash(&self, b: &Self) -> Option<(usize, usize, usize)>;
}

impl Cars for [Car] {
    fn clash(&self, b: &Self) -> Option<Why> {
        let a = self;
        let pairs = || a.iter().flat_map(|x| b.iter().map(move |y| (x, y)));
        let same = pairs().find_map(|(x, y)| match (&x.kind, &y.kind) {
            (Kind::Replace { stock: m }, Kind::Replace { stock: n }) if m == n => {
                let both = x.changes.and(y.changes);
                if both == Aspects::ALL {
                    Some(Why::SameModel(m.clone()))
                } else {
                    (!both.is_empty()).then(|| Why::SameParts {
                        model: m.clone(),
                        aspects: both,
                    })
                }
            }
            (Kind::AddOn { .. }, Kind::AddOn { .. }) if x.id == y.id => {
                Some(Why::SameAddon(x.id.clone()))
            }
            _ => None,
        });
        if same.is_some() {
            return same;
        }
        if let Some(n) = pairs().find_map(|(x, y)| x.records.iter().find(|n| y.records.contains(n)))
        {
            return Some(Why::SameRecord(*n));
        }
        let (car_a, car_b, at) = a.first_range_clash(b)?;
        let r = &a[car_a].raw[at];
        let q = b[car_b].raw.iter().find(|q| r.clashes(q))?;
        Some(Why::Bytes {
            file: r.file.clone(),
            at: r.offset.max(q.offset),
        })
    }

    fn first_range_clash(&self, b: &Self) -> Option<(usize, usize, usize)> {
        let a = self;
        let theirs = spans(b, Side::B);
        if theirs.is_empty() {
            return None;
        }
        let mut all = spans(a, Side::A);
        if all.is_empty() {
            return None;
        }
        all.extend(theirs);
        all.sort_unstable();
        let mut first: Option<(usize, usize, usize)> = None;
        let mut open: [Vec<(u64, usize, usize)>; 2] = [Vec::new(), Vec::new()];
        let mut file = "";
        for (name, lo, hi, side, car, at) in all {
            if name != file {
                file = name;
                open.iter_mut().for_each(Vec::clear);
            }
            let [open_a, open_b] = &mut open;
            let (mine, theirs) = if side == Side::A {
                (open_a, open_b)
            } else {
                (open_b, open_a)
            };
            theirs.retain(|&(end, ..)| end >= lo);
            for &(_, other, other_at) in theirs.iter() {
                let ((ca, ra), (cb, rb)) = if side == Side::A {
                    ((car, at), (other, other_at))
                } else {
                    ((other, other_at), (car, at))
                };
                let key = (ca, cb, ra);
                if first.is_none_or(|best| key < best) && a[ca].raw[ra].clashes(&b[cb].raw[rb]) {
                    first = Some(key);
                }
            }
            mine.push((hi, car, at));
        }
        first
    }
}

/// Bytes a range may clash on, both ends included: a raw range's, or a decoded one's offset.
/// Ranges that clash ([`Overlap::clashes`]) have spans that meet.
fn span(r: &Range) -> (u64, u64) {
    if r.raw {
        (r.offset, r.end())
    } else {
        (r.offset, r.offset)
    }
}

/// Which of the two components [`Cars::first_range_clash`] compares a span is of; at one place, `b`'s
/// spans sort first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    B,
    A,
}

/// The spans of the ranges of `cars`, as (file, start, end, side, car, range).
fn spans(cars: &[Car], side: Side) -> Vec<(&str, u64, u64, Side, usize, usize)> {
    let ranges = cars
        .iter()
        .enumerate()
        .flat_map(|(c, car)| car.raw.iter().enumerate().map(move |(i, r)| (c, i, r)));
    ranges
        .map(|(c, i, r)| {
            let (lo, hi) = span(r);
            (r.file.as_str(), lo, hi, side, c, i)
        })
        .collect()
}

#[must_use]
pub fn plan(packs: &[Pack]) -> Plan {
    let mut out = Plan::default();
    let mut cars: Vec<Vec<Vec<Car>>> = packs
        .iter()
        .map(|p| {
            p.components
                .iter()
                .map(|c| Car::in_pack(&p.id, c))
                .collect()
        })
        .collect();
    let mut claims = Claims::default();
    for p in order(packs) {
        for c in 0..packs[p].components.len() {
            consider(
                &mut out,
                &mut claims,
                packs,
                &mut cars,
                At {
                    pack: p,
                    component: c,
                },
            );
        }
    }
    out.cars = cars;
    out
}

/// The parts of a car that can be left out of a component that only replaces models with files,
/// the rest of it loading: its models, the files named after it ([`assets`]).
const SEPARATE: Aspects = Aspects::of(Aspect::Models);

/// What the cars `of` (a component's) change of the stock model `stock`.
fn changes_of(of: &[Car], stock: &ModelName) -> Aspects {
    of.iter()
        .filter(|c| matches!(&c.kind, Kind::Replace { stock: s } if s == stock))
        .fold(Aspects::NONE, |a, c| a.or(c.changes))
}

/// The first component of another pack than `here`'s kept before that changes a part of the
/// stock model `stock` that `changes` holds, and what all of them change of those.
fn changed_before(
    out: &Plan,
    claims: &Claims,
    cars: &[Vec<Vec<Car>>],
    (stock, changes): (&ModelName, Aspects),
    here: At,
) -> Option<(At, Aspects)> {
    let mut first = None;
    let mut both = Aspects::NONE;
    let kept = claims.models.get(stock)?.iter().map(|&i| out.kept[i]);
    for k in kept.filter(|k| k.pack != here.pack) {
        let theirs = changes_of(&cars[k.pack][k.component], stock).and(changes);
        if !theirs.is_empty() {
            first = first.or(Some(k));
            both = both.or(theirs);
        }
    }
    first.map(|k| (k, both))
}

/// The cars of component `here` without the byte ranges of the parts components of other packs
/// kept before change too, and what is left out of each car: when only its ranges change those
/// parts (not what its reader tells besides, `own`), each range tells what it changes
/// ([`Range::changes`]) and some of it is left. A range of several parts goes when one of them
/// does. `None` when it is not so, or when nothing of it is changed before: it loads whole or
/// clashes as a whole.
fn range_drops(
    out: &Plan,
    claims: &Claims,
    cars: &[Vec<Vec<Car>>],
    own: Aspects,
    here: At,
) -> Option<(Vec<Car>, Vec<Dropped>)> {
    let mine = &cars[here.pack][here.component];
    if own == Aspects::ALL || mine.iter().all(|c| c.raw.is_empty()) {
        return None;
    }
    let mut dropped = Vec::new();
    let mut gone = Aspects::NONE;
    for c in mine {
        let Kind::Replace { stock } = &c.kind else {
            continue;
        };
        let Some((kept, both)) = changed_before(out, claims, cars, (stock, c.changes), here) else {
            continue;
        };
        if !both.and(own).is_empty() {
            return None;
        }
        gone = gone.or(both);
        let ranges = (mine.iter().flat_map(|x| &x.raw))
            .filter(|r| !r.changes().and(both).is_empty())
            .cloned()
            .collect();
        dropped.push(Dropped {
            at: here,
            stock: stock.clone(),
            aspects: Some(both),
            kept,
            ranges,
        });
    }
    let mut rest = mine.clone();
    for c in &mut rest {
        c.raw.retain(|r| r.changes().and(gone).is_empty());
    }
    let left = Range::all_changes(rest.iter().flat_map(|x| &x.raw), own);
    if dropped.is_empty() || left.is_empty() {
        return None;
    }
    for c in &mut rest {
        c.changes = left;
    }
    Some((rest, dropped))
}

/// What of the cars of `mine` (component `here`) components of other packs kept before change too,
/// when `mine` only replaces models with files (no bytes, no records), so each car, or its models
/// ([`SEPARATE`]), can go alone: the rest still loads. A car whose reader tells what it changes
/// loses its models alone when they are all that is changed before of it, and goes whole otherwise. `None` when it is not
/// so, when nothing of it is changed before, or when every car goes whole.
fn drops(
    out: &Plan,
    claims: &Claims,
    cars: &[Vec<Vec<Car>>],
    mine: &[Car],
    here: At,
) -> Option<Vec<Dropped>> {
    let files_only = mine.iter().all(|c| {
        matches!(c.kind, Kind::Replace { .. }) && c.raw.is_empty() && c.records.is_empty()
    });
    if !files_only {
        return None;
    }
    let mut dropped = Vec::new();
    let mut whole = 0;
    for c in mine {
        let Kind::Replace { stock } = &c.kind else {
            continue;
        };
        let Some((kept, both)) = changed_before(out, claims, cars, (stock, c.changes), here) else {
            continue;
        };
        // a car whose reader does not tell what it changes may have its models elsewhere than
        // in the files named after it (a vicerpf mod's entries, built for the shared files)
        let part = c.changes != Aspects::ALL && both != c.changes && both.within(SEPARATE);
        whole += usize::from(!part);
        dropped.push(Dropped {
            at: here,
            stock: stock.clone(),
            aspects: part.then_some(both),
            kept,
            ranges: Vec::new(),
        });
    }
    (!dropped.is_empty() && whole < mine.len()).then_some(dropped)
}

/// The cars of `mine` but what `dropped` leaves out of them: a car it drops whole goes, one it
/// drops a part of stays without that part.
fn left(mine: &[Car], dropped: &[Dropped]) -> Vec<Car> {
    mine.iter()
        .filter_map(|c| {
            let d = dropped
                .iter()
                .find(|d| matches!(&c.kind, Kind::Replace { stock } if *stock == d.stock));
            match d.map(|d| d.aspects) {
                None => Some(c.clone()),
                Some(None) => None,
                Some(Some(part)) => {
                    let mut c = c.clone();
                    c.changes = c.changes.without(part);
                    Some(c)
                }
            }
        })
        .collect()
}

/// Keeps `here` unless it waits, is refused or clashes with a component kept before it; of one
/// kept without some of its cars or their parts ([`drops`]), its cars in `cars` lose them.
fn consider(
    out: &mut Plan,
    claims: &mut Claims,
    packs: &[Pack],
    cars: &mut [Vec<Vec<Car>>],
    here: At,
) {
    let comp = &packs[here.pack].components[here.component];
    match comp.support {
        Support::Planned(_) => {
            out.waiting.push(here);
            return;
        }
        Support::Ready => {}
        // refused (`Support` is the readers' and open to more)
        _ => return,
    }
    let mine = &cars[here.pack][here.component];
    if let Some(dropped) = drops(out, claims, cars, mine, here) {
        let rest = left(mine, &dropped);
        claims.add(&rest, out.kept.len());
        cars[here.pack][here.component] = rest;
        out.kept.push(here);
        out.dropped.extend(dropped);
        return;
    }
    let less = range_drops(out, claims, cars, comp.changes, here);
    let mine = less
        .as_ref()
        .map_or(mine.as_slice(), |(rest, _)| rest.as_slice());
    if let Some((kept, why)) = first_clash(out, claims, cars, mine, here) {
        out.clashes.push(Clash {
            kept,
            skipped: here,
            why,
        });
        return;
    }
    if let Some((rest, dropped)) = less {
        cars[here.pack][here.component] = rest;
        out.dropped.extend(dropped);
    }
    claims.add(&cars[here.pack][here.component], out.kept.len());
    out.kept.push(here);
}

/// The first component kept before `here`, of another pack, whose cars clash with `mine`, and
/// why. Only the kept components that claim a car, record or bytes of these can.
fn first_clash(
    out: &Plan,
    claims: &Claims,
    cars: &[Vec<Vec<Car>>],
    mine: &[Car],
    here: At,
) -> Option<(At, Why)> {
    claims.of(mine).into_iter().find_map(|i| {
        let k = out.kept[i];
        // Parts of one pack are made to go together.
        if k.pack == here.pack {
            return None;
        }
        cars[k.pack][k.component].clash(mine).map(|w| (k, w))
    })
}

/// Spans of kept ranges ([`span`]) by start, as (end, kept), and the longest.
type Spans = (BTreeMap<u64, Vec<(u64, usize)>>, u64);

/// Where each kept component is in [`Plan::kept`], by what its cars claim: the stock models they
/// replace, the add-ons they are, their record names and the spans of their ranges.
#[derive(Default)]
struct Claims {
    models: BTreeMap<ModelName, Vec<usize>>,
    addons: BTreeMap<ModelName, Vec<usize>>,
    records: BTreeMap<u32, Vec<usize>>,
    /// By file: the spans outside a table, then those in one.
    bytes: BTreeMap<String, [Spans; 2]>,
}

impl Claims {
    fn add(&mut self, cars: &[Car], kept: usize) {
        for car in cars {
            match &car.kind {
                Kind::Replace { stock } => self.models.entry(stock.clone()).or_default().push(kept),
                Kind::AddOn { .. } => self.addons.entry(car.id.clone()).or_default().push(kept),
                // unnamed (`Kind` is the IR's and open to more)
                _ => {}
            }
            for &n in &car.records {
                self.records.entry(n).or_default().push(kept);
            }
            for r in &car.raw {
                let (lo, hi) = span(r);
                let (starts, longest) =
                    &mut self.bytes.entry(r.file.clone()).or_default()[usize::from(r.table)];
                starts.entry(lo).or_default().push((hi, kept));
                *longest = (*longest).max(hi - lo);
            }
        }
    }

    /// The kept components that may clash with `cars` ([`Cars::clash`]), in the order they were
    /// kept.
    fn of(&self, cars: &[Car]) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for car in cars {
            let named = match &car.kind {
                Kind::Replace { stock } => self.models.get(stock),
                Kind::AddOn { .. } => self.addons.get(&car.id),
                _ => None,
            };
            out.extend(named.into_iter().flatten());
            for n in &car.records {
                out.extend(self.records.get(n).into_iter().flatten());
            }
            for r in &car.raw {
                let (lo, hi) = span(r);
                let Some(file) = self.bytes.get(r.file.as_str()) else {
                    continue;
                };
                // Two ranges in a table don't clash.
                let tables = if r.table { &file[..1] } else { &file[..] };
                for (starts, longest) in tables {
                    for spans in starts.range(lo.saturating_sub(*longest)..=hi).map(|x| x.1) {
                        out.extend(spans.iter().filter(|s| s.0 >= lo).map(|s| s.1));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::ir::{DataRef, Format};
    use autoport_read::model;
    use autoport_read::model::Component;
    use std::path::PathBuf;
    use vicerpf_core::hash::joaat;

    fn range(offset: u64, len: u64, raw: bool) -> Range {
        Range {
            file: "levels.rpf".into(),
            offset,
            len,
            raw,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: false,
            aspects: Aspects::ALL,
            data: DataRef {
                path: PathBuf::new(),
                offset: 0,
                len,
                zlib: false,
                xor: false,
            },
        }
    }

    fn pack(id: &str, comp: Component) -> Pack {
        Pack {
            id: id.into(),
            root: PathBuf::new(),
            components: vec![comp],
            skipped: vec![],
            errors: vec![],
        }
    }

    fn comp(replaces: &[&str], ranges: Vec<Range>) -> Component {
        let mut c = Component::new(Format::RangeDat, PathBuf::new(), "x");
        c.replaces = replaces.iter().map(ToString::to_string).collect();
        c.ranges = ranges;
        c
    }

    #[test]
    fn disjoint_packs_load_together() {
        // The M4 and the Revuelto: different cars, different bytes.
        let packs = vec![
            pack("m4", comp(&["cypher"], vec![range(0, 10, true)])),
            pack("revuelto", comp(&["vitello"], vec![range(10, 10, true)])),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept.len(), 2);
        assert_eq!(p.clashes, []);
    }

    /// A component clashing with several kept ones is set aside for the first kept, with the
    /// first reason; a long range kept before is found from far after its start.
    #[test]
    fn the_first_kept_clash_is_told() {
        let at = |pack| At { pack, component: 0 };
        let packs = vec![
            pack("a-long", comp(&["a"], vec![range(0, 1000, true)])),
            pack("b-near", comp(&["b"], vec![range(2000, 10, true)])),
            pack("c-named", comp(&["c"], vec![range(3000, 10, true)])),
            pack(
                "d-late",
                comp(&["c"], vec![range(2005, 1, false), range(900, 1, true)]),
            ),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0), at(1), at(2)]);
        assert_eq!(
            p.clashes,
            [Clash {
                kept: at(0),
                skipped: at(3),
                why: Why::Bytes {
                    file: "levels.rpf".into(),
                    at: 900
                },
            }]
        );
    }

    #[test]
    fn a_pack_of_model_files_loses_only_the_car_it_shares() {
        let at = |pack| At { pack, component: 0 };
        // Valoria's GT3RS over a big pack that also replaces the Comet S2.
        let packs = vec![
            pack("a-valoria", comp(&["comet7"], vec![range(0, 10, true)])),
            pack("b-big", comp(&["comet7", "neon", "cypher"], Vec::new())),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0), at(1)]);
        assert_eq!(p.clashes, []);
        assert_eq!(
            p.dropped,
            [Dropped {
                at: at(1),
                stock: "comet7".into(),
                aspects: None,
                kept: at(0),
                ranges: Vec::new(),
            }]
        );
        let left: Vec<&str> = p.cars(at(1)).iter().map(|c| c.id.as_str()).collect();
        assert!(!left.contains(&"comet7") && left.len() == 2, "{left:?}");
        // a pack whose one car clashes is skipped whole, as before
        let one = vec![
            pack("a-valoria", comp(&["comet7"], vec![range(0, 10, true)])),
            pack("b-one", comp(&["comet7"], Vec::new())),
        ];
        let p = plan(&one);
        assert_eq!((p.kept.len(), p.clashes.len()), (1, 1));
    }

    /// A pack of a car's sounds (ranges of `audio.rpf`) and one of its models both load; two of
    /// its models clash, told by what both change.
    #[test]
    fn packs_changing_other_parts_of_a_car_both_load() {
        let at = |pack| At { pack, component: 0 };
        let audio = Range {
            file: "audio.rpf".into(),
            ..range(0, 4, true)
        };
        let mut models = comp(&["fast"], vec![range(0, 10, true)]);
        let mut sounds = comp(&["fast", "akane"], vec![audio]);
        // as their readers tell: their ranges alone
        for c in [&mut models, &mut sounds] {
            c.changes = Aspects::NONE;
        }
        let packs = vec![pack("a-models", models.clone()), pack("b-sounds", sounds)];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0), at(1)]);
        assert_eq!((p.clashes.len(), p.dropped.len()), (0, 0));
        let packs = vec![pack("a-models", models.clone()), pack("b-models", models)];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0)]);
        assert_eq!(
            p.clashes[0].why,
            Why::SameParts {
                model: "fast".into(),
                aspects: Aspects::NOT_SOUND
            }
        );
    }

    /// A pack of files changing more of a car than its models loses only the models, when they
    /// are all another pack kept before changes of it; a third pack of the models clashes with the
    /// first.
    #[test]
    fn a_pack_of_files_loses_only_the_models_another_changes() {
        let at = |pack| At { pack, component: 0 };
        let models = Aspects::of(Aspect::Models);
        let mut only_models = comp(&["fast"], Vec::new());
        only_models.changes = models;
        // fast's models and table rows, and akane's
        let mut more = comp(&["fast", "akane"], Vec::new());
        more.changes = models.with(Aspect::Handling);
        let packs = vec![
            pack("a-models", only_models.clone()),
            pack("b-more", more),
            pack("c-models", only_models),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0), at(1)]);
        assert_eq!(
            p.dropped,
            [Dropped {
                at: at(1),
                stock: "fast".into(),
                aspects: Some(models),
                kept: at(0),
                ranges: Vec::new(),
            }]
        );
        let changes: Vec<(&str, Aspects)> = (p.cars(at(1)).iter())
            .map(|c| (c.id.as_str(), c.changes))
            .collect();
        assert_eq!(
            changes,
            [
                ("fast", Aspects::of(Aspect::Handling)),
                ("akane", models.with(Aspect::Handling))
            ]
        );
        assert_eq!(
            p.clashes,
            [Clash {
                kept: at(0),
                skipped: at(2),
                why: Why::SameParts {
                    model: "fast".into(),
                    aspects: models
                },
            }]
        );
        let report = crate::report::render(&packs, &p);
        assert!(
            report.contains("left out: `fast` models, also changed by a-models / x, kept"),
            "{report}"
        );
    }

    /// A range of `file` at `offset` that the game tells changes `part`.
    fn part_range(file: &str, offset: u64, part: Aspect) -> Range {
        Range {
            file: file.into(),
            aspects: Aspects::of(part),
            ..range(offset, 4, true)
        }
    }

    /// A component of ranges alone (as the `.dat` readers tell) replacing `fast`.
    fn ranges_of_fast(ranges: Vec<Range>) -> Component {
        let mut c = comp(&["fast"], ranges);
        c.changes = Aspects::NONE;
        c
    }

    /// A pack of ranges of `fast`'s models and sound, after one of its models: its model ranges
    /// are left out and its sound ones load. A later pack of the sound clashes with it (the
    /// first wins); one of the handling whose bytes overlap the models kept clashes on them.
    #[test]
    fn a_pack_of_ranges_loses_only_the_ranges_another_changes_first() {
        let at = |pack| At { pack, component: 0 };
        let models = Aspects::of(Aspect::Models);
        let kept_models = part_range("levels.rpf", 0, Aspect::Models);
        let its_models = part_range("levels.rpf", 100, Aspect::Models);
        let sound = part_range("audio.rpf", 0, Aspect::Sound);
        let packs = vec![
            pack("a-models", ranges_of_fast(vec![kept_models])),
            pack(
                "b-met-sound",
                ranges_of_fast(vec![its_models.clone(), sound.clone()]),
            ),
            pack("c-sound", ranges_of_fast(vec![sound.clone()])),
            pack(
                "d-handling",
                ranges_of_fast(vec![part_range("levels.rpf", 2, Aspect::Handling)]),
            ),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0), at(1)]);
        assert_eq!(
            p.dropped,
            [Dropped {
                at: at(1),
                stock: "fast".into(),
                aspects: Some(models),
                kept: at(0),
                ranges: vec![its_models],
            }]
        );
        assert_eq!(p.raw(at(1)).collect::<Vec<_>>(), [&sound]);
        assert_eq!(p.cars(at(1))[0].changes, Aspects::of(Aspect::Sound));
        let whys: Vec<(At, Why)> = p.clashes.iter().map(|c| (c.kept, c.why.clone())).collect();
        assert_eq!(
            whys,
            [
                (
                    at(1),
                    Why::SameParts {
                        model: "fast".into(),
                        aspects: Aspects::of(Aspect::Sound)
                    }
                ),
                (
                    at(0),
                    Why::Bytes {
                        file: "levels.rpf".into(),
                        at: 2
                    }
                ),
            ]
        );
        let report = crate::report::render(&packs, &p);
        assert!(
            report.contains(
                "left out: `fast` models (1 byte ranges of levels.rpf), also changed by a-models / x, kept"
            ),
            "{report}"
        );
    }

    /// A range the game does not tell goes with any part another pack changes first; a pack
    /// whose ranges would all go clashes whole, as does one whose reader tells no parts.
    #[test]
    fn untold_ranges_go_with_any_part() {
        let at = |pack| At { pack, component: 0 };
        let models = part_range("levels.rpf", 0, Aspect::Models);
        let untold = range(100, 4, true);
        let packs = vec![
            pack("a-models", ranges_of_fast(vec![models])),
            pack("b-untold", ranges_of_fast(vec![untold.clone()])),
            pack(
                "c-all",
                comp(&["fast"], vec![part_range("audio.rpf", 0, Aspect::Sound)]),
            ),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0)]);
        assert_eq!(p.clashes.len(), 2);
        assert_eq!(
            p.clashes[0].why,
            Why::SameParts {
                model: "fast".into(),
                aspects: Aspects::of(Aspect::Models)
            }
        );
        assert_eq!(
            p.clashes[1].why,
            Why::SameParts {
                model: "fast".into(),
                aspects: Aspects::of(Aspect::Models)
            }
        );
        assert!(p.dropped.is_empty());
    }

    /// Two packs of ranges of one car's handling and of its catalogue both load; a third of its
    /// handling clashes with the first.
    #[test]
    fn handling_and_catalogue_of_one_car_both_load() {
        let at = |pack| At { pack, component: 0 };
        let handling = Range {
            table: true,
            ..part_range("data.rpf", 0, Aspect::Handling)
        };
        let catalogue = Range {
            table: true,
            ..part_range("packs.rpf", 0, Aspect::Catalogue)
        };
        let packs = vec![
            pack("a-handling", ranges_of_fast(vec![handling.clone()])),
            pack("b-catalogue", ranges_of_fast(vec![catalogue])),
            pack(
                "c-handling",
                ranges_of_fast(vec![Range {
                    offset: 8,
                    ..handling
                }]),
            ),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept, [at(0), at(1)]);
        assert!(p.dropped.is_empty());
        assert_eq!(
            p.clashes,
            [Clash {
                kept: at(0),
                skipped: at(2),
                why: Why::SameParts {
                    model: "fast".into(),
                    aspects: Aspects::of(Aspect::Handling)
                },
            }]
        );
    }

    #[test]
    fn same_model_the_first_name_wins() {
        // Two GT3s on the Comet S2: `_` sorts before letters.
        let packs = vec![
            pack("gt3.zip", comp(&["comet7"], vec![range(0, 10, true)])),
            pack("_gt3rs.zip", comp(&["comet7"], vec![range(100, 10, true)])),
        ];
        let p = plan(&packs);
        assert_eq!(
            p.kept,
            vec![At {
                pack: 1,
                component: 0
            }]
        );
        assert_eq!(p.clashes[0].why, Why::SameModel("comet7".into()));
    }

    #[test]
    fn waiting_component_claims_nothing() {
        // Celta (vise-vfs, not loadable yet) must not push out the Golf R (loads now).
        let mut celta = comp(&["akane"], vec![]);
        celta.support = Support::Planned("later");
        let packs = vec![
            pack("a-celta", celta),
            pack("b-golfr", comp(&["akane"], vec![range(0, 4, true)])),
        ];
        let p = plan(&packs);
        assert_eq!(
            p.kept,
            vec![At {
                pack: 1,
                component: 0
            }]
        );
        assert_eq!(
            p.waiting,
            vec![At {
                pack: 0,
                component: 0
            }]
        );
        assert_eq!(p.clashes, []);
    }

    #[test]
    fn an_id_differing_in_case_clashes() {
        let add = |id: &str| {
            let mut c = comp(&[], vec![]);
            c.adds = vec![id.into()];
            c
        };
        let packs = vec![pack("a", add("Leon")), pack("b", add("leon"))];
        let p = plan(&packs);
        assert_eq!(p.kept.len(), 1);
        assert_eq!(p.clashes[0].why, Why::SameAddon("leon".into()));
    }

    /// An s21 car's records against another s21 car's, and against a car copy's kit.
    #[test]
    fn register_records_clash() {
        let s21 = |records: Vec<u32>| {
            let mut c = comp(&[], vec![]);
            c.records = records;
            c
        };
        let mut copy = comp(&[], vec![]);
        copy.copy = Some(model::CarCopy {
            name: "leon".into(),
            shown: String::new(),
            donor: None,
            source: model::CopySource::ModFolder,
        });
        let kit = joaat("leon_kit");
        let packs = vec![
            pack("a", s21(vec![1, kit])),
            pack("b", copy),
            pack("c", s21(vec![1])),
            pack("d", s21(vec![2])),
        ];
        let p = plan(&packs);
        assert_eq!(p.kept.len(), 2);
        assert_eq!(
            p.clashes.iter().map(|c| c.why.clone()).collect::<Vec<_>>(),
            [Why::SameRecord(kit), Why::SameRecord(1)]
        );
    }

    #[test]
    fn byte_overlap() {
        assert!(range(0, 10, true).clashes(&range(9, 4, true)));
        assert!(!range(0, 10, true).clashes(&range(10, 4, true)));
        assert!(range(0, 10, true).clashes(&range(5, 400, false)));
        assert!(!range(0, 10, false).clashes(&range(5, 400, false)));
    }

    /// The sweep finds what comparing every pair of cars and of ranges finds: touching raw
    /// ranges, a decoded one at a raw end and two tables don't clash; a decoded one inside a raw
    /// one, two decoded at one offset and an empty raw range inside another do.
    #[test]
    fn byte_clash_sweep_matches_pairs() {
        let at = |file: &str, offset, len, raw, table| Range {
            file: file.into(),
            table,
            ..range(offset, len, raw)
        };
        let car = |raw: Vec<Range>| {
            let mut c = Car::of(&comp(&[], Vec::new())).remove(0);
            c.raw = raw;
            c
        };
        let a = [
            at("a.rpf", 0, 10, true, false),
            at("b.rpf", 20, 5, true, false),
            at("b.rpf", 30, 0, false, true),
            at("b.rpf", 40, 0, false, false),
            at("b.rpf", 50, 0, true, false),
        ];
        let b = [
            at("b.rpf", 25, 5, true, false),
            at("a.rpf", 10, 3, true, false),
            at("b.rpf", 30, 9, true, true),
            at("b.rpf", 40, 0, false, false),
            at("b.rpf", 45, 10, true, false),
            at("b.rpf", 0, 21, false, false),
            at("b.rpf", 38, 4, true, false),
        ];
        let pairs = |a: &[Car], b: &[Car]| {
            a.iter().enumerate().find_map(|(x, cx)| {
                b.iter().enumerate().find_map(|(y, cy)| {
                    let r = cx
                        .raw
                        .iter()
                        .position(|r| cy.raw.iter().any(|q| r.clashes(q)));
                    r.map(|r| (x, y, r))
                })
            })
        };
        let mut clashed = 0;
        for i in 0..a.len() {
            for j in 0..b.len() {
                for k in 1..b.len() {
                    let ours = [car(a[i..].to_vec()), car(a[..i].to_vec())];
                    let mut rest = b.to_vec();
                    rest.rotate_left(k);
                    let theirs = [car(b[..j].to_vec()), car(rest[j..].to_vec())];
                    let want = pairs(&ours, &theirs);
                    clashed += usize::from(want.is_some());
                    assert_eq!(ours.first_range_clash(&theirs), want, "{i} {j} {k}");
                }
            }
        }
        assert!(clashed > 0);
        let one =
            |a: &[Range], b: &[Range]| [car(a.to_vec())].first_range_clash(&[car(b.to_vec())]);
        assert_eq!(one(&a[1..3], &b[..3]), None);
        assert_eq!(one(&a[3..4], &b[3..4]), Some((0, 0, 0)));
        assert_eq!(one(&a[3..4], &b[6..]), Some((0, 0, 0)));
        assert_eq!(one(&a[4..], &b[4..5]), Some((0, 0, 0)));
    }

    /// Packs by name without the archive extension, lowercase: `_` before letters, an archive
    /// before a folder of the same name, then the whole id.
    #[test]
    fn packs_load_by_name() {
        let ids = [
            "animus-r8.zip",
            "Zonda",
            "_animus-rs",
            "_animus-rs.ZIP",
            "golf.7z",
            "Golf.rar",
            "dl/inner.7z",
            "notes.txt",
        ];
        let packs: Vec<Pack> = ids.iter().map(|id| pack(id, comp(&[], vec![]))).collect();
        let sorted: Vec<&str> = order(&packs).into_iter().map(|i| ids[i]).collect();
        assert_eq!(
            sorted,
            [
                "_animus-rs.ZIP",
                "_animus-rs",
                "animus-r8.zip",
                "dl/inner.7z",
                "Golf.rar",
                "golf.7z",
                "notes.txt",
                "Zonda",
            ]
        );
        assert_eq!(without_extension("a.b.zip"), ("a.b", true));
        assert_eq!(without_extension(".zip"), (".zip", false));
        assert_eq!(without_extension("dl/.rar"), ("dl/.rar", false));
    }
}
