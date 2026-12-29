//! The add-ons the player owns: [`FILE`] in the data folder, a JSON array of model ids.
//!
//! The package's script (`spawn_menu.rs`) records each add-on the player drives under
//! [`STORAGE_KEY`] in its `vise.storage` file, `<scripts>/.data/autoport.json`; each start adds
//! those to [`FILE`]. A pack turned off that adds an owned car stays loaded but hidden
//! (`plan::Order::keep_owned`), so a save holding that car finds its model. Removing an id from
//! both files lets its pack go.

use std::collections::BTreeSet;
use std::path::Path;

use crate::files::{Changes, Files, Op};

pub const FILE: &str = "owned.json";
/// The key the script keeps its list under.
pub const STORAGE_KEY: &str = "owned";
/// The script's storage file under VISE's scripts folder (`vise.d.luau` `ViseStorageApi`: a
/// package's entry stores in `.data/<package id>.json`).
#[must_use]
pub fn storage_file(scripts: &Path) -> std::path::PathBuf {
    scripts
        .join(".data")
        .join(format!("{}.json", crate::vise::ID))
}

/// The ids in a JSON array, or under `key` in an object; none when it is neither.
fn ids(text: &str, key: Option<&str>) -> BTreeSet<String> {
    let v: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .unwrap_or(serde_json::Value::Null);
    let list = key.map_or(&v, |k| &v[k]);
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// [`FILE`] in `data` with the ids the script recorded in `storage` added, and the file rewritten
/// when that adds one.
#[must_use]
pub fn update(
    files: &dyn Files,
    data: &Path,
    storage: Option<&Path>,
) -> (BTreeSet<String>, Changes) {
    let file = data.join(FILE);
    let mut owned = ids(&files.read_string(&file).unwrap_or_default(), None);
    let before = owned.len();
    if let Some(s) = storage {
        owned.extend(ids(
            &files.read_string(s).unwrap_or_default(),
            Some(STORAGE_KEY),
        ));
    }
    let mut changes = Changes::default();
    if owned.len() != before {
        let text = serde_json::to_string_pretty(&owned).unwrap_or_default();
        changes.ops.push(Op::Write {
            at: file,
            bytes: (text + "\n").into_bytes().into(),
        });
    }
    (owned, changes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{Host, Memory};

    #[test]
    fn adds_what_the_script_recorded() {
        let host = Memory::new();
        let dir = Path::new("data");
        let scripts = Path::new("scripts");
        let (owned, changes) = update(&host, dir, None);
        assert!(owned.is_empty() && changes.is_empty());

        let storage = storage_file(scripts);
        host.put(&storage, br#"{"owned":["leon"],"other":1}"#.as_slice());
        host.put(&dir.join(FILE), br#"["golfgti"]"#.as_slice());
        let (owned, changes) = update(&host, dir, Some(&storage));
        assert_eq!(owned, BTreeSet::from(["golfgti".into(), "leon".into()]));
        host.apply(&changes).unwrap();
        assert_eq!(
            ids(&host.read_string(&dir.join(FILE)).unwrap(), None),
            owned
        );
    }
}
