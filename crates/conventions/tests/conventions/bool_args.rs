//! A choice is passed to a function of the workspace as a named value, never as a literal `true` or `false`:
//! `set_corner(v, at, b, Corner::Box)` says what it picks where `set_corner(v, at, b, true)` does not. A computed
//! condition (`entry(.., as_file)`) is no literal and passes. Functions from elsewhere, such as
//! `OpenOptions::create(true)`, take a bool by their own design and are not checked.

use std::collections::BTreeSet;

use syn::{
    Expr, ExprCall, ExprMethodCall, ImplItemFn, ItemFn, ItemImpl, ItemMod, Signature, TraitItemFn,
    spanned::Spanned,
    visit::{self, Visit},
};

use super::support::is_test;

/// The workspace's functions that take a `bool`.
#[derive(Default)]
struct Takers {
    /// Free functions, by name.
    functions: BTreeSet<String>,
    /// Methods and associated functions, by name.
    methods: BTreeSet<String>,
    /// Associated functions, as `Type::name`.
    associated: BTreeSet<String>,
    /// The type of the impl being read.
    within: Option<String>,
}

/// Whether one of the parameters of `sig` is a `bool`.
fn takes_bool(sig: &Signature) -> bool {
    sig.inputs.iter().any(|input| {
        matches!(input, syn::FnArg::Typed(t) if matches!(&*t.ty, syn::Type::Path(p) if p.path.is_ident("bool")))
    })
}

impl<'ast> Visit<'ast> for Takers {
    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        if !is_test(&item.attrs) && takes_bool(&item.sig) {
            self.functions.insert(item.sig.ident.to_string());
        }
    }

    fn visit_item_impl(&mut self, item: &'ast ItemImpl) {
        if is_test(&item.attrs) {
            return;
        }
        self.within = match &*item.self_ty {
            syn::Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        visit::visit_item_impl(self, item);
        self.within = None;
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if is_test(&item.attrs) || !takes_bool(&item.sig) {
            return;
        }
        let name = item.sig.ident.to_string();
        if let Some(ty) = &self.within {
            self.associated.insert(format!("{ty}::{name}"));
        }
        self.methods.insert(name);
    }

    fn visit_trait_item_fn(&mut self, item: &'ast TraitItemFn) {
        if takes_bool(&item.sig) {
            self.methods.insert(item.sig.ident.to_string());
        }
    }

    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }
}

/// Is a literal `true` or `false` in `e`, directly or in a tuple, an array or a reference? A nested call is checked
/// on its own.
fn has_bare_bool(e: &Expr) -> bool {
    match e {
        Expr::Tuple(t) => t.elems.iter().any(has_bare_bool),
        Expr::Array(a) => a.elems.iter().any(has_bare_bool),
        Expr::Reference(r) => has_bare_bool(&r.expr),
        Expr::Lit(l) => matches!(l.lit, syn::Lit::Bool(_)),
        _ => false,
    }
}

/// The lines that pass a literal bool to one of the takers.
struct BareBools<'a> {
    takers: &'a Takers,
    found: Vec<usize>,
}

impl BareBools<'_> {
    /// Whether `path` calls a function of the workspace that takes a bool. A tuple struct or a variant, such as
    /// `Some(true)`, names its value.
    fn calls_taker(&self, path: &syn::Path) -> bool {
        let names: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
        let Some((name, before)) = names.split_last() else {
            return false;
        };
        if name.starts_with(char::is_uppercase) {
            return false;
        }
        match before.last() {
            Some(owner) if owner == "Self" => self.takers.methods.contains(name),
            Some(owner) if owner.starts_with(char::is_uppercase) => {
                self.takers.associated.contains(&format!("{owner}::{name}"))
            }
            _ => self.takers.functions.contains(name),
        }
    }
}

impl<'ast> Visit<'ast> for BareBools<'_> {
    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(p) = &*call.func
            && self.calls_taker(&p.path)
            && call.args.iter().any(has_bare_bool)
        {
            self.found.push(call.span().start().line);
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast ExprMethodCall) {
        if self.takers.methods.contains(&call.method.to_string())
            && call.args.iter().any(has_bare_bool)
        {
            self.found.push(call.method.span().start().line);
        }
        visit::visit_expr_method_call(self, call);
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        if !is_test(&item.attrs) {
            visit::visit_item_fn(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if !is_test(&item.attrs) {
            visit::visit_impl_item_fn(self, item);
        }
    }

    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }
}

/// Each `file:line` of `sources` that passes a literal bool to a function of `sources`.
fn bare_bools(sources: &[(String, String)]) -> Vec<String> {
    let files: Vec<(&String, syn::File)> = sources
        .iter()
        .map(|(file, text)| (file, syn::parse_file(text).unwrap()))
        .collect();
    let mut takers = Takers::default();
    for (_, parsed) in &files {
        takers.visit_file(parsed);
    }
    let mut found = Vec::new();
    for (file, parsed) in &files {
        let mut bools = BareBools {
            takers: &takers,
            found: Vec::new(),
        };
        bools.visit_file(parsed);
        found.extend(bools.found.into_iter().map(|line| format!("{file}:{line}")));
    }
    found
}

#[test]
fn a_choice_is_passed_as_a_named_value() {
    let sources: Vec<(String, String)> = super::support::all_sources()
        .into_iter()
        .filter(|(file, _)| !super::support::is_test_file(file))
        .collect();
    let bare = bare_bools(&sources);
    assert!(
        bare.is_empty(),
        "calls that pass a literal bool, name the choice with an enum instead:\n{}",
        bare.join("\n")
    );
}

#[test]
fn a_literal_bool_to_a_function_of_the_workspace_is_found() {
    let source = "fn set(on: bool) {}\nstruct Page;\nimpl Page { fn toggle(&self, on: bool) {} \
                  fn new(on: bool) -> Self { Self } }\n\
                  fn a(p: Page, on: bool) {\n    set(true);\n    set(on);\n    p.toggle(false);\n    \
                  Page::new(true);\n    AtomicBool::new(false);\n    Some(true);\n    \
                  std::fs::OpenOptions::new().create(true);\n}\n";
    assert_eq!(
        bare_bools(&[("a.rs".to_owned(), source.to_owned())]),
        ["a.rs:5", "a.rs:7", "a.rs:8"]
    );
}
