//! The VISE package's script and files for its cars' own engine sound ([`EngineSound`] nodes).
//!
//! Each model's sound files go in the package's `assets/engine/<model>/` in the one WAV form
//! (`autoport_ir::wav`), and a Luau module of the package, `engine_sound.luau` after tables of those
//! models, registers the loops with VISE's audio library (`scripts/lib/audio.luau`,
//! `register_model_engine`, `tick_player_engine`: `vise.audio.engine_bind` on the player's vehicle)
//! and plays the effects with `vise.audio.play`, by `@/assets/...` paths. No code of the game is
//! changed. Gear shift sounds are left out: VISE gives a script no vehicle's gear.
//!
//! After Hazey Car Loader 2.0's `code/app/sound.ps1` (`SetAudio`, which writes the same calls for
//! VISE's shared `scripts/`) and `effects.luau` (by hazey,
//! <https://github.com/RandomNoob402/Hazey-Car-Loader-2.0>, `215a711`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::io;

use crate::write::runtime::Script;
use autoport_ir::files::Files;
use autoport_ir::ir::engine::{Clip, EngineSound};
use autoport_ir::ir::{Asset, Car};
use autoport_ir::names::HazeyClip;
use autoport_ir::text;
use autoport_ir::wav::{self, Kind};

/// The module's name, which the entry requires, and its path in the package.
const MODULE: &str = "autoport_engine";
pub const PATH: &str = "scripts/lib/autoport_engine.luau";
const BODY: &str = include_str!("engine_sound.luau");
/// Where the sound files go in the package, below which each model has a folder.
const ASSETS: &str = "assets/engine";
/// What a script names a file of its package by.
const OWN: &str = "@/";
/// The cache folder the files are kept in for the package to link (`package::made`).
pub const CACHE: &str = "engine-sound";
/// The most bytes of sound files and scripts in the package.
///
/// VISE skips a package whose files outside its
/// game-asset folders pass 32 MiB (`mod_package.hpp`, `max_package_bytes`); the rest is room for
/// the scripts and the manifest.
pub const BUDGET: u64 = 24 << 20;

/// The package's sound files by their place in it, the module, and lines for the log.
#[derive(Debug, Default)]
pub struct Engines {
    pub files: BTreeMap<String, Vec<u8>>,
    pub script: Option<Script>,
    pub log: Vec<String>,
}

/// Why a model's sound is left out.
#[derive(Debug)]
enum Left {
    /// A loop's file that is no file of the pack.
    NotFile(HazeyClip),
    Read(HazeyClip, io::Error),
    Wav(HazeyClip, wav::Error),
}

impl fmt::Display for Left {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFile(c) => write!(f, "{c}.wav: not a file of the pack"),
            Self::Read(c, e) => write!(f, "{c}.wav: not read; {e}"),
            Self::Wav(c, e) => write!(f, "{c}.wav: {e}"),
        }
    }
}

/// One model's files, by their place in the package, and lines for the log.
struct Made {
    files: Vec<(String, Vec<u8>)>,
    effects: Vec<(HazeyClip, String)>,
    log: Vec<String>,
}

/// The place in the package of `clip` of `model`.
fn place(model: u64, clip: HazeyClip) -> String {
    format!("{ASSETS}/{model:016X}/{clip}.wav")
}

/// `c`'s file in the one WAV form.
fn wave(fs: &dyn Files, c: &Clip, kind: Kind) -> Result<Vec<u8>, Left> {
    let Asset::File { path, offset, len } = &c.asset else {
        return Err(Left::NotFile(c.clip));
    };
    let len = usize::try_from(*len).map_err(|_| Left::NotFile(c.clip))?;
    let bytes = fs
        .read_at(path, *offset, len)
        .map_err(|e| Left::Read(c.clip, e))?;
    let made = wav::canonical(&bytes, kind).map_err(|e| Left::Wav(c.clip, e))?;
    Ok(made.into_owned())
}

/// The files of `e` for car `id`: its loops (all, or none), the effects that read.
fn made(fs: &dyn Files, id: &str, e: &EngineSound) -> Result<Made, Left> {
    let mut files = Vec::new();
    for (c, _) in &e.loops {
        files.push((place(e.model, c.clip), wave(fs, c, Kind::Loop)?));
    }
    let mut log = Vec::new();
    let mut effects = Vec::new();
    for c in &e.effects {
        match wave(fs, c, Kind::Effect) {
            Ok(b) => {
                let at = place(e.model, c.clip);
                effects.push((c.clip, at.clone()));
                files.push((at, b));
            }
            Err(why) => log.push(format!("{id}: engine sound: an effect left out; {why}")),
        }
    }
    if !e.shifts.is_empty() {
        log.push(format!(
            "{id}: engine sound: {} gear shift sound(s) left out; VISE gives a script no vehicle's gear to play them at",
            e.shifts.len()
        ));
    }
    Ok(Made {
        files,
        effects,
        log,
    })
}

