//! Vehicle Forge package updates (the Lamborghini Revuelto's C69, `ir::forge_update`) paired with
//! the packages they update.
//!
//! An update's package (C41) is the one among the packs whose car has the update's model name
//! and whose files are those the update's manifest names by SHA-256 (`old`). The update's own car
//! is set aside; its models are read over the package's car (`copies/sources.rs`).
//!
//! The package's prepared install is checked too (`read/forge/package.rs`): its audio metadata (kept, served whole) and the
//! update's XOR patches of the variant Autoport reads, each result checked against the manifest's
//! `new`. What those patches change (the catalogue and handling rows of the car) is left out with
//! the rest of the prepared install: the car copy builds those rows. FORMATS.md -> "Vehicle Forge".

use autoport_ir::files::Files;
use autoport_ir::ir::forge_update::{ForgeUpdate, Variant};
use autoport_ir::log;
use autoport_read::model::{Component, Pack, Refusal, Support};
use autoport_read::read::forge::package::check;

/// The packages updates are known for, by car: what to put in cars/ for one.
const KNOWN: [(&str, &str); 1] = [(
    "lamborghini_revuelto_workshop_gta5",
    "the Lamborghini Revuelto add-on C41",
)];

/// Whether `c` is a package an update may be for: a waiting car of that name, no update itself.
fn candidate(c: &Component, model: &str) -> bool {
    let named = c.copy.as_ref().is_some_and(|copy| copy.name == model);
    named && c.update.is_none() && c.updated.is_none() && matches!(c.support, Support::Planned(_))
}

/// The package of `packs` that `u` updates (its pack and component), and the variant read.
fn base_of<'u>(
    fs: &dyn Files,
    packs: &[Pack],
    u: &'u ForgeUpdate,
) -> Option<((usize, usize), &'u Variant)> {
    for (p, pack) in packs.iter().enumerate() {
        for (i, c) in pack.components.iter().enumerate() {
            if !candidate(c, &u.model) {
                continue;
            }
            match check(fs, c, u) {
                Ok(v) => return Some(((p, i), v)),
                Err(e) => tracing::warn!(
                    car = u.model.as_str(),
                    reason = %e,
                    "{} / {}: not the package the update is for",
                    pack.id,
                    c.label
                ),
            }
        }
    }
    None
}

/// What to put in cars/ for an update of `model`.
fn needed(model: &str) -> String {
    KNOWN.iter().find(|(m, _)| *m == model).map_or_else(
        || format!("the package of {model} it updates"),
        |(_, base)| (*base).to_owned(),
    )
}

/// What the update `u` changes that the car copy leaves out, in the variant `v`.
fn left_out(u: &ForgeUpdate, v: &Variant) {
    let lamps = if v.lamps_added.is_empty() {
        String::new()
    } else {
        format!(" (lamps added: {})", v.lamps_added.join(", "))
    };
    tracing::warn!(
        car = u.model.as_str(),
        reason = "the car copy builds the car's catalogue and handling rows, so of the update's lamp edits only those in its models load; to carry them, the patched catalogue's and handling's rows of the car would be read as row changes and set in the copy's rows",
        "{}: the update's patched catalogue and handling{lamps} left out",
        v.name
    );
}

/// Pairs each waiting update of `packs` with the package it updates: the update is set aside and
/// its models go over that package's car. An update with none is refused.
pub fn pair(fs: &dyn Files, packs: &mut [Pack]) {
    let updates: Vec<(usize, usize)> = (packs.iter().enumerate())
        .flat_map(|(p, pack)| {
            (pack.components.iter().enumerate())
                .filter(|(_, c)| c.update.is_some() && matches!(c.support, Support::Planned(_)))
                .map(move |(i, _)| (p, i))
        })
        .collect();
    for (p, i) in updates {
        let Some(u) = packs[p].components[i].update.clone() else {
            continue;
        };
        let _pack = log::pack(&packs[p].id).entered();
        let Some(((bp, bi), v)) = base_of(fs, packs, &u) else {
            let why = Refusal::NoUpdateBase(needed(&u.model));
            tracing::warn!(car = u.model.as_str(), reason = %why, "not built");
            packs[p].components[i].support = Support::Refused(why);
            continue;
        };
        let by = format!("{} / {}", packs[bp].id, packs[bp].components[bi].label);
        let models = packs[p].components[i].path.clone();
        packs[p].components[i].support = Support::Refused(Refusal::Updates(by.clone()));
        let note = format!(
            "updated by {} / {}: its models read over this car's",
            packs[p].id, packs[p].components[i].label
        );
        let base = &mut packs[bp].components[bi];
        base.notes.push(note);
        base.updated = Some(models);
        tracing::info!(
            car = u.model.as_str(),
            "an update of {by}: its models load over that car's"
        );
        left_out(&u, v);
    }
}

#[cfg(test)]
mod tests;
