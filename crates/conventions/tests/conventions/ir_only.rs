//! The writers take what they write from the car IR (`autoport_core::ir`), never from the read side: no writer of
//! `crates/autoport-core/src/write/` names a module of [`READ_SIDE`] (the packs' own files and formats, the load
//! plan, the components, what drives a start), in a `use`, a path or a macro. Every other module of the core is
//! theirs to use: the IR, the files, the hashes, the names, the text and XML helpers.
//!
//! The readers ([`READERS`], `crates/autoport-core/src/read/`) decode into the IR for the writers, never for a
//! writer of their own: none names `crate::write`, in a `use`, a path or a macro. What both take (a cache folder's
//! layout, the package's paths, a hash) is in a module below both.
//!
//! What runs them ([`LOADERS`], `crates/autoport-core/src/load/`) only passes the IR from the readers to the
//! writers: it names no module of the core that decodes or encodes bytes ([`CODECS`]) and no crate that does
//! ([`CODEC_CRATES`]). Decoding goes in a reader (`autoport_core::read`), encoding in a writer
//! (`autoport_core::write`).

use std::collections::BTreeSet;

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

/// The readers, by where their sources are.
const READERS: [&str; 2] = [
    "crates/autoport-core/src/read/",
    "crates/autoport-core/src/read.rs",
];

/// The core's write side, by module.
const WRITE_SIDE: &str = "write";

/// The core's read side, by module.
const READ_SIDE: [&str; 6] = ["load", "model", "plan", "read", "report", "session"];

/// What runs the readers and the writers, by where its sources are.
const LOADERS: [&str; 2] = [
    "crates/autoport-core/src/load/",
    "crates/autoport-core/src/load.rs",
];

/// The core's modules that decode or encode bytes: audio settings, another mod's patch, the game's archives and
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

/// What a source names: the modules of the crate (`crate::<module>`) and the roots of its other paths of two parts
/// or more (`<crate>::<item>`), in its paths, uses and macro bodies.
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
                TokenTree::Ident(id) if id == "crate" => {
                    if let (true, true, Some(TokenTree::Ident(module))) = (
                        colon(tokens.get(i + 1)),
                        colon(tokens.get(i + 2)),
                        tokens.get(i + 3),
                    ) {
                        self.modules.insert(module.to_string());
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

/// The first module below `crate` that `tree` names, one per item of a group; the crate named by any other `use`
/// into `roots`.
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
    if root.ident != "crate" {
        roots.insert(root.ident.to_string());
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
        if let (Some(first), Some(second)) = (segments.next(), segments.next()) {
            if first.ident == "crate" {
                self.modules.insert(second.ident.to_string());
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

/// The modules of the crate (`crate::<module>`) that `source` names outside its tests.
fn modules(source: &str) -> BTreeSet<String> {
    let mut reached = Reached::default();
    reached.visit_file(&syn::parse_file(source).unwrap());
    reached.modules
}

/// The read-side modules `source` names outside its tests.
fn read_side(source: &str) -> BTreeSet<String> {
    (modules(source).into_iter())
        .filter(|m| READ_SIDE.contains(&m.as_str()))
        .collect()
}

/// Whether `source` names the write side outside its tests.
fn names_write_side(source: &str) -> bool {
    modules(source).contains(WRITE_SIDE)
}

/// The codecs `source` names outside its tests: modules of the core ([`CODECS`], as `crate::<module>`) and crates
/// ([`CODEC_CRATES`]).
fn codecs(source: &str) -> BTreeSet<String> {
    let mut reached = Reached::default();
    reached.visit_file(&syn::parse_file(source).unwrap());
    let modules = (reached.modules.into_iter())
        .filter(|m| CODECS.contains(&m.as_str()))
        .map(|m| format!("crate::{m}"));
    let crates = (reached.roots.into_iter()).filter(|r| CODEC_CRATES.contains(&r.as_str()));
    modules.chain(crates).collect()
}

#[test]
fn writers_take_their_input_from_the_ir() {
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|(file, _)| WRITERS.iter().any(|w| file.starts_with(w)) && !is_test_file(file))
        .flat_map(|(file, source)| {
            read_side(&source)
                .into_iter()
                .map(move |m| format!("{file}: crate::{m}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "a writer reads the read side; take it from the car IR (`crate::ir`) instead:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_read_side_is_found_in_uses_paths_and_macros() {
    let source = "use crate::{hash, read::scan};\nuse crate::model::Pack;\n\
                  fn f() { let x = crate::plan::plan(&[]); g!(crate::session::open); }\n\
                  #[cfg(test)]\nmod tests { use crate::load::load_packs; }\n\
                  fn h() -> crate::ir::Car { todo!() }";
    let found: Vec<String> = read_side(source).into_iter().collect();
    assert_eq!(found, ["model", "plan", "read", "session"]);
}

#[test]
fn readers_name_no_writer() {
    let found: Vec<String> = all_sources()
        .into_iter()
        .filter(|(file, _)| READERS.iter().any(|r| file.starts_with(r)) && !is_test_file(file))
        .filter(|(_, source)| names_write_side(source))
        .map(|(file, _)| file)
        .collect();
    assert!(
        found.is_empty(),
        "a reader names a writer (`crate::{WRITE_SIDE}`); decode into the car IR (`crate::ir`) and move what both \
         take below both:\n{found:?}"
    );
}

#[test]
fn the_write_side_is_found_in_uses_paths_and_macros() {
    for source in [
        "use crate::write::carcopy::Game;",
        "use crate::{hash, write::package};",
        "fn f() { crate::write::s21build::apply(); }",
        "fn f() -> crate::write::Staged { todo!() }",
        "fn f() { g!(crate::write::ranges::DIR); }",
    ] {
        assert!(names_write_side(source), "{source}");
    }
    for source in [
        "use vicerpf_cars::write::read_loose;",
        "fn f() { let e = flate2::write::ZlibEncoder::new(); }",
        "use crate::{hash, read::scan};",
        "fn write() {}",
        "#[cfg(test)]\nmod tests { use crate::write::carcopy::Game; }",
        "#[test]\nfn t() { crate::write::package::stage(&[]); }",
    ] {
        assert!(!names_write_side(source), "{source}");
    }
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
        "load decodes or encodes; do it in a reader (`crate::read`) or a writer (`crate::write`) and pass the IR:\n{}",
        found.join("\n")
    );
}

#[test]
fn codecs_are_found_in_uses_paths_and_macros() {
    let source = "use crate::{hash, read::scan};\nuse sha2::Digest;\n\
                  fn f() { let x = crate::game::find(); g!(vicerpf_core::rpf::Entry); serde_json::json!({}); }\n\
                  fn h(hex: &str) -> u64 { hex.len() as u64 }\n\
                  #[cfg(test)]\nmod tests { use crate::xml::parse; use flate2::Compression; }";
    let found: Vec<String> = codecs(source).into_iter().collect();
    assert_eq!(
        found,
        [
            "crate::game",
            "crate::hash",
            "serde_json",
            "sha2",
            "vicerpf_core"
        ]
    );
}
