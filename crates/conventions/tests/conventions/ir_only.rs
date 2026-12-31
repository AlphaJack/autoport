//! The writers take what they write from the car IR (`autoport_core::ir`), never from the read side: no writer of
//! `crates/autoport-core/src/write/` names a module of [`READ_SIDE`] (the packs' own files and formats, the load
//! plan, the components, what drives a start), in a `use`, a path or a macro. Every other module of the core is
//! theirs to use: the IR, the files, the hashes, the names, the text and XML helpers.
//!
//! [`NOT_YET`] lists the writers that still read the read side, as each did before the IR took its input. It only
//! shrinks: a writer that reads a module it does not list fails, and so does an entry no longer needed.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{TokenStream, TokenTree};
use syn::{
    ItemFn, ItemMod, ItemUse, Macro, Path, UseTree,
    visit::{self, Visit},
};

use super::support::{all_sources, is_test, is_test_file};

/// The writers, by where their sources are.
const WRITERS: [&str; 2] = [
    "crates/autoport-core/src/write/",
    "crates/autoport-core/src/write.rs",
];

/// The core's read side, by module.
const READ_SIDE: [&str; 6] = ["load", "model", "plan", "read", "report", "session"];

/// Writers that still read the read side (their builders are not yet on the IR), and the modules each reads.
const NOT_YET: &[(&str, &[&str])] = &[
    (
        "crates/autoport-core/src/write/apply.rs",
        &["model", "read"],
    ),
    ("crates/autoport-core/src/write/bikepack.rs", &["read"]),
    ("crates/autoport-core/src/write/carcopy.rs", &["read"]),
    (
        "crates/autoport-core/src/write/carcopy/labels.rs",
        &["read"],
    ),
    (
        "crates/autoport-core/src/write/carcopy/staging.rs",
        &["read"],
    ),
    ("crates/autoport-core/src/write/catalogue.rs", &["read"]),
    (
        "crates/autoport-core/src/write/catalogue/cloning.rs",
        &["read"],
    ),
    (
        "crates/autoport-core/src/write/catalogue/errors.rs",
        &["read"],
    ),
    (
        "crates/autoport-core/src/write/copies.rs",
        &["model", "plan", "read"],
    ),
    (
        "crates/autoport-core/src/write/copies/lncar.rs",
        &["model", "read"],
    ),
    (
        "crates/autoport-core/src/write/copies/sources.rs",
        &["model", "read"],
    ),
    ("crates/autoport-core/src/write/czft.rs", &["read"]),
    (
        "crates/autoport-core/src/write/entries.rs",
        &["model", "read"],
    ),
    ("crates/autoport-core/src/write/forge.rs", &["read"]),
    (
        "crates/autoport-core/src/write/from_game.rs",
        &["model", "plan", "read"],
    ),
    (
        "crates/autoport-core/src/write/from_game/fixes.rs",
        &["model", "read"],
    ),
    ("crates/autoport-core/src/write/gameconfig.rs", &["read"]),
    (
        "crates/autoport-core/src/write/metadata.rs",
        &["model", "plan", "read"],
    ),
    ("crates/autoport-core/src/write/multivia.rs", &["read"]),
    (
        "crates/autoport-core/src/write/overlay.rs",
        &["model", "read"],
    ),
    (
        "crates/autoport-core/src/write/package.rs",
        &["model", "plan", "read"],
    ),
    ("crates/autoport-core/src/write/ranges.rs", &["read"]),
    (
        "crates/autoport-core/src/write/rebuild.rs",
        &["model", "read"],
    ),
    (
        "crates/autoport-core/src/write/rebuild/edited.rs",
        &["read"],
    ),
    (
        "crates/autoport-core/src/write/rebuild/errors.rs",
        &["read"],
    ),
    ("crates/autoport-core/src/write/s21build.rs", &["read"]),
    (
        "crates/autoport-core/src/write/s21cars.rs",
        &["model", "read"],
    ),
    (
        "crates/autoport-core/src/write/tables.rs",
        &["model", "plan", "read"],
    ),
    (
        "crates/autoport-core/src/write/valet.rs",
        &["model", "plan", "read"],
    ),
];

/// The modules of the crate a source names: `crate::<module>` in its paths, uses and macro bodies.
#[derive(Default)]
struct Reached(BTreeSet<String>);

