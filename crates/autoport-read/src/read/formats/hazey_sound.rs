//! hazey's sound packs (Hazey Car Loader 2.0, "HAZEY AUDIO | SCHEMA 1", `SOUND.txt`): a car's own
//! engine sound as WAV loops it plays by RPM, with gear shift sounds and effects.
//!
//! A pack is a `SOUND/` folder next to the car's `mods/` (a standalone car) or `files/` (a
//! replacement), or a `hazey-sound/` folder in the car's own folder. Below it, one folder holds
//! `idle.wav`, and beside it `low`, `mid` and `high` (the loops), optionally `dsg1`, `dsg2`,
//! `down1`, `down2` (the shifts) and `pop1` to `pop3`, `turbo`, `start` (the effects), and an
//! `rpm.txt` of five RPM values; a `sound.json` there or at the top of `SOUND/` can give them, the
//! volume and the model. This module reads the two text files and says which sets of shifts make
//! a pack; `read/scan/hazey_sound.rs` finds the files. After Hazey Car Loader 2.0's
//! `code/app/sound.ps1` (`SavePack`, `TestRPM`) and `garage.ps1` (`SoundOptions`,
//! `CompleteShifts`); by hazey, <https://github.com/RandomNoob402/Hazey-Car-Loader-2.0>, `215a711`.

use std::fmt;

use serde_json::Value;

use autoport_ir::ir;
use autoport_ir::names::{HazeyClip, HazeySoundKey};
use autoport_ir::text::hex64;

/// The pack's folder next to the car's `mods/` or `files/` (any case).
pub const FOLDER: &str = "sound";
/// The pack's folder in a standalone car's own folder.
pub const IN_CAR: &str = "hazey-sound";
pub const RPM_TXT: &str = "rpm.txt";
pub const SOUND_JSON: &str = "sound.json";
/// What a sound file's name ends with.
pub const WAV: &str = ".wav";
/// The largest sound file read.
pub const MAX_WAV: u64 = 24 << 20;
/// The largest `rpm.txt` and `sound.json` read.
pub const MAX_RPM_TXT: u64 = 80;
pub const MAX_JSON: u64 = 8192;
/// The `sound.json` schema read.
const SCHEMA: u64 = 1;
/// How many RPM values a pack gives: one per loop, then the reference.
pub const RPM_VALUES: usize = 5;
/// The RPM values' range: three to five digits, at most this.
const LEAST_RPM: u32 = 100;
const MOST_RPM: u32 = 25_000;
/// The RPM values of a pack that gives none.
pub const DEFAULT_RPM: [u32; RPM_VALUES] = [850, 2100, 3500, 5300, 5550];
/// The volume of a pack that gives none.
pub const DEFAULT_VOLUME: f32 = 0.70;

/// What a `sound.json` gives; `None` where it gives nothing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Options {
    pub rpm: Option<[u32; RPM_VALUES]>,
    pub volume: Option<f32>,
    /// The replaced car's model code, for a replacement.
    pub model: Option<u64>,
}

