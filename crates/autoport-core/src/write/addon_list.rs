//! VISE's add-on list, `VehicleForge/addons.tsv` under a local application data folder.
//!
//! A row is `id`, the id's name hash as 16 lowercase hex digits, and the shown name,
//! tab-separated. VISE's menu reads only this file, and Vehicle Forge writes it too, so Autoport
//! merges: its rows from the last start go, rows of others stay, the add-ons loaded now are put in.
//! The folder is `%LOCALAPPDATA%` on Windows; `PengVIn`'s port of VISE reads it from VISE's data
//! folder, `.pengvin/data/vise/` (its README).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::error::{FileError, at};
use crate::files::{Host, Op};
use crate::hash::name_hash;
use crate::vise::valid;

/// The folder under the local application data folder, and the file in it.
pub const FOLDER: &str = "VehicleForge";
pub const FILE: &str = "addons.tsv";
/// Read only while [`FOLDER`]'s file is absent.
pub const LEGACY_FOLDER: &str = "VehicleSDKStudio";
/// The ids put in the list at the last start, one a line, in `Autoport`' data folder.
pub const WRITTEN: &str = "addons-written.txt";
/// The most rows the menu keeps.
pub const MAX_ROWS: usize = 256;
/// The longest shown name the menu takes, in bytes.
pub const MAX_NAME: usize = 400;

/// A new model that loaded, the name players see when the pack gives one, and the pack's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Addon {
    pub id: String,
    pub shown: Option<String>,
    pub pack: String,
}

impl Addon {
    /// The name for the menu: the shown name without control characters, cut to [`MAX_NAME`]
    /// bytes, or the id when that leaves nothing.
    #[must_use]
    pub fn name(&self) -> String {
        let mut name = String::new();
        for c in self.shown.as_deref().unwrap_or_default().chars() {
            if c.is_control() {
                continue;
            }
            if name.len() + c.len_utf8() > MAX_NAME {
                break;
            }
            name.push(c);
        }
        let name = name.trim();
        if name.is_empty() {
            self.id.clone()
        } else {
            name.to_owned()
        }
    }
}

/// The merged list, and the ids left out of it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Merged {
    pub text: String,
    /// The ids put in, to remove at the next start.
    pub ours: Vec<String>,
    /// Ids the menu would drop: not `[a-z0-9_]`, longer than 48 bytes, or past 256 rows.
    pub left_out: Vec<String>,
}

/// `existing` (the current file, or the legacy one when it is absent) without the rows of
/// `before` (the ids put in at the last start), and a row for each of `added`.
#[must_use]
pub fn merge(existing: &str, before: &BTreeSet<String>, added: &[Addon]) -> Merged {
    let mut out = Merged::default();
    let adding: BTreeSet<&str> = added.iter().map(|a| a.id.as_str()).collect();
    let mut rows: Vec<String> = crate::text::filled_lines(existing)
        .filter(|l| {
            let id = l.split('\t').next().unwrap_or_default();
            !before.contains(id) && !adding.contains(id)
        })
        .map(str::to_owned)
        .collect();
    let mut seen = BTreeSet::new();
    for a in added {
        let id = &a.id;
        if !seen.insert(id.as_str()) {
            continue;
        }
        if !valid(id) || rows.len() >= MAX_ROWS {
            out.left_out.push(id.clone());
            continue;
        }
        rows.push(format!("{id}\t{:016x}\t{}", name_hash(id), a.name()));
        out.ours.push(id.clone());
    }
    out.text = rows.iter().flat_map(|r| [r.as_str(), "\n"]).collect();
    out
}

#[derive(Debug, PartialEq, Eq)]
pub struct Updated {
    pub list: PathBuf,
    /// How many of its rows are `Autoport`'.
    pub ours: usize,
    /// Ids not put in ([`Merged::left_out`]).
    pub left_out: Vec<String>,
}

impl Updated {
    /// A line for the log, and a warning for each id left out.
    #[must_use]
    pub fn report(&self) -> (String, Vec<String>) {
        let line = format!(
            "VISE add-on list {}: {} of ours",
            self.list.display(),
            self.ours
        );
        let warnings = self
            .left_out
            .iter()
            .map(|id| {
                format!(
                    "{id}: not put in VISE's add-on list (ids are [a-z0-9_], at most {MAX_ROWS} rows)"
                )
            })
            .collect();
        (line, warnings)
    }
}

/// Where the list and its record are.
#[derive(Debug, Clone, Copy)]
pub struct Folders<'a> {
    /// The folder the list is under (`%LOCALAPPDATA%`).
    pub local: &'a Path,
    /// Autoport's data folder, with the record of the rows it put there ([`WRITTEN`]).
    pub data: &'a Path,
}

