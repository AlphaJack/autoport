//! Which components load: packs in priority order, each component kept unless its cars
//! ([`Car::of`]) clash with those of one kept before it (same car, same bytes outside a table,
//! same add-on name).
//!
//! A car is all or nothing, so a clash sets aside the whole component. A car copy's kit, shop
//! items and text code are named after its id (vicerpf `newcar.rs`: `<id>_kit`, `<id>_<item>`,
//! `<id>_name`), so one id clash covers them; the game hashes names without case, so ids that
//! differ only in case clash too. An s21 car's register records have names of their own (its
//! kits, texts and the rest, [`Car::records`]): they clash with another s21 car's and with a
//! car copy's kit and text code. An add-on cloned from a stock car another pack replaces is cloned
//! from the unchanged stock bytes, which Autoport still has: it only overrides reads.
//!
//! A pack turned off keeps the components adding a car the player owns (`read/owned.rs`): they
//! load after every pack that is on, hidden from the spawn menus.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

use crate::files::Host;
use crate::ir::{Car, Kind, ModelName};
use crate::model::{Component, Pack, Range, Support};
use crate::names::SettingKey;
use crate::read::owned;

/// The user's choices: `order.txt` in the data folder, one pack per line, highest priority
/// first. `-name` turns a pack off. Packs not listed follow, by name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Order {
    pub first: Vec<String>,
    pub off: Vec<String>,
    pub owned: BTreeSet<String>,
}

