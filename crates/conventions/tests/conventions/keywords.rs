//! A V car mod's metadata and a JSON document's keys are looked up by enum, never by a string
//! (`crates/autoport-ir/src/names.rs`): a misspelled variant does not compile, a misspelled string finds nothing.
//! Outside the tests no string spells a metadata file or a handling field, an XML lookup (`has_tag_name`, `attribute`,
//! `child`, `value_of`) takes no string literal, and neither does a JSON lookup (`value["key"]`, `get("key")`,
//! `get_mut("key")`, `pointer("/key")`): a name of `names.rs` or a named constant.

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};

use super::support::{all_sources, is_test, is_test_file, relative};

/// The enums whose text no other string spells: other files say `MetaTag` texts such as `id` for other things.
const SPELLED_ONCE: [&str; 2] = ["MetaFile", "HandlingName"];

/// The methods and functions that look up an XML element or attribute by its name.
const XML_LOOKUPS: [&str; 4] = ["has_tag_name", "attribute", "child", "value_of"];
/// The methods that look up a JSON object's key. `get` also looks up a file by its name, such as `liste.txt`: a key is
/// told by being one word.
const JSON_LOOKUPS: [&str; 2] = ["get", "get_mut"];
const JSON_POINTER: &str = "pointer";

fn names_file() -> std::path::PathBuf {
    // the IR crate's: the one crate with a `names!` module
    super::support::crate_dirs()
        .into_iter()
        .map(|dir| dir.join("src").join("names.rs"))
        .find(|f| f.is_file())
        .unwrap()
}

/// The text of every variant of the enums `enums`, from the `names!` lists of `text`.
fn names(text: &str, enums: &[&str]) -> Vec<String> {
    let mut current = "";
    let mut found = Vec::new();
    for line in text.lines().map(str::trim) {
        // `pub Name {` or `pub(crate) Name {`
        if let Some((_, name)) = line.strip_suffix(" {").and_then(|l| l.rsplit_once(' '))
            && name.chars().all(|c| c.is_ascii_alphanumeric())
        {
            current = name;
        } else if let Some((variant, rest)) = line.split_once(" = \"")
            && variant.chars().all(|c| c.is_ascii_alphanumeric())
            && enums.contains(&current)
            && let Some(name) = rest.strip_suffix("\",")
        {
            found.push(name.to_owned());
        }
    }
    found
}

/// The lookups by string in one file, as `line: text`.
struct Lookups<'n> {
    spelled_once: &'n [String],
    found: Vec<String>,
}

impl Lookups<'_> {
    fn spelled(&mut self, value: &str, line: usize) {
        if self.spelled_once.iter().any(|n| n == value) {
            self.found.push(format!("{line}: \"{value}\""));
        }
    }

    fn xml_lookup<'a>(&mut self, name: &str, args: impl IntoIterator<Item = &'a syn::Expr>) {
        if !XML_LOOKUPS.contains(&name) {
            return;
        }
        for arg in args {
            if let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) = arg
            {
                self.found.push(format!(
                    "{}: {name}(\"{}\")",
                    s.span().start().line,
                    s.value()
                ));
            }
        }
    }

    /// The strings of a macro's tokens, at any depth.
    fn tokens(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Group(group) => self.tokens(group.stream()),
                TokenTree::Literal(literal) => {
                    if let Ok(s) = syn::parse_str::<syn::LitStr>(&literal.to_string()) {
                        self.spelled(&s.value(), literal.span().start().line);
                    }
                }
                TokenTree::Ident(_) | TokenTree::Punct(_) => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for Lookups<'_> {
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !is_test(&f.attrs) {
            visit::visit_item_fn(self, f);
        }
    }

    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_test(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    /// Doc comments name the files they are about.
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}

    fn visit_lit_str(&mut self, s: &'ast syn::LitStr) {
        self.spelled(&s.value(), s.span().start().line);
    }

    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        self.tokens(m.tokens.clone());
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        self.xml_lookup(&call.method.to_string(), &call.args);
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = &*call.func
            && let Some(last) = p.path.segments.last()
        {
            self.xml_lookup(&last.ident.to_string(), &call.args);
        }
        visit::visit_expr_call(self, call);
    }
}

fn lookups(source: &str, spelled_once: &[String]) -> Vec<String> {
    let mut lookups = Lookups {
        spelled_once,
        found: Vec::new(),
    };
    lookups.visit_file(&syn::parse_file(source).unwrap());
    lookups.found
}

/// The JSON lookups by a string literal in one file, outside the tests, as `line: text`.
#[derive(Default)]
struct JsonLookups {
    found: Vec<String>,
}

