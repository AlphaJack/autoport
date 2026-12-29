//! No function takes two values of one type side by side, such as `offset: u64, size: u64`: a call that swaps them
//! still compiles, and reads the wrong bytes. They go in a struct with named fields, or each gets a type of its own.
//! Lifetimes do not tell two types apart. Two kinds are the exception, as their callers fix the order: the methods of
//! a trait impl, whose signatures the trait fixes, and functions of a foreign ABI such as `extern "C"`, whose
//! signatures the C side fixes.

use quote::ToTokens;
use syn::visit::{self, Visit};
use syn::{ImplItemFn, ItemFn, ItemImpl, ItemMod, Signature, TraitItemFn};

use super::support::is_test;

/// The functions with two values of one type side by side, as `line: fn name(type, type)`.
#[derive(Default)]
struct Swaps(Vec<String>);

/// The type of `ty` as text, without its lifetimes.
fn text(ty: &syn::Type) -> String {
    ty.to_token_stream()
        .to_string()
        .split(' ')
        .filter(|word| !word.starts_with('\''))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Swaps {
    fn signature(&mut self, sig: &Signature) {
        if sig.abi.is_some() {
            return;
        }
        let types: Vec<String> = sig
            .inputs
            .iter()
            .filter_map(|input| match input {
                syn::FnArg::Typed(t) => Some(text(&t.ty)),
                syn::FnArg::Receiver(_) => None,
            })
            .collect();
        if let Some(pair) = types.windows(2).find(|w| w.first() == w.get(1)) {
            self.0.push(format!(
                "{}: fn {}({})",
                sig.ident.span().start().line,
                sig.ident,
                pair.join(", ")
            ));
        }
    }
}

impl<'ast> Visit<'ast> for Swaps {
    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        if !is_test(&item.attrs) {
            self.signature(&item.sig);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast ItemImpl) {
        if item.trait_.is_none() && !is_test(&item.attrs) {
            visit::visit_item_impl(self, item);
        }
    }

    fn visit_impl_item_fn(&mut self, item: &'ast ImplItemFn) {
        if !is_test(&item.attrs) {
            self.signature(&item.sig);
        }
    }

    fn visit_trait_item_fn(&mut self, item: &'ast TraitItemFn) {
        self.signature(&item.sig);
    }

    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        if !is_test(&item.attrs) {
            visit::visit_item_mod(self, item);
        }
    }
}

fn swaps(source: &str) -> Vec<String> {
    let mut found = Swaps::default();
    found.visit_file(&syn::parse_file(source).unwrap());
    found.0
}

#[test]
fn no_function_takes_two_values_of_one_type_side_by_side() {
    let found: Vec<String> = super::support::all_sources()
        .into_iter()
        .filter(|(file, _)| !super::support::is_test_file(file))
        .flat_map(|(file, source)| {
            swaps(&source)
                .into_iter()
                .map(move |swap| format!("{file}:{swap}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "functions that take two values of one type side by side, name them with a struct or types:\n{}",
        found.join("\n")
    );
}

#[test]
fn two_values_of_one_type_are_found_whatever_their_lifetimes() {
    let source = "fn read(offset: u64, size: u64) {}\nfn find<'a>(a: &'a str, b: &str) {}\n\
                  fn apart(offset: u64, name: &str, size: u64) {}\nstruct S;\n\
                  impl S { fn cut(&self, at: usize, to: usize) {} }\nimpl Ord for S { fn max(a: S, b: S) {} }\n\
                  extern \"C\" fn info(a: *const u8, b: *const u8) {}\ntrait T { fn pair(a: u8, b: u8); }\n";
    assert_eq!(
        swaps(source),
        [
            "1: fn read(u64, u64)",
            "2: fn find(& str, & str)",
            "5: fn cut(usize, usize)",
            "8: fn pair(u8, u8)"
        ]
    );
}
