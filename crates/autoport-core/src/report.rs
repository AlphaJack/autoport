//! The plain-text report: what each pack holds, what loads, and what was set aside and why.

use std::fmt::Write;

use crate::model::{Pack, Skipped, Support};
use crate::plan::{At, Plan};
use crate::text::MIB_SHIFT;

/// The bytes of a count below its whole mebibytes.
const PART_MIB: u64 = (1 << MIB_SHIFT) - 1;
/// Sizes show tenths of a mebibyte.
const TENTHS: u64 = 10;
/// Names a short list shows before how many more there are.
const SHORT_LIST: usize = 6;

fn name(packs: &[Pack], at: At) -> String {
    let p = &packs[at.pack];
    format!("{} / {}", p.id, p.components[at.component].label)
}

/// At most [`SHORT_LIST`] names, then how many more.
fn short_list(names: &[String]) -> String {
    let mut s = names
        .iter()
        .take(SHORT_LIST)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > SHORT_LIST {
        write!(s, " and {} more", names.len() - SHORT_LIST).ok();
    }
    s
}

/// Where a component is in the plan's lists.
#[derive(Debug, Clone, Copy, Default)]
struct Place {
    kept: bool,
    hidden: bool,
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
    let lists: [(&[At], Mark); 3] = [
        (&plan.kept, |p| p.kept = true),
        (&plan.hidden, |p| p.hidden = true),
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

#[must_use]
pub fn render(packs: &[Pack], plan: &Plan) -> String {
    let mut s = String::new();
    writeln!(s, "Autoport: {} pack(s)", packs.len()).ok();
    let places = places(packs, plan);
    let mut off = vec![false; packs.len()];
    for &i in &plan.off {
        if let Some(o) = off.get_mut(i) {
            *o = true;
        }
    }
    for (i, p) in packs.iter().enumerate() {
        let off = if off[i] { " (turned off)" } else { "" };
        writeln!(s, "\n== {}{off}", p.id).ok();
        for (c, comp) in p.components.iter().enumerate() {
            let place = places[i][c];
            let state = if place.hidden {
                "loads, hidden: it adds a car you own".to_owned()
            } else if place.kept {
                "loads".to_owned()
            } else if let (true, Support::Planned(m)) = (place.waiting, &comp.support) {
                format!("not yet: {m}")
            } else if let Some(cl) = place.clash.map(|x| &plan.clashes[x]) {
                format!("skipped: {}, kept {}", cl.why, name(packs, cl.kept))
            } else if let Support::Refused(w) = &comp.support {
                format!("skipped: {w}")
            } else {
                "off".to_owned()
            };
            writeln!(s, "  [{}] {} -> {state}", comp.format, comp.label).ok();
            for d in plan
                .dropped
                .iter()
                .filter(|d| d.at.pack == i && d.at.component == c)
            {
                writeln!(
                    s,
                    "      left out: `{}`, also replaced by {}, kept",
                    d.stock,
                    name(packs, d.kept)
                )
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
        skipped_lines(&mut s, p);
        for e in &p.errors {
            writeln!(s, "  error: {e}").ok();
        }
    }
    s
}

/// What was set aside in `p` and why: plugins, installers, scripts.
fn skipped_lines(s: &mut String, p: &Pack) {
    let count = |w: Skipped| p.skipped.iter().filter(|f| f.why == w).count();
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
    let loaders = names(Skipped::BundledLoader);
    if !loaders.is_empty() {
        writeln!(
            s,
            "  loaders bundled with the pack, not used: {}; Autoport and your VISE load the cars",
            loaders.join(", ")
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
}
