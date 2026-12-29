//! No two fieldless enums of the workspace have the same variants: one set of labels is one enum, which the command
//! line, the mods and the core share. An enum whose variants carry values may share names with another.

use std::collections::{BTreeMap, btree_map::Entry};

/// The fieldless enums of `items` and of their inline modules, each as its sorted variants and `file: name`.
fn fieldless(file: &str, items: &[syn::Item], found: &mut Vec<(Vec<String>, String)>) {
    for item in items {
        if let syn::Item::Mod(m) = item
            && let Some((_, inner)) = &m.content
        {
            fieldless(file, inner, found);
        }
        let syn::Item::Enum(e) = item else { continue };
        if !e
            .variants
            .iter()
            .all(|v| matches!(v.fields, syn::Fields::Unit))
        {
            continue;
        }
        let mut variants: Vec<String> = e.variants.iter().map(|v| v.ident.to_string()).collect();
        variants.sort();
        found.push((variants, format!("{file}: {}", e.ident)));
    }
}

/// Each pair of enums of `sources` with the same variants, as text.
fn duplicates(sources: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (file, text) in sources {
        fieldless(file, &syn::parse_file(text).unwrap().items, &mut found);
    }
    let mut seen: BTreeMap<Vec<String>, String> = BTreeMap::new();
    let mut twice = Vec::new();
    for (variants, at) in found {
        match seen.entry(variants) {
            Entry::Occupied(first) => twice.push(format!("`{}` and `{at}`", first.get())),
            Entry::Vacant(slot) => {
                slot.insert(at);
            }
        }
    }
    twice
}

#[test]
fn no_two_fieldless_enums_have_the_same_variants() {
    let twice = duplicates(&super::support::all_sources());
    assert!(
        twice.is_empty(),
        "one enum for one set of variants: {twice:#?}"
    );
}

#[test]
fn the_same_variants_in_another_order_are_found() {
    let a = "enum Fit { Keep, Wheels }\nenum Value { Keep(u8), Wheels }".to_owned();
    let b = "mod m { enum Placing { Wheels, Keep } }".to_owned();
    assert_eq!(
        duplicates(&[("a.rs".to_owned(), a), ("b.rs".to_owned(), b)]),
        ["`a.rs: Fit` and `b.rs: Placing`"]
    );
}