/// Why a sound pack is left out.
#[derive(Debug)]
pub enum Error {
    /// Not five increasing RPM values of three to five digits, up to 25000.
    Rpm,
    /// A volume that is not a number over 0 and at most 1.
    Volume,
    Schema,
    /// A `sound.json` that is no JSON object.
    NotObject,
    /// A `model` that is not 16 hex digits.
    Model,
    Json(serde_json::Error),
    /// Not one folder with an `idle.wav` but this many.
    Sets(usize),
    Missing(HazeyClip),
    /// A file past its largest size.
    TooBig(String),
    /// Shift sounds other than none, `dsg1` and `dsg2`, or all four.
    Shifts,
    /// Two `sound.json` files, in the loops' folder and at the top.
    TwoJson,
    /// No model code for the car: a replacement of no known stock car and no `model`.
    NoModel,
    /// The `sound.json` `model` is not the replaced car's.
    OtherModel {
        pack: u64,
        car: u64,
    },
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rpm => {
                f.write_str("the RPM values are not five increasing numbers of 100 to 25000")
            }
            Self::Volume => f.write_str("sound.json: the volume is not over 0 and at most 1"),
            Self::Schema => f.write_str("sound.json: a schema other than 1"),
            Self::NotObject => f.write_str("sound.json: not a JSON object"),
            Self::Model => f.write_str("sound.json: the model is not 16 hex digits"),
            Self::Json(e) => write!(f, "sound.json: {e}"),
            Self::Sets(0) => f.write_str("no idle.wav"),
            Self::Sets(n) => write!(f, "{n} folders with an idle.wav, not one"),
            Self::Missing(c) => write!(f, "no {c}{WAV}"),
            Self::TooBig(name) => write!(f, "{name} is too big"),
            Self::Shifts => f.write_str(
                "the gear shift sounds are not dsg1 and dsg2, or those and down1 and down2",
            ),
            Self::TwoJson => f.write_str("two sound.json files"),
            Self::NoModel => f.write_str(
                "no model for the sound; a replacement of another car names it in sound.json",
            ),
            Self::OtherModel { pack, car } => write!(
                f,
                "sound.json names the model {pack:016x}, the car is {car:016x}"
            ),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Five RPM values as `rpm.txt` writes them, `850,2100,3500,5300,6500` (`TestRPM`).
///
/// # Errors
///
/// [`Error::Rpm`] when `text` is not five increasing values of three to five digits, not starting
/// with 0, up to 25000, comma-separated with nothing else but white space around them all.
pub fn rpm(text: &str) -> Result<[u32; RPM_VALUES], Error> {
    let mut out = [0; RPM_VALUES];
    let mut parts = text.trim().split(',');
    let mut last = 0;
    for slot in &mut out {
        let p = parts.next().ok_or(Error::Rpm)?;
        let digits = p.bytes().all(|b| b.is_ascii_digit()) && !p.starts_with('0');
        let v: u32 = p.parse().map_err(|_| Error::Rpm)?;
        if !digits || !(LEAST_RPM..=MOST_RPM).contains(&v) || v <= last {
            return Err(Error::Rpm);
        }
        *slot = v;
        last = v;
    }
    if parts.next().is_some() {
        return Err(Error::Rpm);
    }
    Ok(out)
}

/// The five RPM values of a `sound.json` `rpm` list, as [`rpm`] checks them.
fn rpm_list(v: &Value) -> Result<[u32; RPM_VALUES], Error> {
    let list = v.as_array().ok_or(Error::Rpm)?;
    let text: Vec<String> = list
        .iter()
        .map(|n| n.as_u64().map(|n| n.to_string()).ok_or(Error::Rpm))
        .collect::<Result<_, _>>()?;
    rpm(&text.join(","))
}

/// A `sound.json` (`SoundOptions`): its `schema` (1, when given), `rpm`, `volume` and `model`;
/// other keys are left alone.
///
/// # Errors
///
/// [`Error`] when it is no JSON object or a key it gives does not read.
pub fn options(json: &[u8]) -> Result<Options, Error> {
    let v: Value = serde_json::from_slice(json).map_err(Error::Json)?;
    let o = v.as_object().ok_or(Error::NotObject)?;
    let get = |k: HazeySoundKey| o.get(k.as_str()).filter(|v| !v.is_null());
    if let Some(s) = get(HazeySoundKey::Schema) {
        let text = s.as_str().map(str::parse::<u64>).and_then(Result::ok);
        let one = s.as_u64().or(text) == Some(SCHEMA);
        if !one {
            return Err(Error::Schema);
        }
    }
    let volume = get(HazeySoundKey::Volume)
        .map(|v| {
            #[expect(clippy::cast_possible_truncation, reason = "within 0 to 1")]
            let f = v
                .as_f64()
                .filter(|f| *f > 0.0 && *f <= 1.0)
                .map(|f| f as f32);
            f.ok_or(Error::Volume)
        })
        .transpose()?;
    let model = get(HazeySoundKey::Model)
        .map(|m| {
            m.as_str()
                .filter(|s| s.len() == size_of::<u64>() * 2)
                .and_then(hex64)
                .ok_or(Error::Model)
        })
        .transpose()?;
    // an empty list gives none, as PowerShell's `if($o.rpm)` takes it
    let rpm = get(HazeySoundKey::Rpm)
        .filter(|r| r.as_array().is_none_or(|a| !a.is_empty()))
        .map(rpm_list)
        .transpose()?;
    Ok(Options { rpm, volume, model })
}

/// Whether the shift sounds a pack has make a set: none, `dsg1` and `dsg2` (the down slots then
/// silent), or all four.
#[must_use]
pub fn shifts_complete(have: &[HazeyClip]) -> bool {
    match have.len() {
        0 => true,
        2 => have.contains(&HazeyClip::Dsg1) && have.contains(&HazeyClip::Dsg2),
        n => n == ir::engine::SHIFTS.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpm_txt_is_five_increasing_values() {
        assert_eq!(
            rpm("810,2250,4100,6100,6900\r\n").unwrap(),
            [810, 2250, 4100, 6100, 6900]
        );
        for text in [
            "850,2100,3500,5300",
            "850,2100,3500,5300,6500,7000",
            "850,2100,2100,5300,6500",
            "850,2100,3500,5300,26000",
            "085,2100,3500,5300,6500",
            "99,2100,3500,5300,6500",
            "850, 2100,3500,5300,6500",
        ] {
            assert!(matches!(rpm(text), Err(Error::Rpm)), "{text}");
        }
    }

    #[test]
    fn sound_json_gives_rpm_volume_and_model() {
        let o = options(
            br#"{"schema":1,"rpm":[850,2100,3500,5300,6500],"volume":0.5,"model":"503D4B6178ED53FF","other":true}"#,
        )
        .unwrap();
        assert_eq!(
            o,
            Options {
                rpm: Some([850, 2100, 3500, 5300, 6500]),
                volume: Some(0.5),
                model: Some(0x503d_4b61_78ed_53ff),
            }
        );
        assert_eq!(options(br#"{"schema":"1"}"#).unwrap(), Options::default());
        for (json, why) in [
            (&br#"{"schema":2}"#[..], "schema"),
            (br#"{"volume":0}"#, "volume"),
            (br#"{"volume":"0.5"}"#, "volume"),
            (br#"{"volume":1.5}"#, "volume"),
            (br#"{"model":"503d"}"#, "model"),
            (br#"{"rpm":[850,2100]}"#, "rpm"),
            (br"[1]", "object"),
        ] {
            assert!(options(json).is_err(), "{why}");
        }
    }

    #[test]
    fn shifts_come_as_a_pair_of_up_or_all_four() {
        use HazeyClip::{Down1, Down2, Dsg1, Dsg2};
        assert!(shifts_complete(&[]));
        assert!(shifts_complete(&[Dsg1, Dsg2]));
        assert!(shifts_complete(&[Dsg1, Dsg2, Down1, Down2]));
        assert!(!shifts_complete(&[Dsg1]));
        assert!(!shifts_complete(&[Down1, Down2]));
        assert!(!shifts_complete(&[Dsg1, Dsg2, Down1]));
    }
}