/// The package's files and module for the [`EngineSound`] nodes of `cars` (priority order).
///
/// The first car's of each model, as long as their files stay within `room` bytes (what [`BUDGET`]
/// leaves after the packs' own scripts). `script` is `None` when no car has one.
#[doc(hidden)]
pub fn engines(fs: &dyn Files, cars: &[Car], room: u64) -> Engines {
    let mut out = Engines::default();
    let mut models = BTreeSet::new();
    let mut used = 0u64;
    let mut table = String::new();
    let mut effects = String::new();
    for car in cars {
        let Some(e) = &car.engine else { continue };
        let id = car.id.as_str();
        if !models.insert(e.model) {
            out.log.push(format!(
                "{id}: engine sound: its own left out; another car's plays for model {:016X}",
                e.model
            ));
            continue;
        }
        let m = match made(fs, id, e) {
            Ok(m) => m,
            Err(why) => {
                out.log
                    .push(format!("{id}: engine sound: its own left out; {why}"));
                continue;
            }
        };
        let bytes: u64 = (m.files.iter()).map(|(_, b)| text::len_u64(b.len())).sum();
        if used + bytes > room {
            out.log.push(format!(
                "{id}: engine sound: its own left out; with it the package's sounds and scripts would pass {} MiB, which keeps the package within VISE's cap",
                BUDGET >> text::MIB_SHIFT
            ));
            continue;
        }
        used += bytes;
        row(&mut table, id, e);
        if !m.effects.is_empty() {
            let fx: Vec<String> = (m.effects.iter())
                .map(|(c, at)| format!("{c} = \"{OWN}{at}\""))
                .collect();
            writeln!(
                effects,
                "    [\"0x{:016X}\"] = {{ {} }},",
                e.model,
                fx.join(", ")
            )
            .ok();
        }
        out.log.push(format!(
            "{id}: engine sound: its own, {} loops and {} effect(s), from {ASSETS}/{:016X}/",
            e.loops.len(),
            m.effects.len(),
            e.model
        ));
        out.log.extend(m.log);
        out.files.extend(m.files);
    }
    if !table.is_empty() {
        let text = format!(
            "local ENGINES: {{ [string]: {{ loops: {{ {{ path: string, rpm: number }} }}, ref_rpm: number, volume: number }} }} = {{\n{table}}}\n\
             local EFFECTS: {{ [string]: {{ [string]: string }} }} = {{\n{effects}}}\n\n{BODY}"
        );
        out.script = Some(Script {
            text,
            require: format!("require(\"{OWN}{MODULE}\")\n"),
        });
    }
    out
}

