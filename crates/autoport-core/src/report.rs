//! The plain-text report: what each pack holds, what loads, and what was set aside and why.

use std::collections::BTreeSet;
use std::fmt::{self, Write};

use crate::plan::{At, Dropped, Plan, Why};
use autoport_ir::files::Files;
use autoport_ir::ir::{Aspects, Range};
use autoport_ir::log;
use autoport_ir::text::{MIB_SHIFT, short_list};
use autoport_read::model::{Component, Failure, MadeOver, Pack, Refusal, Skipped, Support};
use autoport_write::write::apply::new_hash;

/// The bytes of a count below its whole mebibytes.
const PART_MIB: u64 = (1 << MIB_SHIFT) - 1;
/// Sizes show tenths of a mebibyte.
const TENTHS: u64 = 10;

/// The other pack whose output a range of `c` (in pack `me`) expects as the game's own bytes.
///
/// As `id / label`: the pack was made with that one installed, so it fails on a stock game.
#[must_use]
pub fn made_over(fs: &dyn Files, packs: &[Pack], me: usize, c: &Component) -> Option<String> {
    for r in &c.ranges {
        let Some(old) = r.old_sha256 else { continue };
        for (i, p) in packs.iter().enumerate() {
            if i == me {
                continue;
            }
            for oc in &p.components {
                let hit = oc.ranges.iter().any(|o| {
                    (o.file.as_str(), o.offset, o.len) == (r.file.as_str(), r.offset, r.len)
                        && new_hash(fs, o) == Some(old)
                });
                if hit {
                    return Some(format!("{} / {}", p.id, oc.label));
                }
            }
        }
    }
    None
}

/// `error` with the pack `c` was made over named, when there is one ([`made_over`]).
#[must_use]
pub fn explain(
    fs: &dyn Files,
    error: impl fmt::Display,
    packs: &[Pack],
    me: usize,
    c: &Component,
) -> String {
    match made_over(fs, packs, me, c) {
        Some(pack) => MadeOver { error, pack }.to_string(),
        None => error.to_string(),
    }
}

/// Why `c` (in pack `me`) is refused after `error`: with the pack it was made over, when there is
/// one ([`made_over`]).
#[must_use]
pub fn refusal(
    fs: &dyn Files,
    error: impl Into<Failure>,
    packs: &[Pack],
    me: usize,
    c: &Component,
) -> Refusal {
    let error = error.into();
    match made_over(fs, packs, me, c) {
        Some(pack) => Refusal::MadeOver(MadeOver { error, pack }),
        None => Refusal::Failed(error),
    }
}

fn name(packs: &[Pack], at: At) -> String {
    let p = &packs[at.pack];
    format!("{} / {}", p.id, p.components[at.component].label)
}

/// Where a component is in the plan's lists.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    kept: bool,
    waiting: bool,
    /// The first clash that skipped it, by its index in [`Plan::clashes`].
    clash: Option<usize>,
}

/// Sets one of a [`Place`]'s flags.
type Mark = fn(&mut Place);

/// The place of the component `at` points to.
fn place(places: &mut [Vec<Place>], at: At) -> Option<&mut Place> {
    places.get_mut(at.pack)?.get_mut(at.component)
}

/// Each component's [`Place`], by pack and component: each list of the plan walked once.
fn places(packs: &[Pack], plan: &Plan) -> Vec<Vec<Place>> {
    let mut out: Vec<Vec<Place>> = packs
        .iter()
        .map(|p| vec![Place::default(); p.components.len()])
        .collect();
    let lists: [(&[At], Mark); 2] = [
        (&plan.kept, |p| p.kept = true),
        (&plan.waiting, |p| p.waiting = true),
    ];
    for (list, mark) in lists {
        for &a in list {
            if let Some(p) = place(&mut out, a) {
                mark(p);
            }
        }
    }
    for (i, cl) in plan.clashes.iter().enumerate() {
        if let Some(p) = place(&mut out, cl.skipped) {
            p.clash = p.clash.or(Some(i));
        }
    }
    out
}

