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

#[must_use]
pub fn render(packs: &[Pack], plan: &Plan) -> String {
    let mut s = String::new();
    writeln!(s, "Autoport: {} pack(s)", packs.len()).ok();
    for (i, p) in packs.iter().enumerate() {
        let off = if plan.off.contains(&i) {
            " (turned off)"
        } else {
            ""
        };
        writeln!(s, "\n== {}{off}", p.id).ok();
        for (c, comp) in p.components.iter().enumerate() {
            let at = At {
                pack: i,
                component: c,
            };
            let state = if plan.hidden.contains(&at) {
                "loads, hidden: it adds a car you own".to_owned()
            } else if plan.kept.contains(&at) {
                "loads".to_owned()
            } else if let (true, Support::Planned(m)) = (plan.waiting.contains(&at), &comp.support)
            {
                format!("not yet: {m}")
            } else if let Some(cl) = plan.clashes.iter().find(|x| x.skipped == at) {
                format!("skipped: {}, kept {}", cl.why, name(packs, cl.kept))
            } else if let Support::Refused(w) = &comp.support {
                format!("skipped: {w}")
            } else {
                "off".to_owned()
            };
            writeln!(s, "  [{}] {} -> {state}", comp.format, comp.label).ok();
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
    let plugins: Vec<_> = p
        .skipped
        .iter()
        .filter(|f| f.why == Skipped::WindowsPlugin)
        .filter_map(|f| f.path.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .collect();
    if !plugins.is_empty() {
        writeln!(s, "  Windows plugins, not loaded: {}", plugins.join(", ")).ok();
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
