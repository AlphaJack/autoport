//! hazey's sound packs beside his cars (`read/formats/hazey_sound.rs`): found for each s21 car and
//! each `AUTOPAK1` replacement of a pack where Hazey Car Loader 2.0 looks for them
//! (`code/app/loader.ps1` and `garage.ps1`, `215a711`), and put on the component as its car's own
//! engine sound ([`EngineSound`]).
//!
//! - A standalone car, `<top>/mods/<car>/s21car.json`: `<top>/SOUND/` when the pack holds that one
//!   s21 car, else `<car>/hazey-sound/`. Its model is the `s21car.json` `model`, else its name's key.
//! - A replacement, `<top>/files/car.dat`: `<top>/SOUND/`. Its model is the replaced car's; a
//!   `sound.json` `model` must be the same, and names it when the `car.dat` names no car.
//!
//! A pack that does not read is left out with a note; the car loads without it.

use std::path::{Component as Part, Path, PathBuf};

use serde_json::Value;

use super::names::{lower_name, named_in};
use crate::model::{Component, Pack, Skipped};
use crate::read::formats::hazey_sound::{
    self as sound, DEFAULT_RPM, DEFAULT_VOLUME, Error, IN_CAR, Options,
};
use crate::read::formats::s21;
use autoport_ir::files::Files;
use autoport_ir::hash::name_hash;
use autoport_ir::ir::engine::{Clip, EFFECTS, EngineSound, LOOPS, SHIFTS};
use autoport_ir::ir::{Aspect, Asset, Format};
use autoport_ir::names::{HazeyClip, S21Key};
use autoport_ir::text::hex64;

/// The folder a replacement's `car.dat` is in, below its car's top.
const AUTOPAK_DIR: &str = "files";
/// The folder standalone cars are in, below their pack's top.
const MODS: &str = "mods";

/// Whose model a pack's sound is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Model {
    /// A standalone car's: its own.
    Car(u64),
    /// A replacement's: the replaced car's, when the `car.dat` names it.
    Replaced(Option<u64>),
}

impl Model {
    /// The model code, given the `sound.json`'s `model`.
    const fn code(self, given: Option<u64>) -> Result<u64, Error> {
        match (self, given) {
            (Self::Car(car), _) | (Self::Replaced(Some(car)), None) => Ok(car),
            (Self::Replaced(Some(car)), Some(pack)) if pack != car => {
                Err(Error::OtherModel { pack, car })
            }
            (Self::Replaced(_), Some(pack)) => Ok(pack),
            (Self::Replaced(None), None) => Err(Error::NoModel),
        }
    }
}

/// A folder a pack may be in: `name` (any case) right below `top`.
struct Place<'a> {
    top: &'a Path,
    name: &'a str,
}

impl Place<'_> {
    /// The rest of `f`'s path when it is below this folder.
    fn rest<'f>(&self, f: &'f Path) -> Option<&'f Path> {
        let rest = f.strip_prefix(self.top).ok()?;
        let mut parts = rest.components();
        match parts.next() {
            Some(Part::Normal(n)) if n.eq_ignore_ascii_case(self.name) => Some(parts.as_path()),
            _ => None,
        }
    }
}

/// Puts each sound pack of `pack`'s cars on their component (`files`: all of the pack's). A VISE
/// script of the pack inside a sound pack's folder does not run from the package: 2.0 reads the
/// folder as data, and its sounds play from the pack's own node.
pub(super) fn attach(fs: &dyn Files, pack: &mut Pack, files: &[PathBuf]) {
    let standalone = pack
        .components
        .iter()
        .filter(|c| c.format == Format::S21)
        .count();
    let mut used = Vec::new();
    for c in &mut pack.components {
        let Some((places, model)) = places_of(fs, c, standalone) else {
            continue;
        };
        let mut found = Ok(None);
        for (top, name) in places {
            let place = Place { top: &top, name };
            found = read(fs, files, &place, model);
            if !matches!(found, Ok(None)) {
                used.push((top, name));
                break;
            }
        }
        note(c, found);
    }
    for s in &mut pack.skipped {
        let inside = used
            .iter()
            .any(|(top, name)| Place { top, name }.rest(&s.path).is_some());
        if inside && s.why == Skipped::PackScript {
            s.why = Skipped::Luau;
        }
    }
}

