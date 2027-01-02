//! The core says what happened with `tracing` events (`crates/autoport-ir/src/log.rs`), not with
//! lines handed back: no `Vec<String>` field or parameter named like a log ([`NAMES`]) and no
//! `format!` pushed onto one. The files of [`NOT_YET`] still do, until their rows move to events;
//! a file that no longer does leaves the list, and none joins it.

use syn::visit::{self, Visit};

use super::support::{all_sources, is_test, is_test_file};

/// The sources of the core, in its crates.
const CORE: [&str; 5] = [
    "crates/autoport-core/src/",
    "crates/autoport-ir/src/",
    "crates/autoport-read/src/",
    "crates/autoport-runtime/src/",
    "crates/autoport-write/src/",
];

/// What a list of log lines is called.
const NAMES: [&str; 3] = ["log", "lines", "warnings"];

/// The core's files that still hand lines back.
const NOT_YET: [&str; 20] = [
    "crates/autoport-core/src/load.rs",
    "crates/autoport-core/src/load/copies.rs",
    "crates/autoport-core/src/load/copies/sources.rs",
    "crates/autoport-core/src/load/from_game.rs",
    "crates/autoport-core/src/load/from_game/fixes.rs",
    "crates/autoport-core/src/load/s21cars.rs",
    "crates/autoport-core/src/session.rs",
    "crates/autoport-read/src/read/audio.rs",
    "crates/autoport-write/src/write/audio.rs",
    "crates/autoport-write/src/write/czft.rs",
    "crates/autoport-write/src/write/engine_sound.rs",
    "crates/autoport-write/src/write/entries.rs",
    "crates/autoport-write/src/write/lncar.rs",
    "crates/autoport-write/src/write/overlay.rs",
    "crates/autoport-write/src/write/pack_script.rs",
    "crates/autoport-write/src/write/package.rs",
    "crates/autoport-write/src/write/shared.rs",
    "crates/autoport-write/src/write/tables.rs",
    "crates/autoport-write/src/write/valet.rs",
    "crates/autoport-write/src/write/valet_lamps.rs",
];

/// Whether `ty` is `Vec<String>`, or a reference to one.
fn lines(ty: &syn::Type) -> bool {
    match ty {
        syn::Type::Reference(r) => lines(&r.elem),
        syn::Type::Path(p) => p.path.segments.last().is_some_and(|last| {
            last.ident == "Vec"
                && matches!(&last.arguments, syn::PathArguments::AngleBracketed(a)
                    if a.args.len() == 1
                        && matches!(a.args.first(), Some(syn::GenericArgument::Type(syn::Type::Path(s)))
                            if s.path.is_ident("String")))
        }),
        _ => false,
    }
}

fn named(ident: &syn::Ident) -> bool {
    NAMES.iter().any(|n| ident == n)
}

/// The last name of `e`: `log` of `log`, `self.log` and `out.log`.
fn last_name(e: &syn::Expr) -> Option<&syn::Ident> {
    match e {
        syn::Expr::Path(p) => p.path.get_ident(),
        syn::Expr::Field(f) => match &f.member {
            syn::Member::Named(n) => Some(n),
            syn::Member::Unnamed(_) => None,
        },
        _ => None,
    }
}

/// The lines of the plumbing found.
#[derive(Default)]
struct Plumbing(Vec<usize>);

impl<'ast> Visit<'ast> for Plumbing {
    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_test(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !is_test(&f.attrs) {
            visit::visit_item_fn(self, f);
        }
    }

    fn visit_field(&mut self, f: &'ast syn::Field) {
        if f.ident.as_ref().is_some_and(named) && lines(&f.ty) {
            self.0
                .push(f.ident.as_ref().map_or(0, |i| i.span().start().line));
        }
        visit::visit_field(self, f);
    }

    fn visit_pat_type(&mut self, p: &'ast syn::PatType) {
        if let syn::Pat::Ident(i) = &*p.pat
            && named(&i.ident)
            && lines(&p.ty)
        {
            self.0.push(i.ident.span().start().line);
        }
        visit::visit_pat_type(self, p);
    }

    fn visit_expr_method_call(&mut self, c: &'ast syn::ExprMethodCall) {
        let formatted = c
            .args
            .iter()
            .any(|a| matches!(a, syn::Expr::Macro(m) if m.mac.path.is_ident("format")));
        if c.method == "push"
            && formatted
            && let Some(name) = last_name(&c.receiver).filter(|n| named(n))
        {
            self.0.push(name.span().start().line);
        }
        visit::visit_expr_method_call(self, c);
    }
}

fn plumbing(source: &str) -> Vec<usize> {
    let mut found = Plumbing::default();
    found.visit_file(&syn::parse_file(source).unwrap());
    found.0
}

#[test]
fn the_core_logs_with_events() {
    let mut new = Vec::new();
    let mut done = Vec::new();
    for (file, source) in all_sources() {
        if !CORE.iter().any(|c| file.starts_with(c)) || is_test_file(&file) {
            continue;
        }
        let lines = plumbing(&source);
        let listed = NOT_YET.contains(&file.as_str());
        if !listed && !lines.is_empty() {
            new.push(format!("{file}: lines {lines:?}"));
        } else if listed && lines.is_empty() {
            done.push(file);
        }
    }
    assert!(
        new.is_empty(),
        "lines handed back as `Vec<String>`: emit `tracing` events (`autoport_core::log`):\n{}",
        new.join("\n")
    );
    assert!(
        done.is_empty(),
        "no longer hand lines back: take them out of `NOT_YET`:\n{}",
        done.join("\n")
    );
}

#[test]
fn only_log_plumbing_is_found() {
    let source = r#"
struct Out {
    log: Vec<String>,
    rows: Vec<String>,
    lines: Vec<u8>,
}
fn merge(cars: &[Car], log: &mut Vec<String>) {
    log.push(format!("{} cars", cars.len()));
    self.lines.push(format!("a"));
    rows.push(format!("b"));
    log.push(line);
    tracing::info!("{} cars", cars.len());
}
#[cfg(test)]
mod tests {
    fn t(log: &mut Vec<String>) {}
}
"#;
    assert_eq!(plumbing(source), [3, 7, 8, 9]);
}