/// Puts `added` in the list under `folders.local` and takes out the rows put there at the last start,
/// which [`WRITTEN`] in `folders.data` records. `None` when there was nothing to put in or take out.
///
/// # Errors
/// The list or the record can't be read or written. VISE reads the legacy file only while the
/// current one is absent, and a read error does not fall back: neither does this.
pub fn update(
    host: &dyn Host,
    folders: Folders<'_>,
    added: &[Addon],
) -> Result<Option<Updated>, FileError> {
    let Folders { local, data } = folders;
    let written = data.join(WRITTEN);
    let before: BTreeSet<String> =
        crate::text::filled_lines(&host.read_string(&written).unwrap_or_default())
            .map(str::to_owned)
            .collect();
    if added.is_empty() && before.is_empty() {
        return Ok(None);
    }
    let list = local.join(FOLDER).join(FILE);
    let listed = host.exists(&list);
    let existing = if listed {
        host.read_string(&list).map_err(at(&list))?
    } else {
        host.read_string(&local.join(LEGACY_FOLDER).join(FILE))
            .unwrap_or_default()
    };
    let m = merge(&existing, &before, added);
    if m.text != existing || !listed {
        crate::files::write(host, &list, m.text.as_bytes())?;
    }
    if m.ours.is_empty() {
        crate::files::apply(host, &written, vec![Op::Remove(written.clone())]).ok();
    } else {
        crate::files::write(host, &written, m.ours.join("\n") + "\n")?;
    }
    Ok(Some(Updated {
        list,
        ours: m.ours.len(),
        left_out: m.left_out,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Files as _;

    fn add(id: &str, shown: Option<&str>) -> Addon {
        Addon {
            id: id.into(),
            shown: shown.map(Into::into),
            pack: "p.zip".into(),
        }
    }

    #[test]
    fn the_hash_is_vise_s_and_the_name_the_shown_one() {
        // VISE's validated reference add-on
        let m = merge("", &BTreeSet::new(), &[add("forge_kestrel", None)]);
        assert_eq!(m.text, "forge_kestrel\tb9b296cd940e3afe\tforge_kestrel\n");
        let m = merge("", &BTreeSet::new(), &[add("leon", Some(" SEAT\tLeon "))]);
        assert!(m.text.ends_with("\tSEATLeon\n"), "{}", m.text);
        assert_eq!(add("x", Some(&"é".repeat(MAX_NAME))).name().len(), MAX_NAME);
        assert_eq!(add("x", Some("\n")).name(), "x");
    }

    #[test]
    fn keeps_others_rows_and_replaces_its_own() {
        let existing =
            "forge_kestrel\tb9b296cd940e3afe\tForge Kestrel\nold\t0000000000000000\told\n";
        let before = BTreeSet::from(["old".to_owned()]);
        let m = merge(
            existing,
            &before,
            &[
                add("elegy2v", None),
                add("Bad-Id", None),
                add("elegy2v", None),
            ],
        );
        let ids: Vec<&str> = m
            .text
            .lines()
            .map(|l| l.split('\t').next().unwrap_or_default())
            .collect();
        assert_eq!(ids, ["forge_kestrel", "elegy2v"]);
        assert_eq!(m.ours, ["elegy2v"]);
        assert_eq!(m.left_out, ["Bad-Id"]);
        // nothing loaded: its rows go, the others stay
        let m = merge(&m.text, &m.ours.iter().cloned().collect(), &[]);
        assert_eq!(m.text, "forge_kestrel\tb9b296cd940e3afe\tForge Kestrel\n");
    }

    #[test]
    fn stops_at_the_menu_s_limit() {
        let full = "v\t0\tv\n".repeat(MAX_ROWS);
        let m = merge(&full, &BTreeSet::new(), &[add("mine", None)]);
        assert_eq!(m.left_out, ["mine"]);
        assert_eq!(m.ours, Vec::<String>::new());
    }

    #[test]
    fn updates_the_file_and_its_record() {
        let host = crate::files::Memory::new();
        let (local, data) = (PathBuf::from("local"), PathBuf::from("data"));
        let forge = "forge_kestrel\tb9b296cd940e3afe\tForge Kestrel\n";
        host.put(&local.join(LEGACY_FOLDER).join(FILE), forge);
        let list = local.join(FOLDER).join(FILE);

        // nothing to list and nothing listed before: no file made, the legacy one still read
        assert_eq!(
            update(
                &host,
                Folders {
                    local: &local,
                    data: &data
                },
                &[]
            )
            .unwrap(),
            None
        );
        assert!(!host.exists(&list));

        // the legacy rows are carried over, since the new file hides them
        let u = update(
            &host,
            Folders {
                local: &local,
                data: &data,
            },
            &[add("elegy2v", Some("Elegy"))],
        )
        .unwrap();
        assert_eq!(u.map(|u| u.ours), Some(1));
        let text = host.read_string(&list).unwrap();
        assert!(
            text.starts_with(forge) && text.ends_with("\tElegy\n"),
            "{text}"
        );

        // unloaded: its row goes, Vehicle Forge's stays
        update(
            &host,
            Folders {
                local: &local,
                data: &data,
            },
            &[],
        )
        .unwrap();
        assert_eq!(host.read_string(&list).unwrap(), forge);
        assert!(!host.exists(&data.join(WRITTEN)));
    }
}