/// The cars each component left out ([`Plan::dropped`]), by pack and component.
fn dropped_by_component<'a>(packs: &[Pack], plan: &'a Plan) -> Vec<Vec<Vec<&'a Dropped>>> {
    let mut out: Vec<Vec<Vec<&Dropped>>> = packs
        .iter()
        .map(|p| vec![Vec::new(); p.components.len()])
        .collect();
    for d in &plan.dropped {
        if let Some(list) = out
            .get_mut(d.at.pack)
            .and_then(|p| p.get_mut(d.at.component))
        {
            list.push(d);
        }
    }
    out
}

/// A row for each part of a car whose byte ranges the plan left out of a component that loads
/// (`plan::range_drops`): which ranges, and the pack kept before that changes that part.
pub(crate) fn log_ranges_left_out(packs: &[Pack], plan: &Plan) {
    for d in plan.dropped.iter().filter(|d| !d.ranges.is_empty()) {
        let c = &packs[d.at.pack].components[d.at.component];
        let _pack = log::pack(&packs[d.at.pack].id).entered();
        let _car = log::car(c.format, d.stock.as_str()).entered();
        let part = d.aspects.unwrap_or(Aspects::ALL);
        tracing::warn!(
            file = %c.path.display(),
            reason = %format!(
                "{}, kept {}",
                Why::SameParts {
                    model: d.stock.clone(),
                    aspects: part
                },
                name(packs, d.kept)
            ),
            "its {part} left out: {}",
            ranges_text(&d.ranges)
        );
    }
}

/// `<n> byte ranges of <files>`: the ranges left out with a part of a car.
fn ranges_text(ranges: &[Range]) -> String {
    let files: BTreeSet<&str> = ranges.iter().map(|r| r.file.as_str()).collect();
    let files: Vec<&str> = files.into_iter().collect();
    format!("{} byte ranges of {}", ranges.len(), files.join(", "))
}

/// What the plan did with component `at`.
fn state(packs: &[Pack], plan: &Plan, place: Place, at: At) -> String {
    let comp = &packs[at.pack].components[at.component];
    if place.kept {
        "loads".to_owned()
    } else if let (true, Support::Planned(m)) = (place.waiting, &comp.support) {
        format!("not yet: {m}")
    } else if let Some(cl) = place.clash.map(|x| &plan.clashes[x]) {
        format!("skipped: {}, kept {}", cl.why, name(packs, cl.kept))
    } else if let Support::Refused(w) = &comp.support {
        format!("skipped: {w}")
    } else {
        "off".to_owned()
    }
}

/// The lines of component `at`, at its [`Place`], with the cars it left out (`left_out`).
fn component_lines(
    s: &mut String,
    packs: &[Pack],
    plan: &Plan,
    (place, at): (Place, At),
    left_out: &[&Dropped],
) {
    let comp = &packs[at.pack].components[at.component];
    let state = state(packs, plan, place, at);
    writeln!(s, "  [{}] {} -> {state}", comp.format, comp.label).ok();
    for d in left_out {
        let kept = name(packs, d.kept);
        match d.aspects {
            None => writeln!(
                s,
                "      left out: `{}`, also replaced by {kept}, kept",
                d.stock
            ),
            Some(part) => writeln!(
                s,
                "      left out: `{}` {part}{}, also changed by {kept}, kept",
                d.stock,
                if d.ranges.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", ranges_text(&d.ranges))
                }
            ),
        }
        .ok();
    }
    if !comp.replaces.is_empty() {
        writeln!(s, "      replaces: {}", short_list(&comp.replaces)).ok();
    }
    if !comp.adds.is_empty() {
        writeln!(s, "      adds: {}", comp.adds.join(", ")).ok();
    }
    if !comp.tables.is_empty() {
        writeln!(s, "      shared lists: {}", comp.tables.join(", ")).ok();
    }
    if !comp.ranges.is_empty() {
        let bytes: u64 = comp.ranges.iter().map(|r| r.len).sum();
        writeln!(
            s,
            "      {} ranges, {}.{} MiB",
            comp.ranges.len(),
            bytes >> MIB_SHIFT,
            ((bytes & PART_MIB) * TENTHS) >> MIB_SHIFT
        )
        .ok();
    }
    for n in &comp.notes {
        writeln!(s, "      {n}").ok();
    }
}

