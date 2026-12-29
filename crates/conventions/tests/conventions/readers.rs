//! XML text, such as a V mod's `.meta` files and the tables as vicerpf shows them, is parsed only through
//! `autoport_core::xml`. That picks the one parser, `roxmltree`, and the helpers that walk what it read. Code elsewhere
//! that names the parser parses with its own reading of the document.

use syn::{
    ItemFn, ItemMod, ItemUse, Path,
    spanned::Spanned,
    visit::{self, Visit},
};

use super::support::is_test;

/// The parser's crate.
const PARSER: &str = "roxmltree";
/// The one module that names it.
const READER: &str = "crates/autoport-core/src/xml.rs";

/// The lines that name the parser.
#[derive(Default)]
struct Parsers(Vec<usize>);

impl<'ast> Visit<'ast> for Parsers {
    fn visit_path(&mut self, path: &'ast Path) {
        if path.segments.first().is_some_and(|s| s.ident == PARSER) {
            self.0.push(path.span().start().line);
        }
        visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        let named = match &item.tree {
            syn::UseTree::Path(p) => p.ident == PARSER,
            syn::UseTree::Name(n) => n.ident == PARSER,
            syn::UseTree::Rename(r) => r.ident == PARSER,
            syn::UseTree::Glob(_) | syn::UseTree::Group(_) => false,
        };
        if named {
            self.0.push(item.span().start().line);
        }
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

fn parsers(source: &str) -> Vec<usize> {
    let mut found = Parsers::default();
    found.visit_file(&syn::parse_file(source).unwrap());
    found.0
}

#[test]
fn xml_is_parsed_through_one_module() {
    let found: Vec<String> = super::support::all_sources()
        .into_iter()
        .filter(|(file, _)| file != READER && !super::support::is_test_file(file))
        .flat_map(|(file, source)| {
            parsers(&source)
                .into_iter()
                .map(move |line| format!("{file}:{line}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "XML parsed outside `autoport_core::xml`, call it instead:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_parser_call_is_found_outside_tests() {
    let source = "use roxmltree::Node;\nfn a(t: &str) {\n    let d = roxmltree::Document::parse(t);\n    \
                  let n: Option<roxmltree::Node<'_, '_>> = None;\n    crate::xml::parse(t);\n}\n\
                  #[cfg(test)]\nmod tests {\n    fn b() { roxmltree::Document::parse(\"<a/>\"); }\n}\n";
    assert_eq!(parsers(source), [1, 3, 4]);
}
