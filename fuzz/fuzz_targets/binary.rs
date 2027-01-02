//! The binary mod formats read without a game: OpenSix DFX2 edits, Czft `.ctex` files and `.ttpf`
//! pools, MVP1 and vicerpf build recipes, range `.dat` and AUTOPAK files, WAV sounds, LNcar texture
//! blocks. The first byte picks the reader.
#![no_main]

use std::io::Cursor;
use std::path::Path;

use autoport_core::read::formats::{ctex, dfx2, lncar, mvp1, ranges, vicerpf};
use autoport_core::wav;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&pick, d)) = data.split_first() else {
        return;
    };
    match pick % 10 {
        0 => {
            if let Ok(e) = dfx2::parse(d) {
                for b in e.blocks.values() {
                    let _ = b.result();
                    for p in &b.patches {
                        let _ = e.bytes(p);
                    }
                }
            }
        }
        1 => {
            let _ = ctex::read(d);
        }
        2 => {
            if let Ok(pool) = ctex::read_pool(&mut Cursor::new(d)) {
                for &k in pool.keys.iter().take(64) {
                    let _ = pool.record(k);
                    let _ = pool.base(k);
                    let _ = pool.chunks_of(k);
                }
            }
        }
        3 => {
            let _ = mvp1::decode(d);
        }
        4 => {
            let _ = vicerpf::build_recipe(d);
        }
        5 => {
            let _ = ranges::read_range_dat(Path::new("a.dat"), d, ranges::Hashes::Check);
        }
        6 => {
            let _ = ranges::read_bare_ranges(
                Path::new("a.dat"),
                d,
                "levels.rpf",
                ranges::Hashes::Check,
            );
        }
        7 => {
            let _ = ranges::read_autopak(Path::new("a.dat"), d, ranges::Hashes::Check);
        }
        8 => {
            let _ = wav::canonical(
                d,
                if d.len() % 2 == 0 {
                    wav::Kind::Loop
                } else {
                    wav::Kind::Effect
                },
            );
        }
        _ => {
            let _ = lncar::external_textures(d);
        }
    }
});
