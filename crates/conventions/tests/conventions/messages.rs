//! A line a user sees has one form, `<subject>: <what happened>[; <why or what to do>]`. What a test can check of the texts given to `println!`, `eprintln!`, `tracing`'s events, `say`, `log` and `Refused`, and of those a `Display` impl writes or an `#[error(..)]` derives (refusals and errors): a
//! lowercase start unless a name starts it, no trailing period, no level written as a word, no issue numbers.

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};

use super::support::is_test;

/// Names that may start a line with a capital, besides acronyms and names with another capital (`VISE`, `PengVIn`).
const NAMES: [&str; 3] = ["Autoport", "Czft", "Vehicle"];

/// `tracing`'s event macros: their message and fields are rows of the log.
const EVENTS: [&str; 5] = ["trace", "debug", "info", "warn", "error"];

/// The prefix that marks Autoport's lines in a log other mods write to too.
const SOURCE: &str = "autoport: ";

fn fault(text: &str) -> Option<&'static str> {
    let body = text.trim_start();
    let body = body.strip_prefix(SOURCE).unwrap_or(body);
    let first: String = body.chars().take_while(char::is_ascii_alphabetic).collect();
    let lower = first.to_ascii_lowercase();
    if body.trim_end().ends_with('.') {
        Some("ends with a period")
    } else if body
        .split('#')
        .skip(1)
        .any(|after| after.starts_with(|c: char| c.is_ascii_digit()))
    {
        Some("names an issue or PR")
    } else if matches!(lower.as_str(), "warning" | "error") && body[first.len()..].starts_with(':')
    {
        Some("writes its level as a word")
    } else if first.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && first.len() > 1
        && first.chars().skip(1).all(|c| c.is_ascii_lowercase())
        && !NAMES.contains(&first.as_str())
    {
        Some("starts with a capital")
    } else {
        None
    }
}

/// The faults found, as `line: why: text`, and whether the walk is inside a `Display` impl.
#[derive(Default)]
struct Messages(Vec<String>, bool);

impl Messages {
    fn text(&mut self, literal: &syn::LitStr) {
        let text = literal.value();
        if let Some(why) = fault(&text) {
            self.0
                .push(format!("{}: {why}: {text:?}", literal.span().start().line));
        }
    }

    /// The text literals in a macro's input, such as a `format!` in a call's arguments.
    fn tokens(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Literal(literal) => {
                    if let Ok(syn::Lit::Str(s)) = syn::parse_str::<syn::Lit>(&literal.to_string()) {
                        self.text(&s);
                    }
                }
                TokenTree::Ident(_) | TokenTree::Punct(_) => {}
            }
        }
    }

    fn all(&mut self, e: &syn::Expr) {
        let mut texts = Texts::default();
        texts.visit_expr(e);
        for t in &texts.0 {
            self.text(t);
        }
        for m in texts.1 {
            self.tokens(m);
        }
    }
}

#[derive(Default)]
struct Texts(Vec<syn::LitStr>, Vec<TokenStream>);

impl<'ast> Visit<'ast> for Texts {
    fn visit_lit_str(&mut self, s: &'ast syn::LitStr) {
        self.0.push(s.clone());
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        self.1.push(m.tokens.clone());
    }
}

impl<'ast> Visit<'ast> for Messages {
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

    fn visit_impl_item_fn(&mut self, f: &'ast syn::ImplItemFn) {
        if !is_test(&f.attrs) {
            visit::visit_impl_item_fn(self, f);
        }
    }

    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        let display = i
            .trait_
            .as_ref()
            .and_then(|(path, _)| path.segments.last())
            .is_some_and(|s| s.ident == "Display");
        let outer = std::mem::replace(&mut self.1, display);
        visit::visit_item_impl(self, i);
        self.1 = outer;
    }

    fn visit_attribute(&mut self, a: &'ast syn::Attribute) {
        if let syn::Meta::List(list) = &a.meta
            && list.path.is_ident("error")
        {
            self.tokens(list.tokens.clone());
        }
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        let written = self.1 && (m.path.is_ident("write") || m.path.is_ident("writeln"));
        let event = m
            .path
            .segments
            .last()
            .is_some_and(|s| EVENTS.iter().any(|e| s.ident == e));
        if m.path.is_ident("println") || m.path.is_ident("eprintln") || written || event {
            self.tokens(m.tokens.clone());
        }
    }

    fn visit_expr_method_call(&mut self, c: &'ast syn::ExprMethodCall) {
        if c.method == "say" || c.method == "log" || (self.1 && c.method == "write_str") {
            for a in &c.args {
                self.all(a);
            }
        }
        visit::visit_expr_method_call(self, c);
    }

    fn visit_expr_call(&mut self, c: &'ast syn::ExprCall) {
        let named = |name: &str| matches!(&*c.func, syn::Expr::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == name));
        if named("say") || named("Refused") {
            for a in &c.args {
                self.all(a);
            }
        }
        visit::visit_expr_call(self, c);
    }
}

fn faults(source: &str) -> Vec<String> {
    let mut found = Messages::default();
    found.visit_file(&syn::parse_file(source).unwrap());
    found.0
}

#[test]
fn messages_have_one_form() {
    let found: Vec<String> = super::support::all_sources()
        .into_iter()
        .filter(|(file, _)| !super::support::is_test_file(file))
        .flat_map(|(file, source)| {
            faults(&source)
                .into_iter()
                .map(move |f| format!("{file}:{f}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "a message not in the form `<subject>: <what happened>[; <why or what to do>]`:\n{}",
        found.join("\n")
    );
}

#[test]
fn only_faulty_messages_are_found() {
    let source = r#"
fn a() {
    println!("wrote {}.", p);
    eprintln!("warning: {} files copied", n);
    out.say(Level::Info, format!("Checking against {}", t));
    host.log(Level::Warn, "autoport: needs a VISE with add-by-key (#613)");
    let s = Support::Refused("Load this pack".into());
    println!("{}: written", p);
    out.say(Level::Info, format!("VISE {v}: does not read packages"));
    host.log(Level::Info, "autoport: Vehicle Forge project");
    say("rescan: done, 2 warnings; see autoport.log");
    tracing::warn!(scope = "package", "Not written.");
}
impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: not read", self.0)?;
        f.write_str("Not a pack")
    }
}
#[derive(thiserror::Error)]
enum Derived {
    #[error("{0}: not read")]
    Read(String),
    #[error("Not a pack.")]
    Pack,
}
#[test]
fn t() {
    println!("Ignored.");
}
"#;
    let found = faults(source);
    let whys: Vec<&str> = found
        .iter()
        .map(|f| f.split(": ").nth(1).unwrap())
        .collect();
    assert_eq!(
        whys,
        [
            "ends with a period",
            "writes its level as a word",
            "starts with a capital",
            "names an issue or PR",
            "starts with a capital",
            "ends with a period",
            "starts with a capital",
            "ends with a period",
        ]
    );
}