impl Order {
    pub fn parse(text: &str) -> Self {
        let mut o = Self::default();
        for line in text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            match line.strip_prefix('-') {
                Some(name) => o.off.push(name.trim().to_owned()),
                None => o.first.push(line.to_owned()),
            }
        }
        o
    }

    /// From per-pack settings `(pack id, on, priority)`: higher priority first, ties by name.
    #[must_use]
    pub fn from_settings(settings: &[(String, bool, i64)]) -> Self {
        let mut on: Vec<&(String, bool, i64)> = settings.iter().filter(|s| s.1).collect();
        on.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        Self {
            first: on.into_iter().map(|s| s.0.clone()).collect(),
            off: settings
                .iter()
                .filter(|s| !s.1)
                .map(|s| s.0.clone())
                .collect(),
            owned: BTreeSet::new(),
        }
    }

    fn owned_by<'a>(&self, c: &'a Component) -> Vec<&'a str> {
        c.adds
            .iter()
            .filter(|a| self.owned.iter().any(|o| o.eq_ignore_ascii_case(a)))
            .map(String::as_str)
            .collect()
    }

    /// The owned add-ons pack `p` adds.
    #[must_use]
    pub fn owned_in<'a>(&self, p: &'a Pack) -> Vec<&'a str> {
        p.components.iter().flat_map(|c| self.owned_by(c)).collect()
    }

    /// Puts the owned add-ons ([`owned::update`], `scripts` being VISE's scripts folder) in this
    /// order; lines for the log: the packs turned off that stay loaded, and a write error.
    #[doc(hidden)]
    pub fn add_owned(
        &mut self,
        host: &dyn Host,
        packs: &[Pack],
        data: &Path,
        scripts: Option<&Path>,
    ) -> Vec<String> {
        let storage = scripts.map(owned::storage_file);
        let mut lines = Vec::new();
        let (owned, changes) = owned::update(host, data, storage.as_deref());
        self.owned = owned;
        if let Err(e) = host.apply(&changes) {
            lines.push(format!("{}: {e}", data.join(owned::FILE).display()));
        }
        lines.extend(self.kept_owned(packs));
        lines
    }

    /// A warning for each pack turned off that keeps an owned add-on loaded.
    #[must_use]
    pub fn kept_owned(&self, packs: &[Pack]) -> Vec<String> {
        packs
            .iter()
            .filter(|p| self.off.contains(&p.id))
            .filter_map(|p| {
                let ids = self.owned_in(p);
                (!ids.is_empty()).then(|| {
                    format!(
                        "{}: turned off, but you own {}: kept loaded so saves holding it still load, hidden from the spawn menus (remove it from {} to unload it)",
                        p.id,
                        ids.join(", "),
                        owned::FILE
                    )
                })
            })
            .collect()
    }

    /// Pack indexes, highest priority first, without the ones turned off.
    #[must_use]
    pub fn sort(&self, packs: &[Pack]) -> Vec<usize> {
        // looked up once each: a host's settings name every pack
        let off: BTreeSet<&str> = self.off.iter().map(String::as_str).collect();
        let mut first: BTreeMap<&str, usize> = BTreeMap::new();
        for (at, name) in self.first.iter().enumerate() {
            first.entry(name.as_str()).or_insert(at);
        }
        let mut idx: Vec<usize> = (0..packs.len())
            .filter(|&i| !off.contains(packs[i].id.as_str()))
            .collect();
        idx.sort_by_cached_key(|&i| {
            let id = &packs[i].id;
            let at = first.get(id.as_str()).copied().unwrap_or(usize::MAX);
            (at, id.to_lowercase())
        });
        idx
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Why {
    /// Both replace this stock model.
    SameModel(ModelName),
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

/// A car left out of a component that loads: a pack kept before it replaces the same stock model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    pub at: At,
    pub stock: ModelName,
    pub kept: At,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// Components that load, highest priority first.
    pub kept: Vec<At>,
    pub clashes: Vec<Clash>,
    /// Cars left out of kept components that only replace models with files ([`drops`]).
    pub dropped: Vec<Dropped>,
    /// Understood but not loadable yet: they claim nothing, so they can't push out a car that loads.
    pub waiting: Vec<At>,
    /// Packs turned off in `order.txt`.
    pub off: Vec<usize>,
    /// Kept components of packs turned off: they add a car the player owns.
    pub hidden: Vec<At>,
    /// Every component's cars ([`Car::in_pack`]), by pack and component. The write side reads
    /// their byte ranges ([`Car::raw`]) here; merging tables takes ranges out of them
    /// ([`crate::write::tables::merge`]).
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

    /// The cars of component `at`, to change.
    pub fn cars_mut(&mut self, at: At) -> &mut [Car] {
        self.cars
            .get_mut(at.pack)
            .and_then(|p| p.get_mut(at.component))
            .map_or(&mut [], Vec::as_mut_slice)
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
    /// table don't: both cars load and the table is merged ([`crate::write::tables`]).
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
                Some(Why::SameModel(m.clone()))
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
pub fn plan(packs: &[Pack], order: &Order) -> Plan {
    let mut out = Plan {
        off: (0..packs.len())
            .filter(|&i| order.off.contains(&packs[i].id))
            .collect(),
        ..Plan::default()
    };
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
    for p in order.sort(packs) {
        for c in 0..packs[p].components.len() {
            consider(
                &mut out,
                &mut claims,
                packs,
                &cars,
                At {
                    pack: p,
                    component: c,
                },
            );
        }
    }
    for p in out.off.clone() {
        for (c, comp) in packs[p].components.iter().enumerate() {
            let here = At {
                pack: p,
                component: c,
            };
            if !order.owned_by(comp).is_empty()
                && consider(&mut out, &mut claims, packs, &cars, here)
            {
                out.hidden.push(here);
            }
        }
    }
    for d in &out.dropped {
        cars[d.at.pack][d.at.component]
            .retain(|c| !matches!(&c.kind, Kind::Replace { stock } if *stock == d.stock));
    }
    out.cars = cars;
    out
}

/// The cars of `mine` (component `here`) that a component of another pack kept before replaces,
/// when `mine` only replaces models with files (no bytes, no records), so each car can go alone:
/// the rest of it still loads. `None` when it does not, or when none or all of its cars clash.
fn drops(out: &Plan, claims: &Claims, mine: &[Car], here: At) -> Option<Vec<Dropped>> {
    let files_only = mine.iter().all(|c| {
        matches!(c.kind, Kind::Replace { .. }) && c.raw.is_empty() && c.records.is_empty()
    });
    if !files_only {
        return None;
    }
    let dropped: Vec<Dropped> = mine
        .iter()
        .filter_map(|c| {
            let Kind::Replace { stock } = &c.kind else {
                return None;
            };
            let kept = claims
                .models
                .get(stock)?
                .iter()
                .map(|&i| out.kept[i])
                .find(|k| k.pack != here.pack)?;
            Some(Dropped {
                at: here,
                stock: stock.clone(),
                kept,
            })
        })
        .collect();
    (!dropped.is_empty() && dropped.len() < mine.len()).then_some(dropped)
}

/// Keeps `here` unless it waits, is refused or clashes with a component kept before it; whether
/// it was kept.
fn consider(
    out: &mut Plan,
    claims: &mut Claims,
    packs: &[Pack],
    cars: &[Vec<Vec<Car>>],
    here: At,
) -> bool {
    let comp = &packs[here.pack].components[here.component];
    match comp.support {
        Support::Refused(_) => return false,
        Support::Planned(_) => {
            out.waiting.push(here);
            return false;
        }
        Support::Ready => {}
    }
    let mine = &cars[here.pack][here.component];
    if let Some(dropped) = drops(out, claims, mine, here) {
        let left: Vec<Car> = mine
            .iter()
            .filter(|c| {
                !dropped
                    .iter()
                    .any(|d| matches!(&c.kind, Kind::Replace { stock } if *stock == d.stock))
            })
            .cloned()
            .collect();
        claims.add(&left, out.kept.len());
        out.kept.push(here);
        out.dropped.extend(dropped);
        return true;
    }
    // Only the kept components that claim a car, record or bytes of this one can clash with it.
    let found = claims.of(mine).into_iter().find_map(|i| {
        let k = out.kept[i];
        // Parts of one pack are made to go together.
        if k.pack == here.pack {
            return None;
        }
        cars[k.pack][k.component].clash(mine).map(|w| (k, w))
    });
    if let Some((kept, why)) = found {
        out.clashes.push(Clash {
            kept,
            skipped: here,
            why,
        });
        return false;
    }
    claims.add(mine, out.kept.len());
    out.kept.push(here);
    true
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
                Kind::Unnamed => {}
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
                Kind::Unnamed => None,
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

/// Letters of a pack's name in its settings key, at most.
const KEY_SLUG: usize = 48;

/// A settings key for one pack, stable across launches: [`pack_stem`], then `what`.
#[must_use]
pub fn setting_key(pack_id: &str, what: SettingKey) -> String {
    format!("{}_{what}", pack_stem(pack_id))
}

/// One pack's stem of its settings keys: the name in plain letters, cut short, and part of its
/// hash so two names that clean up alike still differ.
#[must_use]
pub fn pack_stem(pack_id: &str) -> String {
    let mut slug = String::new();
    for c in pack_id.chars().flat_map(char::to_lowercase) {
        let c = if c.is_ascii_alphanumeric() { c } else { '_' };
        if !(c == '_' && (slug.is_empty() || slug.ends_with('_'))) {
            slug.push(c);
        }
        if slug.len() >= KEY_SLUG {
            break;
        }
    }
    let slug = slug.trim_end_matches('_');
    let [b0, b1, b2, b3, ..] = crate::hash::murmur3_x64_128(pack_id.as_bytes())
        .0
        .to_le_bytes();
    let h = u32::from_le_bytes([b0, b1, b2, b3]);
    format!("pack_{slug}_{h:08x}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DataRef, Format};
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
        let p = plan(&packs, &Order::default());
        assert_eq!(p.kept.len(), 2);
        assert_eq!(p.clashes, []);
    }

    /// A component clashing with several kept ones is set aside for the first kept, with the
    /// first reason; a long range kept before is found from far after its start.
    #[test]
    fn the_first_kept_clash_is_told() {
        let at = |pack| At { pack, component: 0 };
        let packs = vec![
            pack("long", comp(&["a"], vec![range(0, 1000, true)])),
            pack("near", comp(&["b"], vec![range(2000, 10, true)])),
            pack("named", comp(&["c"], vec![range(3000, 10, true)])),
            pack(
                "late",
                comp(&["c"], vec![range(2005, 1, false), range(900, 1, true)]),
            ),
        ];
        let p = plan(&packs, &Order::parse("long\nnear\nnamed\n"));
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
            pack("valoria", comp(&["comet7"], vec![range(0, 10, true)])),
            pack("big", comp(&["comet7", "neon", "cypher"], Vec::new())),
        ];
        let p = plan(&packs, &Order::parse("valoria\n"));
        assert_eq!(p.kept, [at(0), at(1)]);
        assert_eq!(p.clashes, []);
        assert_eq!(
            p.dropped,
            [Dropped {
                at: at(1),
                stock: "comet7".into(),
                kept: at(0)
            }]
        );
        let left: Vec<&str> = p.cars(at(1)).iter().map(|c| c.id.as_str()).collect();
        assert!(!left.contains(&"comet7") && left.len() == 2, "{left:?}");
        // a pack whose one car clashes is skipped whole, as before
        let one = vec![
            pack("valoria", comp(&["comet7"], vec![range(0, 10, true)])),
            pack("one", comp(&["comet7"], Vec::new())),
        ];
        let p = plan(&one, &Order::parse("valoria\n"));
        assert_eq!((p.kept.len(), p.clashes.len()), (1, 1));
    }

    #[test]
    fn same_model_priority_decides() {
        // Two GT3s on the Comet S2.
        let packs = vec![
            pack("gt3", comp(&["comet7"], vec![range(0, 10, true)])),
            pack("gt3rs", comp(&["comet7"], vec![range(100, 10, true)])),
        ];
        let p = plan(&packs, &Order::parse("gt3rs\n"));
        assert_eq!(
            p.kept,
            vec![At {
                pack: 1,
                component: 0
            }]
        );
        assert_eq!(p.clashes[0].why, Why::SameModel("comet7".into()));
        let p = plan(&packs, &Order::parse("-gt3rs"));
        assert_eq!((p.kept.len(), p.clashes.len(), p.off), (1, 0, vec![1]));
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
        let p = plan(&packs, &Order::default());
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
        let p = plan(&packs, &Order::default());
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
        copy.copy = Some(crate::model::CarCopy {
            name: "leon".into(),
            shown: String::new(),
            donor: None,
            source: crate::model::CopySource::ModFolder,
        });
        let kit = joaat("leon_kit");
        let packs = vec![
            pack("a", s21(vec![1, kit])),
            pack("b", copy),
            pack("c", s21(vec![1])),
            pack("d", s21(vec![2])),
        ];
        let p = plan(&packs, &Order::default());
        assert_eq!(p.kept.len(), 2);
        assert_eq!(
            p.clashes.iter().map(|c| c.why.clone()).collect::<Vec<_>>(),
            [Why::SameRecord(kit), Why::SameRecord(1)]
        );
    }

    #[test]
    fn an_owned_add_on_stays_hidden_when_its_pack_is_off() {
        let add = |id: &str| {
            let mut c = comp(&[], vec![]);
            c.adds = vec![id.into()];
            c
        };
        let packs = vec![pack("a", add("leon")), pack("b", add("golf"))];
        let mut order = Order::parse("-a\n-b");
        order.owned.insert("Leon".into());
        let p = plan(&packs, &order);
        let a = At {
            pack: 0,
            component: 0,
        };
        assert_eq!(
            (p.kept.clone(), p.hidden, p.off),
            (vec![a], vec![a], vec![0, 1])
        );
        let said = order.kept_owned(&packs);
        assert!(said.len() == 1 && said[0].starts_with("a: turned off, but you own leon"));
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

    #[test]
    fn settings_order_and_keys() {
        let o = Order::from_settings(&[
            ("b".into(), true, 0),
            ("a".into(), true, 0),
            ("c".into(), true, 5),
            ("d".into(), false, 9),
        ]);
        assert_eq!(o.first, ["c", "a", "b"]);
        assert_eq!(o.off, ["d"]);
        let k = setting_key("BMW M4 (G82) by Kagasaki.zip", SettingKey::On);
        assert!(
            k.starts_with("pack_bmw_m4_g82_by_kagasaki_zip_") && k.ends_with("_on"),
            "{k}"
        );
        assert!(k.len() <= 128);
        assert_ne!(
            setting_key("a b", SettingKey::On),
            setting_key("a_b", SettingKey::On)
        );
        assert_eq!(
            setting_key("x", SettingKey::On),
            setting_key("x", SettingKey::On)
        );
    }
}
