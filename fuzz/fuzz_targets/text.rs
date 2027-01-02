//! The text mod formats (JSON and ini) read without a game: Valet's ini and glow files, LNcar's
//! `lncar.json` and `cars.json`, OpenSix `.o6mod`/`.o6veh`, `vicerpf-mod.json` and `liste.txt`,
//! ViceMod manifests, Vehicle Forge packages and updates, car recipes, Hazey sound files,
//! `ranges.json`, and the scripts some packs name their files in. The first byte picks the reader.
#![no_main]

use std::path::Path;

use autoport_core::read::forge::{self, Manifest, checks, labels, update};
use autoport_core::read::formats::{
    byte_ranges, car_json, hazey_sound, lncar, opensix_pack, ranges, valet, valet_lights, vicemod,
    vicerpf, xor_delta,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let Some((&pick, d)) = data.split_first() else {
        return;
    };
    let text = String::from_utf8_lossy(d);
    let t = text.as_ref();
    match pick % 16 {
        0 => {
            let _ = valet::read(t, None);
            let _ = valet::read(t, Some(t));
        }
        1 => {
            let _ = valet::glow(t, 1);
            let _ = valet_lights::read(t, None);
        }
        2 => {
            if let Ok(car) = lncar::read(d) {
                let _ = car.audio_hash();
                let _ = car.left_out_lines();
                let _ = lncar::catalogue_sets(&car);
            }
        }
        3 => {
            if let Ok(s) = lncar::Switches::read(d) {
                let _ = s.on("a");
            }
        }
        4 => {
            let _ = opensix_pack::package(d);
        }
        5 => {
            let _ = opensix_pack::vehicle(d);
        }
        6 => {
            let _ = vicerpf::manifest(t);
            let _ = vicerpf::car_copy(t);
        }
        7 => {
            let _ = vicerpf::liste(t);
        }
        8 => {
            let _ = vicemod::manifest(t);
        }
        9 => {
            if let Ok(m) = Manifest::read(d) {
                let _ = forge::handling_fields(&m);
                let _ = forge::edits(&m);
                let _ = forge::catalogue(&m);
                if let Ok(Some(n)) = labels::names(&m) {
                    let _ = n.sets();
                    let _ = n.texts();
                }
                let _ = checks::package(&m);
            }
        }
        10 => {
            let _ = update::read(t, Path::new("u"));
            let _ = update::listed(t);
        }
        11 => {
            let _ = car_json::read(t);
        }
        12 => {
            let _ = hazey_sound::rpm(t);
            let _ = hazey_sound::options(d);
        }
        13 => {
            let _ = byte_ranges::read(t, Path::new("r"), |_| Some(1 << 20));
        }
        14 => {
            let _ = ranges::model_from_script(t);
            let _ = xor_delta::archive_of(t);
            let _ = xor_delta::from_script(t, Path::new("a.delta"), &[0; 64], "levels.rpf");
        }
        _ => {
            let _ = xor_delta::from_manifest(t, Path::new("a.delta"), &[0; 64], "levels.rpf");
        }
    }
});