/// Puts what was found on `c` (its car's sound among what it changes), or a note of why it is
/// left out.
fn note(c: &mut Component, found: Result<Option<EngineSound>, Error>) {
    match found {
        Ok(Some(e)) => {
            c.notes.push(format!(
                "engine sound: its own, {} loops, {} gear shift and {} effect sound(s), for model {:016x}",
                e.loops.len(),
                e.shifts.len(),
                e.effects.len(),
                e.model
            ));
            c.engine = Some(e);
            c.changes = c.changes.with(Aspect::Sound);
        }
        Ok(None) => {}
        Err(e) => c.notes.push(format!("engine sound: its own left out; {e}")),
    }
}

/// Where a component's sound pack may be, in turn, and whose model it is for; `None` for a
/// component of another format.
fn places_of(
    fs: &dyn Files,
    c: &Component,
    standalone: usize,
) -> Option<(Vec<(PathBuf, &'static str)>, Model)> {
    match c.format {
        Format::S21 => {
            let mut places = Vec::new();
            if standalone == 1 {
                places.push((top_of(&c.path, MODS), sound::FOLDER));
            }
            places.push((c.path.clone(), IN_CAR));
            let name = c.adds.first()?;
            let model = own_model(fs, &c.path).unwrap_or_else(|| name_hash(name));
            Some((places, Model::Car(model)))
        }
        Format::AutoPak => {
            let dir = c.path.parent()?;
            let model = c.replaces.first().map(|s| name_hash(s));
            Some((
                vec![(top_of(dir, AUTOPAK_DIR), sound::FOLDER)],
                Model::Replaced(model),
            ))
        }
        _ => None,
    }
}

/// The folder above `dir`'s parent when that parent is named `folder` (any case), else `dir`:
/// `<top>/mods/<car>` -> `<top>`, with `mods` and the car's folder; `<top>/files` -> `<top>`.
fn top_of(dir: &Path, folder: &str) -> PathBuf {
    let own = dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(folder));
    if own {
        return dir.parent().unwrap_or(dir).to_path_buf();
    }
    dir.parent()
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(folder))
        })
        .and_then(Path::parent)
        .unwrap_or(dir)
        .to_path_buf()
}

/// An s21 car's `model` (hazey's cars': the key the game knows its model by), when it gives one.
fn own_model(fs: &dyn Files, dir: &Path) -> Option<u64> {
    let text = fs.read_string(&dir.join(s21::FILE)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    hex64(v.get(S21Key::Model.as_str())?.as_str()?)
}

/// A file of at most `most` bytes.
fn small(fs: &dyn Files, f: &Path, most: u64) -> Result<Vec<u8>, Error> {
    let len = fs.meta(f).map_err(Error::Io)?.len;
    if len > most {
        return Err(Error::TooBig(lower_name(f)));
    }
    Ok(fs.read(f).map_err(Error::Io)?.to_vec())
}

/// The file of `below` at `at`: its folder and its name (lowercase).
fn beside<'a>(below: &[&'a PathBuf], at: (&Path, &str)) -> Option<&'a Path> {
    below
        .iter()
        .find(|f| named_in(f, at))
        .copied()
        .map(PathBuf::as_path)
}

/// The sound file `c` of `below` in `dir`, when there.
fn clip_at(
    fs: &dyn Files,
    below: &[&PathBuf],
    dir: &Path,
    c: HazeyClip,
) -> Result<Option<Clip>, Error> {
    let Some(f) = beside(below, (dir, &format!("{c}{}", sound::WAV))) else {
        return Ok(None);
    };
    let len = fs.meta(f).map_err(Error::Io)?.len;
    if len > sound::MAX_WAV {
        return Err(Error::TooBig(lower_name(f)));
    }
    let asset = Asset::File {
        path: f.to_path_buf(),
        offset: 0,
        len,
    };
    Ok(Some(Clip { clip: c, asset }))
}

