//! Autoport converts mods; VISE runs them. No crate patches or hooks the game's code: what a mod needs at
//! runtime goes through VISE (its files, ranges, table merges, entries and Luau scripts), and what VISE can't
//! do yet becomes a VISE issue or pull request (CONTRIBUTING.md). The calls that write the game's code are
//! denied everywhere but in the files that still do it until VISE has the feature; each goes when it does,
//! and the list only shrinks.

use syn::visit::{self, Visit};

/// The calls that write or hook the game's code: Windows' own, and `PengVIn`'s mod ABI's.
const DENIED: [&str; 6] = [
    "VirtualProtect",
    "VirtualAlloc",
    "WriteProcessMemory",
    "FlushInstructionCache",
    "stage_patch",
    "stage_call",
];

/// The files that still write the game's code, each until VISE does it (PLAN.md, "Pending on dependency
/// updates"): the archive signature check until VISE #675 is released, and the engine sound of the add-ons
/// the merged `game_common.dat581.rel` misses until VISE #774.
const TEMPORARY: [&str; 4] = [
    "crates/autoport-pengvin/src/signature.rs",
    "crates/autoport-pengvin/src/sound.rs",
    "crates/autoport-vise/src/signature.rs",
    "crates/autoport-vise/src/sound.rs",
];

#[derive(Default)]
struct Calls {
    lines: Vec<(usize, String)>,
}

impl<'ast> Visit<'ast> for Calls {
    fn visit_ident(&mut self, ident: &'ast proc_macro2::Ident) {
        let name = ident.to_string();
        if DENIED.contains(&name.as_str()) {
            self.lines.push((ident.span().start().line, name));
        }
        visit::visit_ident(self, ident);
    }
}

fn calls(source: &str) -> Vec<(usize, String)> {
    let mut calls = Calls::default();
    calls.visit_file(&syn::parse_file(source).unwrap());
    calls.lines
}

#[test]
fn no_crate_writes_the_game_s_code() {
    let mut used = Vec::new();
    let mut found = Vec::new();
    for (file, source) in super::support::all_sources() {
        let lines = calls(&source);
        if lines.is_empty() {
            continue;
        }
        if TEMPORARY.contains(&file.as_str()) {
            used.push(file);
        } else {
            found.extend(
                lines
                    .into_iter()
                    .map(|(line, name)| format!("{file}:{line}: {name}")),
            );
        }
    }
    assert!(
        found.is_empty(),
        "a game patch or hook: propose the feature to VISE instead (CONTRIBUTING.md):\n{}",
        found.join("\n")
    );
    let gone: Vec<&str> = TEMPORARY
        .into_iter()
        .filter(|t| !used.iter().any(|u| u == t))
        .collect();
    assert!(
        gone.is_empty(),
        "no longer writes the game's code: take it out of TEMPORARY:\n{}",
        gone.join("\n")
    );
}

#[test]
fn a_denied_call_is_found_as_a_name_not_as_text() {
    let source = "// VirtualProtect\nunsafe extern \"system\" {\n    fn VirtualProtect();\n}\nfn a(h: H) {\n    h.hooks().stage_call();\n    let _ = \"stage_patch\";\n}\n";
    assert_eq!(
        calls(source),
        [
            (3, "VirtualProtect".to_owned()),
            (6, "stage_call".to_owned())
        ]
    );
}
