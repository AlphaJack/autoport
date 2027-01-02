//! What runs the readers and the writers ([`LOADERS`], `crates/autoport-core/src/load/`) only passes the car IR from
//! the readers to the writers: it names no module of the foundation or the game patches that decodes or encodes bytes
//! ([`CODECS`], in [`MODULE_CRATES`]) and no crate that does ([`CODEC_CRATES`]). Decoding goes in a reader
//! (`autoport_read::read`), encoding in a writer (`autoport_write::write`).
//!
//! That the readers name no writer and the writers no reader (only the IR, `autoport_ir::ir`) is Cargo's to keep:
//! `autoport_read` and `autoport_write` depend on `autoport_ir`, not on
//! each other (but for their tests).

use std::collections::BTreeSet;

use proc_macro2::{TokenStream, TokenTree};
use syn::{
    ItemFn, ItemMod, ItemUse, Macro, Path, UseTree,
    visit::{self, Visit},
};

use super::support::{all_sources, is_test, is_test_file};

/// What runs the readers and the writers, by where its sources are.
const LOADERS: [&str; 2] = [
    "crates/autoport-core/src/load/",
    "crates/autoport-core/src/load.rs",
];

/// The crates whose modules [`CODECS`] names.
const MODULE_CRATES: [&str; 2] = ["autoport_ir", "autoport_runtime"];

/// The modules of [`MODULE_CRATES`] that decode or encode bytes: audio settings, another mod's patch, the game's archives and
/// stock names, the hashes, little-endian words, the names of metadata and JSON keys, code found by its bytes, engine
/// sounds, spans of bytes, text and hex, the VISE package's layout, WAV and XML.
const CODECS: [&str; 13] = [
    "audio",
    "foreign",
    "game",
    "hash",
    "le",
    "names",
    "signature",
    "sound",
    "span",
    "text",
    "vise",
    "wav",
    "xml",
];

/// The crates that decode or encode: base64, zlib, hex, RAR, zip, XML, JSON, 7z, SHA-256, the game's data files and
/// archives (vicerpf), zopfli.
const CODEC_CRATES: [&str; 12] = [
    "base64",
    "flate2",
    "hex",
    "rar_reader",
    "rawzip",
    "roxmltree",
    "serde_json",
    "sevenz_rust2",
    "sha2",
    "vicerpf_cars",
    "vicerpf_core",
    "zopfli",
];

/// What a source names: the modules of [`MODULE_CRATES`] (`autoport_ir::<module>`) and the roots of its other paths of
/// two parts or more (`<crate>::<item>`), in its paths, uses and macro bodies.
#[derive(Default)]
struct Reached {
    modules: BTreeSet<String>,
    roots: BTreeSet<String>,
}

impl Reached {
    fn tokens(&mut self, stream: TokenStream) {
        let tokens: Vec<TokenTree> = stream.into_iter().collect();
        let colon =
            |t: Option<&TokenTree>| matches!(t, Some(TokenTree::Punct(p)) if p.as_char() == ':');
        for (i, token) in tokens.iter().enumerate() {
            match token {
                TokenTree::Group(g) => self.tokens(g.stream()),
                TokenTree::Ident(id)
                    if MODULE_CRATES.contains(&id.to_string().as_str())
                        && (i == 0 || !colon(tokens.get(i - 1))) =>
                {
                    if let (true, true, Some(TokenTree::Ident(module))) = (
                        colon(tokens.get(i + 1)),
                        colon(tokens.get(i + 2)),
                        tokens.get(i + 3),
                    ) {
                        self.modules.insert(format!("{id}::{module}"));
                    }
                }
                TokenTree::Ident(id) => {
                    let first = i == 0 || !colon(tokens.get(i - 1));
                    if first && colon(tokens.get(i + 1)) && colon(tokens.get(i + 2)) {
                        self.roots.insert(id.to_string());
                    }
                }
                _ => {}
            }
        }
    }
}

/// The first module below a crate of [`MODULE_CRATES`] that `tree` names (`<crate>::<module>`), one per item of a
/// group; the crate named by any other `use` into `roots`.
fn used(tree: &UseTree, out: &mut BTreeSet<String>, roots: &mut BTreeSet<String>) {
    let root = match tree {
        UseTree::Path(root) => root,
        UseTree::Name(n) => {
            roots.insert(n.ident.to_string());
            return;
        }
        UseTree::Rename(r) => {
            roots.insert(r.ident.to_string());
            return;
        }
        UseTree::Glob(_) | UseTree::Group(_) => return,
    };
    let krate = root.ident.to_string();
    if !MODULE_CRATES.contains(&krate.as_str()) {
        roots.insert(krate);
        return;
    }
    let mut name = |t: &UseTree| match t {
        UseTree::Path(p) => {
            out.insert(format!("{krate}::{}", p.ident));
        }
        UseTree::Name(n) => {
            out.insert(format!("{krate}::{}", n.ident));
        }
        UseTree::Rename(r) => {
            out.insert(format!("{krate}::{}", r.ident));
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
        if let (Some(first), Some(second)) = (segments.next(), segments.next()) {
            if MODULE_CRATES.contains(&first.ident.to_string().as_str()) {
                self.modules
                    .insert(format!("{}::{}", first.ident, second.ident));
            } else {
                self.roots.insert(first.ident.to_string());
            }
        }
        visit::visit_path(self, path);
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        used(&item.tree, &mut self.modules, &mut self.roots);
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

/// The codecs `source` names outside its tests: modules ([`CODECS`], as `<crate>::<module>`) and crates
/// ([`CODEC_CRATES`]).
fn codecs(source: &str) -> BTreeSet<String> {
    let mut reached = Reached::default();
    reached.visit_file(&syn::parse_file(source).unwrap());
    let modules = (reached.modules.into_iter()).filter(|m| {
        m.split_once("::")
            .is_some_and(|(_, module)| CODECS.contains(&module))
    });
    let crates = (reached.roots.into_iter()).filter(|r| CODEC_CRATES.contains(&r.as_str()));
    modules.chain(crates).collect()
}

#[test]
fn load_passes_the_ir_from_readers_to_writers() {
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|(file, _)| LOADERS.iter().any(|l| file.starts_with(l)) && !is_test_file(file))
        .flat_map(|(file, source)| {
            codecs(&source)
                .into_iter()
                .map(move |c| format!("{file}: {c}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "load decodes or encodes; do it in a reader (`autoport_read::read`) or a writer (`autoport_write::write`) and pass the IR:\n{}",
        found.join("\n")
    );
}

#[test]
fn codecs_are_found_in_uses_paths_and_macros() {
    let source = "use autoport_ir::{hash, ir::Car};\nuse autoport_read::read::scan;\nuse sha2::Digest;\n\
                  fn f() { let x = autoport_ir::game::find(); g!(vicerpf_core::rpf::Entry); serde_json::json!({}); \
                  g!(autoport_runtime::sound::Call); }\n\
                  fn h(hex: &str) -> u64 { hex.len() as u64 }\n\
                  #[cfg(test)]\nmod tests { use autoport_ir::xml::parse; use flate2::Compression; }";
    let found: Vec<String> = codecs(source).into_iter().collect();
    assert_eq!(
        found,
        [
            "autoport_ir::game",
            "autoport_ir::hash",
            "autoport_runtime::sound",
            "serde_json",
            "sha2",
            "vicerpf_core"
        ]
    );
}