/// What the pack's `sound.json` gives (beside the loops in `dir` or at the top of `place`, one of
/// them) and its RPM values: the `sound.json`'s, else `rpm.txt`'s, else the default.
fn settings(
    fs: &dyn Files,
    below: &[&PathBuf],
    dir: &Path,
    place: &Place<'_>,
) -> Result<(Options, [u32; sound::RPM_VALUES]), Error> {
    let at_top = |f: &Path| {
        place
            .rest(f)
            .is_some_and(|r| r.parent() == Some(Path::new("")))
    };
    let jsons: Vec<&&PathBuf> = below
        .iter()
        .filter(|f| lower_name(f) == sound::SOUND_JSON)
        .filter(|f| f.parent() == Some(dir) || at_top(f.as_path()))
        .collect();
    let options = match jsons.as_slice() {
        [] => Options::default(),
        [one] => {
            let bytes = small(fs, one, sound::MAX_JSON)?;
            sound::options(&bytes)?
        }
        _ => return Err(Error::TwoJson),
    };
    let rpm = match (options.rpm, beside(below, (dir, sound::RPM_TXT))) {
        (Some(r), _) => r,
        (None, Some(f)) => {
            let bytes = small(fs, f, sound::MAX_RPM_TXT)?;
            sound::rpm(&String::from_utf8_lossy(&bytes))?
        }
        (None, None) => DEFAULT_RPM,
    };
    Ok((options, rpm))
}

