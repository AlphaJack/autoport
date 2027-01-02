//! Stock entries vise-vfs serves under new keys or names: `entries/entries.json`
//! (`vise.stock_entries.v1`, `plugins/vise-vfs/README.md`, "Stock entries under new keys").
//!
//! A new car's sheets are the donor's under the car's names (`<name>_vehicleinfostr`, the names a
//! register clone's `sheets` give the model), with a diff where they name the car; its other new
//! entries (ray-tracing trees) are the donor's under new keys. The package ships the diffs, not the
//! game's bytes.

/// The package folder vise-vfs reads the entries from, its manifest and its schema.
pub const ENTRIES_DIR: &str = "entries";
pub const ENTRIES_MANIFEST: &str = "entries.json";
const ENTRIES_SCHEMA: &str = "vise.stock_entries.v1";
/// vise-vfs's most entries in one manifest.
pub const MAX_ENTRIES: usize = 256;

/// What a new entry is served as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewKey {
    /// A new asset by number (`addon/0x<key>.<ext>`): for types looked up by a 64-bit number.
    Key(u64),
    /// A new asset by name (`addon/<name>.<ext>`): a sheet (`.zmt`) is looked up by a 32-bit
    /// hash of its name, so it needs one.
    Name(String),
}

/// A stock entry served as a new one.
///
/// The entry `from` of `file`'s nested archive `archive` (0: the file's own), of the type `ext`,
/// with the changes of the `S21DIFF1` file `diff` (a path under [`ENTRIES_DIR`]) when it has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub key: NewKey,
    pub ext: String,
    pub from: u64,
    pub file: String,
    pub archive: u64,
    pub diff: Option<String>,
}

/// The manifest of `entries`, described as `description`; none when there are none (vise-vfs
/// rejects an empty list) or more than [`MAX_ENTRIES`].
#[must_use]
pub fn entries_manifest(entries: &[NewEntry], description: &str) -> Option<Vec<u8>> {
    if entries.is_empty() || entries.len() > MAX_ENTRIES {
        return None;
    }
    let list: Vec<serde_json::Value> = entries
        .iter()
        .map(|e| {
            let mut row = serde_json::Map::new();
            match &e.key {
                NewKey::Key(k) => row.insert("key".to_owned(), format!("0x{k:016x}").into()),
                NewKey::Name(n) => row.insert("name".to_owned(), n.clone().into()),
            };
            row.insert("ext".to_owned(), e.ext.clone().into());
            row.insert("from".to_owned(), format!("0x{:016x}", e.from).into());
            row.insert("file".to_owned(), e.file.clone().into());
            if e.archive != 0 {
                row.insert("archive".to_owned(), format!("0x{:016x}", e.archive).into());
            }
            if let Some(d) = &e.diff {
                row.insert("diff".to_owned(), d.clone().into());
            }
            serde_json::Value::Object(row)
        })
        .collect();
    let mut json = serde_json::Map::new();
    json.insert("schema".to_owned(), ENTRIES_SCHEMA.into());
    json.insert("description".to_owned(), description.into());
    json.insert("entries".to_owned(), list.into());
    Some(serde_json::Value::Object(json).to_string().into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_by_name_and_by_key() {
        let sheet = NewEntry {
            key: NewKey::Name("mine_vehicleinfostr".into()),
            ext: "zmt".into(),
            from: 0x12,
            file: "packs.rpf".into(),
            archive: 0x34,
            diff: Some("mine_vehicleinfostr.s21diff".into()),
        };
        let tree = NewEntry {
            key: NewKey::Key(0x56),
            ext: "zbft".into(),
            from: 0x78,
            file: "a.rpf".into(),
            archive: 0,
            diff: None,
        };
        let json: serde_json::Value =
            serde_json::from_slice(&entries_manifest(&[sheet, tree], "d").unwrap()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({
                "schema": "vise.stock_entries.v1",
                "description": "d",
                "entries": [
                    { "name": "mine_vehicleinfostr", "ext": "zmt", "from": "0x0000000000000012",
                      "file": "packs.rpf", "archive": "0x0000000000000034",
                      "diff": "mine_vehicleinfostr.s21diff" },
                    { "key": "0x0000000000000056", "ext": "zbft", "from": "0x0000000000000078",
                      "file": "a.rpf" }
                ]
            })
        );
        assert_eq!(entries_manifest(&[], "d"), None);
    }
}