/// Each pack's part of the report is written on its own, then all are joined into one string
/// sized once: the whole report is never copied as it grows.
#[must_use]
pub fn render(packs: &[Pack], plan: &Plan) -> String {
    let places = places(packs, plan);
    let dropped = dropped_by_component(packs, plan);
    let parts: Vec<String> = packs
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let mut s = format!("\n== {}\n", p.id);
            for (c, (&place, left_out)) in places[i].iter().zip(&dropped[i]).enumerate() {
                let at = At {
                    pack: i,
                    component: c,
                };
                component_lines(&mut s, packs, plan, (place, at), left_out);
            }
            skipped_lines(&mut s, p);
            for e in &p.errors {
                writeln!(s, "  error: {e}").ok();
            }
            s
        })
        .collect();
    let head = format!("Autoport: {} pack(s)\n", packs.len());
    let mut s = String::with_capacity(head.len() + parts.iter().map(String::len).sum::<usize>());
    s.push_str(&head);
    for p in &parts {
        s.push_str(p);
    }
    s
}

/// How many files of `p` were set aside as `why`.
fn count_of(p: &Pack, why: &Skipped) -> usize {
    p.skipped.iter().filter(|f| f.why == *why).count()
}

/// What was set aside of the VISE packages in `p`: their scripts' assets.
fn package_lines(s: &mut String, p: &Pack) {
    let assets = count_of(p, &Skipped::PackageAssets);
    if assets > 0 {
        writeln!(
            s,
            "  {assets} file(s) of a VISE package's assets/, not loaded; only its own scripts load them, and those do not run"
        )
        .ok();
    }
}

/// The mods in a file of their own `p` holds, each read as a pack of its own.
fn wrapped_line(s: &mut String, p: &Pack) {
    let wrapped: Vec<String> = (p.skipped.iter())
        .filter(|f| f.why == Skipped::Wrapped)
        .filter_map(|f| f.path.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    if !wrapped.is_empty() {
        writeln!(
            s,
            "  mods in a file of their own, each read as a pack of its own: {}",
            wrapped.join(", ")
        )
        .ok();
    }
}

/// What was set aside in `p` and why: plugins, installers, scripts.
fn skipped_lines(s: &mut String, p: &Pack) {
    let count = |w: Skipped| count_of(p, &w);
    let names = |w: Skipped| -> Vec<String> {
        (p.skipped.iter())
            .filter(|f| f.why == w)
            .filter_map(|f| f.path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .collect()
    };
    let plugins = names(Skipped::WindowsPlugin);
    if !plugins.is_empty() {
        writeln!(s, "  Windows plugins, not loaded: {}", plugins.join(", ")).ok();
    }
    let native = names(Skipped::LinuxPlugin);
    if !native.is_empty() {
        writeln!(
            s,
            "  PengVIn plugins (native code), not loaded: {}",
            native.join(", ")
        )
        .ok();
    }
    let loaders = names(Skipped::BundledLoader);
    if !loaders.is_empty() {
        writeln!(
            s,
            "  loaders bundled with the pack, not used: {}; Autoport and your VISE load the cars",
            loaders.join(", ")
        )
        .ok();
    }
    wrapped_line(s, p);
    let mounted = names(Skipped::MountedFile);
    if !mounted.is_empty() {
        writeln!(
            s,
            "  loose files of a ViceHook package, not loaded: {}; vise-vfs serves no file at the top of data/, in data/textures/ or data/.vise_cache/, or in a patches or .disabled folder",
            mounted.join(", ")
        )
        .ok();
    }
    package_lines(s, p);
    let prepared = count(Skipped::Prepared);
    if prepared > 0 {
        writeln!(
            s,
            "  {prepared} file(s) its installer prepared for the game's mods/ folder, not used; Autoport builds the car's rows itself"
        )
        .ok();
    }
    let (inst, luau) = (count(Skipped::Installer), count(Skipped::Luau));
    let lua = count(Skipped::Lua);
    if inst > 0 {
        writeln!(s, "  {inst} installer file(s), never run").ok();
    }
    if lua > 0 {
        writeln!(
            s,
            "  {lua} Lua script(s) for another runtime (FiveM, AmericasM): VISE runs only .luau"
        )
        .ok();
    }
    if luau > 0 {
        writeln!(
            s,
            "  {luau} Luau script(s): copy them to VISE's user-scripts to use them"
        )
        .ok();
    }
    let carried = count(Skipped::PackScript);
    if carried > 0 {
        writeln!(
            s,
            "  {carried} VISE script(s) in its scripts/ folder: run from the VISE package with the pack's car"
        )
        .ok();
    }
}
