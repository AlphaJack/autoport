//! Every reader of untrusted input in one target, so that one run covers them all: the first byte
//! picks the family (its value modulo 8, in the order of `FAMILIES`), the rest is that family's
//! input. Each family is a module of its own.
#![no_main]

use libfuzzer_sys::fuzz_target;

mod archive;
mod audio;
mod binary;
mod folder;
mod pso;
mod rpf;
mod s21;
mod text;

/// The families by their selector byte: `fuzz/seeds.py` and `fuzz/seeds.rs` prefix each family's
/// seeds with its index here.
const FAMILIES: [fn(&[u8]); 8] = [
    archive::run,
    folder::run,
    s21::run,
    binary::run,
    text::run,
    audio::run,
    pso::run,
    rpf::run,
];

fuzz_target!(|data: &[u8]| {
    if let Some((&pick, rest)) = data.split_first() {
        FAMILIES[usize::from(pick) % FAMILIES.len()](rest);
    }
});