/// The sound pack in `place`, for `model`; `None` when it holds no `idle.wav`.
fn read(
    fs: &dyn Files,
    files: &[PathBuf],
    place: &Place<'_>,
    model: Model,
) -> Result<Option<EngineSound>, Error> {
    let below: Vec<&PathBuf> = files.iter().filter(|f| place.rest(f).is_some()).collect();
    let idle = format!("{}{}", HazeyClip::Idle, sound::WAV);
    let idles: Vec<&&PathBuf> = below.iter().filter(|f| lower_name(f) == idle).collect();
    let [only] = idles.as_slice() else {
        return match idles.len() {
            0 => Ok(None),
            n => Err(Error::Sets(n)),
        };
    };
    let Some(dir) = only.parent() else {
        return Ok(None);
    };
    let (options, rpm) = settings(fs, &below, dir, place)?;
    let clip = |c: HazeyClip| clip_at(fs, &below, dir, c);
    let mut loops = Vec::with_capacity(LOOPS.len());
    for (c, at) in LOOPS.into_iter().zip(rpm) {
        loops.push((clip(c)?.ok_or(Error::Missing(c))?, at));
    }
    let shifts: Vec<Clip> = SHIFTS
        .into_iter()
        .map(clip)
        .filter_map(Result::transpose)
        .collect::<Result<_, _>>()?;
    let have: Vec<HazeyClip> = shifts.iter().map(|s| s.clip).collect();
    if !sound::shifts_complete(&have) {
        return Err(Error::Shifts);
    }
    let effects = EFFECTS
        .into_iter()
        .map(clip)
        .filter_map(Result::transpose)
        .collect::<Result<_, _>>()?;
    Ok(Some(EngineSound {
        model: model.code(options.model)?,
        loops,
        ref_rpm: rpm[LOOPS.len()],
        volume: options.volume.unwrap_or(DEFAULT_VOLUME),
        shifts,
        effects,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::scan::scan;
    use autoport_ir::files::Memory;

    const RIFF: &[u8] = b"RIFF";

    /// An `AUTOPAK1` `car.dat` replacing `spawn`, with one range of `levels.rpf`.
    fn autopak(spawn: &str) -> Vec<u8> {
        use sha2::{Digest as _, Sha256};
        let text = |v: &mut Vec<u8>, t: &str| {
            v.extend(i32::try_from(t.len()).unwrap().to_le_bytes());
            v.extend(t.as_bytes());
        };
        let data = b"new";
        let mut v = b"AUTOPAK1".to_vec();
        for t in ["Car", "Stock", spawn] {
            text(&mut v, t);
        }
        v.extend(1i32.to_le_bytes());
        text(&mut v, "levels.rpf");
        v.extend(1024i64.to_le_bytes());
        v.extend(1i32.to_le_bytes());
        v.extend(0i32.to_le_bytes());
        v.extend(16i64.to_le_bytes());
        v.extend(3i32.to_le_bytes());
        v.extend(Sha256::digest(b"old"));
        v.extend(Sha256::digest(data));
        v.extend(data);
        let all = Sha256::digest(&v);
        v.extend(all);
        v
    }

    fn put_set(host: &Memory, dir: &Path, names: &[&str]) {
        for n in names {
            host.put(&dir.join(format!("{n}.wav")), RIFF);
        }
    }

    /// The sound and the notes of the s21 car or the replacement the scan of `root` finds.
    fn engine(host: &Memory, root: &Path) -> (Option<EngineSound>, Vec<String>) {
        let pack = scan(host, "p", root);
        let c = pack
            .components
            .into_iter()
            .find(|c| matches!(c.format, Format::S21 | Format::AutoPak))
            .unwrap();
        (c.engine, c.notes)
    }

    fn s21_car(host: &Memory, top: &Path, name: &str, model: Option<&str>) -> PathBuf {
        let dir = top.join("mods").join(name);
        let model = model.map_or_default(|m| format!(r#","model":"{m}""#));
        host.put(
            &dir.join("s21car.json"),
            format!(r#"{{"name":"{name}","grafts":[]{model}}}"#),
        );
        dir
    }

    /// The M5 Touring 0.6's layout: `SOUND/` next to `mods/`, its loops, both shift pairs and
    /// `rpm.txt`; the model from `s21car.json`.
    #[test]
    fn a_standalone_car_takes_the_sound_folder_beside_mods() {
        let host = Memory::default();
        let top = PathBuf::from("m5");
        s21_car(&host, &top, "g99t", Some("237fb1df01d48b3f"));
        let snd = top.join("SOUND");
        put_set(
            &host,
            &snd,
            &[
                "idle", "low", "mid", "high", "dsg1", "dsg2", "down1", "down2",
            ],
        );
        host.put(&snd.join("rpm.txt"), "810,2250,4100,6100,6900");
        let (e, _) = engine(&host, &top);
        let e = e.unwrap();
        assert_eq!(e.model, 0x237f_b1df_01d4_8b3f);
        let rpm: Vec<u32> = e.loops.iter().map(|(_, r)| *r).collect();
        assert_eq!(
            (rpm, e.ref_rpm, e.volume),
            (vec![810, 2250, 4100, 6100], 6900, DEFAULT_VOLUME)
        );
        assert_eq!(
            e.loops[0].0.asset,
            Asset::File {
                path: snd.join("idle.wav"),
                offset: 0,
                len: 4
            }
        );
        assert_eq!((e.shifts.len(), e.effects.len()), (4, 0));
    }

    /// The S65 3.1's layout: the set one folder down (`SOUND/scripts/s65w222_v12/`), no `rpm.txt`:
    /// the default RPM; the model from the car's name when `s21car.json` has none; `sound.json`
    /// at the top of `SOUND/` gives the volume and effects come along.
    #[test]
    fn a_nested_set_takes_the_defaults_and_a_top_sound_json() {
        let host = Memory::default();
        let top = PathBuf::from("s65");
        s21_car(&host, &top, "s65w222", None);
        let snd = top.join("SOUND");
        let set = snd.join("scripts").join("s65w222_v12");
        put_set(
            &host,
            &set,
            &[
                "idle", "low", "mid", "high", "dsg1", "dsg2", "pop1", "turbo",
            ],
        );
        host.put(&snd.join("S65-v3.wav"), RIFF);
        host.put(&snd.join("sound.json"), r#"{"volume":0.5}"#);
        let e = engine(&host, &top).0.unwrap();
        assert_eq!(e.model, name_hash("s65w222"));
        assert_eq!((e.ref_rpm, e.volume), (DEFAULT_RPM[4], 0.5));
        let fx: Vec<HazeyClip> = e.effects.iter().map(|c| c.clip).collect();
        assert_eq!(fx, [HazeyClip::Pop1, HazeyClip::Turbo]);
    }

    /// A replacement's `SOUND/` next to `files/`: the replaced car's model, which `sound.json`
    /// may only repeat.
    #[test]
    fn a_replacement_takes_the_replaced_car_s_model() {
        let host = Memory::default();
        let top = PathBuf::from("rep").join("Mercedes-AMG S65 W222");
        host.put(&top.join("files").join("car.dat"), autopak("schafter3"));
        let set = top.join("SOUND").join("scripts").join("s65_w222_v12");
        put_set(&host, &set, &["idle", "low", "mid", "high", "dsg1", "dsg2"]);
        let e = engine(&host, &top).0.unwrap();
        assert_eq!(e.model, name_hash("schafter3"));
        host.put(&set.join("sound.json"), r#"{"model":"0000000000000001"}"#);
        let (e, notes) = engine(&host, &top);
        assert!(e.is_none());
        assert!(
            notes
                .iter()
                .any(|n| n.starts_with("engine sound: its own left out; sound.json names")),
            "{notes:?}"
        );
    }

    /// What 2.0 refuses leaves the sound out, with a note: a missing loop, a lone shift, two sets.
    #[test]
    fn an_incomplete_pack_is_left_out_with_a_note() {
        for (names, two, why) in [
            (&["idle", "low", "mid"][..], false, "no high.wav"),
            (
                &["idle", "low", "mid", "high", "dsg1"],
                false,
                "the gear shift sounds",
            ),
            (
                &["idle", "low", "mid", "high"],
                true,
                "2 folders with an idle.wav",
            ),
        ] {
            let host = Memory::default();
            let top = PathBuf::from("car");
            let dir = s21_car(&host, &top, "c", None);
            put_set(&host, &dir.join("hazey-sound"), names);
            if two {
                put_set(&host, &dir.join("hazey-sound").join("b"), &["idle"]);
            }
            let (e, notes) = engine(&host, &top);
            assert!(e.is_none(), "{why}");
            assert!(notes.iter().any(|n| n.contains(why)), "{why}: {notes:?}");
        }
    }

    /// The S65 3.1's own script in its sound pack does not run from the package: the pack's node
    /// plays the sounds.
    #[test]
    fn a_script_in_the_sound_pack_does_not_run() {
        let host = Memory::default();
        let top = PathBuf::from("s65");
        s21_car(&host, &top, "s65w222", None);
        let scripts = top.join("SOUND").join("scripts");
        put_set(
            &host,
            &scripts.join("s65w222_v12"),
            &["idle", "low", "mid", "high"],
        );
        let script = scripts.join("S65W222_V12.luau");
        host.put(&script, "local Audio = require(\"audio\")\n");
        let pack = scan(&host, "p", &top);
        let why = pack
            .skipped
            .iter()
            .find(|s| s.path == script)
            .map(|s| &s.why);
        assert_eq!(why, Some(&Skipped::Luau));
        assert!(pack.components.iter().any(|c| c.engine.is_some()));
    }

    /// With two s21 cars in the pack, `SOUND/` is no one car's: only each car's `hazey-sound/`.
    #[test]
    fn two_cars_take_only_their_own_folder() {
        let host = Memory::default();
        let top = PathBuf::from("two");
        s21_car(&host, &top, "a", None);
        s21_car(&host, &top, "b", None);
        put_set(&host, &top.join("SOUND"), &["idle", "low", "mid", "high"]);
        let pack = scan(&host, "p", &top);
        assert!(pack.components.iter().all(|c| c.engine.is_none()));
    }
}