/// The string of `e`, when it is a string literal.
const fn literal(e: &syn::Expr) -> Option<&syn::LitStr> {
    match e {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(s),
            ..
        }) => Some(s),
        _ => None,
    }
}

fn is_key(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl<'ast> Visit<'ast> for JsonLookups {
    fn visit_item_fn(&mut self, f: &'ast syn::ItemFn) {
        if !is_test(&f.attrs) {
            visit::visit_item_fn(self, f);
        }
    }

    fn visit_item_mod(&mut self, m: &'ast syn::ItemMod) {
        if !is_test(&m.attrs) {
            visit::visit_item_mod(self, m);
        }
    }

    fn visit_expr_index(&mut self, e: &'ast syn::ExprIndex) {
        if let Some(s) = literal(&e.index) {
            self.found
                .push(format!("{}: [\"{}\"]", s.span().start().line, s.value()));
        }
        visit::visit_expr_index(self, e);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = call.method.to_string();
        if let Some(s) = call.args.first().and_then(literal)
            && (method == JSON_POINTER
                || (JSON_LOOKUPS.contains(&method.as_str()) && is_key(&s.value())))
        {
            self.found.push(format!(
                "{}: {method}(\"{}\")",
                s.span().start().line,
                s.value()
            ));
        }
        visit::visit_expr_method_call(self, call);
    }
}

fn json_lookups(source: &str) -> Vec<String> {
    let mut lookups = JsonLookups::default();
    lookups.visit_file(&syn::parse_file(source).unwrap());
    lookups.found
}

#[test]
fn the_metadata_is_looked_up_by_enum() {
    let file = names_file();
    let spelled_once = names(&std::fs::read_to_string(&file).unwrap(), &SPELLED_ONCE);
    assert!(
        spelled_once.iter().any(|n| n == "handling.meta"),
        "no names read from {}",
        file.display()
    );
    let names_rs = relative(&file);
    let by_string: Vec<String> = all_sources()
        .into_iter()
        .filter(|(f, _)| !is_test_file(f) && *f != names_rs)
        .flat_map(|(f, text)| {
            lookups(&text, &spelled_once)
                .into_iter()
                .map(move |l| format!("{f}:{l}"))
        })
        .collect();
    assert!(
        by_string.is_empty(),
        "{} lookups by string: use `MetaFile`, `MetaTag` or `HandlingName` ({names_rs}):\n{}",
        by_string.len(),
        by_string.join("\n")
    );
}

#[test]
fn only_the_listed_enums_are_read() {
    let text = "names! {\n    /// A.\n    pub A {\n        One = \"one\",\n    }\n}\nnames! {\n    pub(crate) B {\n        Two = \"two\",\n    }\n}\n";
    assert_eq!(names(text, &["B"]), ["two"]);
}

#[test]
fn spelled_names_and_xml_lookups_by_literal_are_found() {
    let source = "/// `fMass`.\nfn a(n: N) {\n    n.attribute(\"type\");\n    let f = \"fMass\";\n    child(n, TAG);\n    format!(\"{}\", \"fMass\");\n}\n#[test]\nfn t() {\n    child(n, \"x\");\n}\n";
    let found = lookups(source, &["fMass".to_owned()]);
    assert_eq!(
        found,
        ["3: attribute(\"type\")", "4: \"fMass\"", "6: \"fMass\""]
    );
}

#[test]
fn json_keys_are_looked_up_by_enum() {
    let by_string: Vec<String> = all_sources()
        .into_iter()
        .filter(|(f, _)| !is_test_file(f))
        .flat_map(|(f, text)| {
            json_lookups(&text)
                .into_iter()
                .map(move |l| format!("{f}:{l}"))
        })
        .collect();
    assert!(
        by_string.is_empty(),
        "{} JSON lookups by a string literal: name the key in a `names!` enum ({}):\n{}",
        by_string.len(),
        relative(&names_file()),
        by_string.join("\n")
    );
}

#[test]
fn json_lookups_by_literal_are_found() {
    let source = "fn a(v: V) {\n    v[\"model\"].as_str();\n    v.get(\"name\");\n    files.get(\"liste.txt\");\n    v.get(Key::Name.as_str());\n    v.pointer(\"/credit/license\");\n}\n#[cfg(test)]\nmod tests {\n    fn t() {\n        v[\"x\"];\n    }\n}\n";
    assert_eq!(
        json_lookups(source),
        [
            "2: [\"model\"]",
            "3: get(\"name\")",
            "6: pointer(\"/credit/license\")"
        ]
    );
}
