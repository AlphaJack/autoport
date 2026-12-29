//! The game is called the game, never the title: no name our code declares or uses says `title`. A name reached
//! after a `.` is declared elsewhere (a vendored crate's `host.title_dir()`), so it is not ours to choose. Macro bodies
//! count: their tokens are scanned like any other.

use proc_macro2::{TokenStream, TokenTree};

/// The word the game is not called by.
const WORD: &str = "title";

/// Each line with an identifier holding [`WORD`] in any case, but one right after a `.`.
fn titled(tokens: TokenStream, found: &mut Vec<usize>) {
    let mut after_dot = false;
    for tree in tokens {
        match &tree {
            TokenTree::Group(group) => titled(group.stream(), found),
            TokenTree::Ident(ident)
                if !after_dot && ident.to_string().to_lowercase().contains(WORD) =>
            {
                found.push(ident.span().start().line);
            }
            TokenTree::Ident(_) | TokenTree::Literal(_) | TokenTree::Punct(_) => {}
        }
        after_dot = matches!(&tree, TokenTree::Punct(p) if p.as_char() == '.');
    }
}

fn lines(source: &str) -> Vec<usize> {
    let mut found = Vec::new();
    titled(source.parse().unwrap(), &mut found);
    found
}

#[test]
fn the_game_is_never_called_the_title() {
    let found: Vec<String> = super::support::all_sources()
        .iter()
        .flat_map(|(file, source)| {
            lines(source)
                .into_iter()
                .map(move |line| format!("{file}:{line}"))
        })
        .collect();
    assert!(
        found.is_empty(),
        "say game, not title:\n{}",
        found.join("\n")
    );
}

#[test]
fn finds_a_name_but_not_a_vendored_call() {
    let source = "fn title_dir() {}\nlet t = host.title_dir();\nconst TITLE: u8 = 1;\nm!(Title);\n";
    assert_eq!(lines(source), [1, 3, 4]);
}
