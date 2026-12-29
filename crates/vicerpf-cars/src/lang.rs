//! The text tables of a language archive (`data.rpf/data/lang/<language>_final.rpf`).
//!
//! Autoport: only `tables` of vicerpf's lang.rs, on entries the caller reads (vicerpf opens the
//! archive itself); the PO export and import are left out.

use crate::texttable;
use anyhow::{ensure, Context, Result};
use std::collections::BTreeMap;

/// The archive path of a language (`american`, or `american_final.rpf`) under the title's folder.
pub fn archive(language: &str) -> String {
    let name = language.strip_suffix(".rpf").unwrap_or(language);
    let name = if name.ends_with("_final") { name.to_string() } else { format!("{name}_final") };
    format!("data.rpf/data/lang/{name}.rpf")
}

/// Every text table of a language: table name -> (label hash, text), in name order. `entries` are the
/// archive's entries, each by its name, with its decoded bytes.
pub fn tables(entries: impl IntoIterator<Item = (String, Vec<u8>)>) -> Result<BTreeMap<String, Vec<(u32, String)>>> {
    let mut out = BTreeMap::new();
    for (name, d) in entries {
        if !texttable::is_table(&d) {
            continue;
        }
        if let Some(texts) = texttable::entries(&d).with_context(|| name.clone())? {
            out.insert(name, texts);
        }
    }
    ensure!(!out.is_empty(), "the language archive holds no text tables");
    Ok(out)
}