impl Reached {
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        for (i, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Group(g) => self.tokens(g.stream()),
                TokenTree::Ident(id) if id == "crate" => {
                    if let (
                        Some(TokenTree::Punct(a)),
                        Some(TokenTree::Punct(b)),
                        Some(TokenTree::Ident(module)),
                    ) = (tokens.get(i + 1), tokens.get(i + 2), tokens.get(i + 3))
                        && a.as_char() == ':'
                        && b.as_char() == ':'
                    {
                        self.0.insert(module.to_string());
                    }
                }
                _ => {}
            }
        }
    }
}

/// The first module below `crate` that `tree` names, one per item of a group.
fn used(tree: &UseTree, out: &mut BTreeSet<String>) {
    let UseTree::Path(root) = tree else {
        return;
    };
    if root.ident != "crate" {
        return;
    }
    let mut name = |t: &UseTree| match t {
        UseTree::Path(p) => {
            out.insert(p.ident.to_string());
        }
        UseTree::Name(n) => {
            out.insert(n.ident.to_string());
        }
        UseTree::Rename(r) => {
            out.insert(r.ident.to_string());
        }
        UseTree::Glob(_) | UseTree::Group(_) => {}
    };
    match &*root.tree {
        UseTree::Group(g) => g.items.iter().for_each(&mut name),
        t => name(t),
    }
}

impl<'ast> Visit<'ast> for Reached {
    fn visit_path(&mut self, path: &'ast Path) {
        let mut segments = path.segments.iter();
        if let (Some(first), Some(module)) = (segments.next(), segments.next())
            && first.ident == "crate"
        {
            self.0.insert(module.ident.to_string());
        }
        visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        used(&item.tree, &mut self.0);
    }

    fn visit_macro(&mut self, mac: &'ast Macro) {
        self.tokens(mac.tokens.clone());
        visit::visit_macro(self, mac);
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        if !is_test(&item.attrs) {
            visit::visit_item_fn(self, item);
        }
    }

    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }
}

/// The read-side modules `source` names outside its tests.
fn read_side(source: &str) -> BTreeSet<String> {
    let mut reached = Reached::default();
    reached.visit_file(&syn::parse_file(source).unwrap());
    reached
        .0
        .into_iter()
        .filter(|m| READ_SIDE.contains(&m.as_str()))
        .collect()
}

#[test]
fn writers_take_their_input_from_the_ir() {
    let listed: BTreeMap<&str, BTreeSet<&str>> = NOT_YET
        .iter()
        .map(|(file, modules)| (*file, modules.iter().copied().collect()))
        .collect();
    let mut found = Vec::new();
    let mut stale = Vec::new();
    let mut seen = BTreeSet::new();
    for (file, source) in all_sources() {
        if !WRITERS.iter().any(|w| file.starts_with(w)) || is_test_file(&file) {
            continue;
        }
        let reads = read_side(&source);
        let allowed = listed.get(file.as_str()).cloned().unwrap_or_default();
        found.extend(
            (reads.iter())
                .filter(|m| !allowed.contains(m.as_str()))
                .map(|m| format!("{file}: crate::{m}")),
        );
        stale.extend(
            (allowed.iter())
                .filter(|m| !reads.contains(**m))
                .map(|m| format!("{file}: crate::{m}")),
        );
        seen.insert(file);
    }
    stale.extend(
        (listed.keys())
            .filter(|f| !seen.contains(**f))
            .map(|f| format!("{f}: no such writer")),
    );
    assert!(
        found.is_empty(),
        "a writer reads the read side; take it from the car IR (`crate::ir`) instead:\n{}",
        found.join("\n")
    );
    assert!(
        stale.is_empty(),
        "NOT_YET lists what its writer no longer reads: take it off:\n{}",
        stale.join("\n")
    );
}

#[test]
fn the_read_side_is_found_in_uses_paths_and_macros() {
    let source = "use crate::{hash, read::game};\nuse crate::model::Pack;\n\
                  fn f() { let x = crate::plan::plan(&[]); g!(crate::session::open); }\n\
                  #[cfg(test)]\nmod tests { use crate::load::load_packs; }\n\
                  fn h() -> crate::ir::Car { todo!() }";
    let found: Vec<String> = read_side(source).into_iter().collect();
    assert_eq!(found, ["model", "plan", "read", "session"]);
}