/// `e`'s row of the table of models, for car `id`.
fn row(table: &mut String, id: &str, e: &EngineSound) {
    let loops: Vec<String> = (e.loops.iter())
        .map(|(c, rpm)| {
            format!(
                "{{ path = \"{OWN}{}\", rpm = {rpm} }}",
                place(e.model, c.clip)
            )
        })
        .collect();
    writeln!(
        table,
        "    [\"0x{:016X}\"] = {{ loops = {{ {} }}, ref_rpm = {}, volume = {:.2} }}, -- {}",
        e.model,
        loops.join(", "),
        e.ref_rpm,
        e.volume,
        id.escape_default()
    )
    .ok();
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use autoport_ir::files::Memory;
    use autoport_ir::ir::Format;
    use autoport_ir::ir::engine::{EFFECTS, LOOPS};
    use autoport_read::model::Component;
    use autoport_read::read::cars::CarOf;

    /// A mono 48 kHz 16-bit WAV of `n` samples.
    fn one_form(n: usize) -> Vec<u8> {
        let mut b = b"RIFF".to_vec();
        b.extend(u32::try_from(36 + 2 * n).unwrap().to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 1, 0]);
        b.extend(48_000u32.to_le_bytes());
        b.extend(96_000u32.to_le_bytes());
        b.extend([2, 0, 16, 0]);
        b.extend(b"data");
        b.extend(u32::try_from(2 * n).unwrap().to_le_bytes());
        b.extend(std::iter::repeat_n(0u8, 2 * n));
        b
    }

    fn clip(host: &Memory, dir: &str, c: HazeyClip, bytes: &[u8]) -> Clip {
        let path = PathBuf::from(dir).join(format!("{c}.wav"));
        host.put(&path, bytes.to_vec());
        Clip {
            clip: c,
            asset: Asset::File {
                path,
                offset: 0,
                len: bytes.len() as u64,
            },
        }
    }

    fn car(host: &Memory, id: &str, model: u64, samples: usize) -> Car {
        let wav = one_form(samples);
        let c = Component::new(Format::S21, id.into(), id);
        let mut car = Car::added(id, &c);
        car.engine = Some(EngineSound {
            model,
            loops: LOOPS
                .into_iter()
                .zip([850, 2100, 3500, 5300])
                .map(|(l, r)| (clip(host, id, l, &wav), r))
                .collect(),
            ref_rpm: 5550,
            volume: 0.7,
            shifts: vec![clip(host, id, HazeyClip::Dsg1, &wav)],
            effects: vec![clip(host, id, EFFECTS[3], &wav)],
        });
        car
    }

    /// One row per model, the first car's; its files in `assets/engine/<model>/`; the shifts left
    /// out with a line; a car whose files pass the budget left out.
    #[test]
    fn lists_each_model_once_with_its_files() {
        let host = Memory::default();
        let cars = [
            car(&host, "g99t", 0x237F_B1DF_01D4_8B3F, 4),
            car(&host, "again", 0x237F_B1DF_01D4_8B3F, 4),
        ];
        let e = engines(&host, &cars, BUDGET);
        let s = e.script.unwrap();
        let table = "local ENGINES: { [string]: { loops: { { path: string, rpm: number } }, ref_rpm: number, volume: number } } = {\n\
            \x20   [\"0x237FB1DF01D48B3F\"] = { loops = { \
            { path = \"@/assets/engine/237FB1DF01D48B3F/idle.wav\", rpm = 850 }, \
            { path = \"@/assets/engine/237FB1DF01D48B3F/low.wav\", rpm = 2100 }, \
            { path = \"@/assets/engine/237FB1DF01D48B3F/mid.wav\", rpm = 3500 }, \
            { path = \"@/assets/engine/237FB1DF01D48B3F/high.wav\", rpm = 5300 } }, \
            ref_rpm = 5550, volume = 0.70 }, -- g99t\n}\n\
            local EFFECTS: { [string]: { [string]: string } } = {\n\
            \x20   [\"0x237FB1DF01D48B3F\"] = { turbo = \"@/assets/engine/237FB1DF01D48B3F/turbo.wav\" },\n}\n\n";
        assert_eq!(s.text, format!("{table}{BODY}"));
        assert_eq!(s.require, "require(\"@/autoport_engine\")\n");
        let places: Vec<&str> = e.files.keys().map(String::as_str).collect();
        assert_eq!(places.len(), 5);
        assert!(places.contains(&"assets/engine/237FB1DF01D48B3F/turbo.wav"));
        assert!(
            e.log
                .iter()
                .any(|l| l.starts_with("g99t: engine sound: 1 gear shift sound(s) left out"))
        );
        assert!(
            e.log
                .iter()
                .any(|l| l.starts_with("again: engine sound: its own left out; another car's"))
        );
        assert_eq!(PATH, format!("scripts/lib/{MODULE}.luau"));
        // each about 8 MB: four loops of 20 seconds and an effect cut to four
        let big: Vec<Car> = (1..=4)
            .map(|n| car(&host, &format!("big{n}"), n, 960_000))
            .collect();
        let e = engines(&host, &big, BUDGET);
        assert_eq!(e.files.len(), 15);
        assert!(
            e.log
                .iter()
                .any(|l| l.starts_with("big4: engine sound: its own left out; with it"))
        );
    }

    /// A loop that is no WAV leaves the model out; an effect that is none only itself.
    #[test]
    fn a_bad_loop_leaves_the_sound_out_a_bad_effect_itself() {
        let host = Memory::default();
        let mut c = car(&host, "c", 1, 4);
        let e = c.engine.as_mut().unwrap();
        e.effects = vec![clip(&host, "c", HazeyClip::Pop1, b"OggS")];
        let out = engines(&host, std::slice::from_ref(&c), BUDGET);
        assert!(out.script.is_some());
        assert!(
            out.log
                .iter()
                .any(|l| l.starts_with("c: engine sound: an effect left out; pop1.wav"))
        );
        let e = c.engine.as_mut().unwrap();
        e.loops[0].0 = clip(&host, "c", HazeyClip::Idle, b"ID3");
        let out = engines(&host, &[c], BUDGET);
        assert!(out.script.is_none() && out.files.is_empty());
    }

    #[test]
    fn no_node_no_script() {
        let c = Component::new(Format::S21, "p".into(), "p");
        let out = engines(&Memory::default(), &[Car::added("p", &c)], BUDGET);
        assert!(out.script.is_none() && out.log.is_empty());
    }

    /// The body reads the tables by the names the writer gives them, and asks VISE what it has.
    #[test]
    fn the_body_reads_the_tables_and_checks_what_vise_offers() {
        for name in [
            "for model, e in ENGINES",
            "EFFECTS[\"0x\"",
            "Audio.register_model_engine",
            "Audio.tick_player_engine()",
            "audio.engine_bind",
            "audio.play",
            "vise.on_tick",
        ] {
            assert!(BODY.contains(name), "{name}");
        }
    }
}
