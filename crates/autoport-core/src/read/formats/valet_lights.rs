//! Valet's `valet_lights.txt` beside an s21 car, with the player's `[lights]` of `<car>.ini`: the
//! car's [`Lamps`].
//!
//! The file has `group <name>` lines, then `lamp <code hex> <group number> <lumens> <reach>
//! <along> <across> [<smoke 0 or 1> [<x> <y> <z>]]` lines, each read from the line's start as
//! `sscanf` reads it; a lamp line with 6, 7 or 10 numbers and a group named before it counts. The
//! player's `<car>.ini` (beside the car's folder) scales a group's lumens by `[lights] <name>` and
//! every light's haze by `[lights] haze` (each from 0 to 100, else 1), and `[lights] on=0` turns
//! the lamps off. What Autoport makes of them: FORMATS.md -> "Valet (`valet.ini`)".
//!
//! After Valet's `src/loader/features.c` (`f_lights_file`, `FLamp`; H4zeyaf,
//! <https://github.com/H4zeyaf/Valet>, `d5a3df0`), and its `docs/valet-ini.md`.

use std::path::{Path, PathBuf};

use super::valet::{Ini, Key, LIGHTS};
use crate::files::Files;
use crate::ir::lamps::{Lamp, Lamps, Size, Smoke};

/// Most groups and lamps Valet reads (features.c `F_GROUPS`, `F_LAMPS`), and the longest group
/// name it keeps (`%31s`).
const GROUPS: usize = 8;
const LAMPS: usize = 96;
const GROUP_NAME: usize = 31;
const GROUP: &str = "group";
const LAMP: &str = "lamp";
/// The numbers a lamp line may have: without smoke, with it, and with the offset too.
const BARE: usize = 6;
const WITH_SMOKE: usize = 7;
const PLACED: usize = 10;
/// Lumens, reach, along and across.
const FLOATS: usize = 4;
/// The player's section, its keys, and what Valet takes when one is not given.
const SECTION: &str = "lights";
const HAZE: &str = "haze";
const ON: &str = "on";
const WHOLE: &str = "1";
const MOST: f32 = 100.0;
/// What ends a player's file beside the car's folder, `<car>.ini`.
const INI: &str = ".ini";
const HEX: u32 = 16;
const HEX_PREFIX: [&str; 2] = ["0x", "0X"];

/// A car's lamps, and the files they were read from (the cache depends on them).
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub lamps: Lamps,
    pub files: Vec<PathBuf>,
}

/// The file of `dir` whose name is `name` in any case, and its text.
fn text_of(fs: &dyn Files, dir: &Path, name: &str) -> Option<(PathBuf, String)> {
    let path = fs
        .list(dir)
        .ok()?
        .into_iter()
        .find(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)))?;
    let text = fs.read_string(&path).ok()?;
    Some((path, text))
}

/// The `valet_lights.txt` of the s21 car folder `dir`, with the player's `<car>.ini` beside it;
/// `None` when it has none. Valet reads it from a car folder only, not from a car in a DLL.
pub(crate) fn find(fs: &dyn Files, dir: &Path) -> Option<Found> {
    let (path, text) = text_of(fs, dir, LIGHTS)?;
    let players = dir
        .parent()
        .zip(dir.file_name())
        .and_then(|(up, car)| text_of(fs, up, &format!("{}{INI}", car.to_string_lossy())));
    let mut files = vec![path];
    let lamps = read(&text, players.as_ref().map(|(_, t)| t.as_str()));
    files.extend(players.map(|(p, _)| p));
    Some(Found { lamps, files })
}

/// What is left of a line as `sscanf` reads it, one number at a time, each after the white space
/// before it.
struct Scan<'a>(&'a str);

impl<'a> Scan<'a> {
    /// Its sign, if any, taken.
    fn negative(&mut self) -> bool {
        self.0 = self.0.trim_start();
        let negative = self.0.starts_with('-');
        self.0 = self.0.strip_prefix(['-', '+']).unwrap_or(self.0);
        negative
    }

    /// The leading run of characters that `digit` takes, taken; `None` when there is none.
    fn digits(&mut self, digit: fn(&char) -> bool) -> Option<&'a str> {
        let end = self.0.find(|c: char| !digit(&c)).unwrap_or(self.0.len());
        let (digits, rest) = self.0.split_at(end);
        self.0 = rest;
        (!digits.is_empty()).then_some(digits)
    }

    /// `%x`: a hex number with an optional `0x`, cut to 32 bits as `strtoul` does.
    fn hex(&mut self) -> Option<u32> {
        let negative = self.negative();
        if let Some(rest) = HEX_PREFIX.iter().find_map(|p| self.0.strip_prefix(p))
            && rest.starts_with(|c: char| c.is_ascii_hexdigit())
        {
            self.0 = rest;
        }
        let digits = self.digits(char::is_ascii_hexdigit)?;
        let v = u64::from_str_radix(digits, HEX).unwrap_or(u64::MAX);
        let v = u32::try_from(v).unwrap_or(u32::MAX);
        Some(if negative { v.wrapping_neg() } else { v })
    }

    /// `%d`: a decimal number.
    fn int(&mut self) -> Option<i64> {
        let negative = self.negative();
        let v: i64 = self
            .digits(char::is_ascii_digit)?
            .parse()
            .unwrap_or(i64::MAX);
        Some(if negative { -v } else { v })
    }

    /// `%f`: the longest number at the start of the next word.
    fn float(&mut self) -> Option<f32> {
        self.0 = self.0.trim_start();
        let word = self.0.split(char::is_whitespace).next().unwrap_or_default();
        let mut end = word.len();
        while end > 0 {
            if let Ok(v) = word[..end].parse() {
                self.0 = &self.0[end..];
                return Some(v);
            }
            end = word[..end]
                .char_indices()
                .next_back()
                .map_or(0, |(at, _)| at);
        }
        None
    }
}

/// A number as `atof` reads it; 0 for none.
fn number(v: &str) -> f32 {
    Scan(v).float().unwrap_or(0.0)
}

/// A `group` line's name, as `sscanf(line, "group %31s")` reads it.
fn group(line: &str) -> Option<String> {
    let name = line
        .strip_prefix(GROUP)?
        .split_whitespace()
        .next()?
        .chars()
        .take(GROUP_NAME)
        .collect();
    Some(name)
}

/// A `lamp` line, as `sscanf(line, "lamp %x %d %f %f %f %f %d %f %f %f")` reads it, with its
/// group's number; `None` unless it has 6, 7 or 10 numbers and a group number from 0.
fn lamp(line: &str) -> Option<(Lamp, usize)> {
    let mut s = Scan(line.strip_prefix(LAMP)?);
    let code = s.hex()?;
    let group = s.int()?;
    let [lumens, reach, along, across] = [(); FLOATS].map(|()| s.float());
    let [Some(lumens), Some(reach), Some(along), Some(across)] = [lumens, reach, along, across]
    else {
        return None;
    };
    let smoke = s.int();
    let at: Vec<f32> = if smoke.is_some() {
        std::iter::from_fn(|| s.float())
            .take(PLACED - WITH_SMOKE)
            .collect()
    } else {
        Vec::new()
    };
    let got = BARE + usize::from(smoke.is_some()) + at.len();
    if ![BARE, WITH_SMOKE, PLACED].contains(&got) {
        return None;
    }
    let lamp = Lamp {
        code,
        lumens,
        reach,
        size: Size { along, across },
        smoke: if smoke.unwrap_or(0) == 0 {
            Smoke::Passes
        } else {
            Smoke::Shows
        },
        at: <[f32; 3]>::try_from(at).ok(),
    };
    Some((lamp, usize::try_from(group).ok()?))
}

/// Reads `text`, a `valet_lights.txt`, with the player's `<car>.ini` (`players`).
///
/// As Valet's `f_lights_file`: the first 8 groups and 96 lamps, other lines passed by; each lamp's
/// lumens times its group's strength.
#[must_use]
pub fn read(text: &str, players: Option<&str>) -> Lamps {
    let ini = Ini::parse(players.unwrap_or_default());
    let setting = |key: &str| {
        let at = Key {
            section: SECTION,
            key,
        };
        ini.given(at).unwrap_or(WHOLE)
    };
    let share = |key: &str| {
        let v = number(setting(key));
        if (0.0..=MOST).contains(&v) { v } else { 1.0 }
    };
    let mut groups: Vec<String> = Vec::new();
    let mut lamps = Vec::new();
    for line in text.lines() {
        if groups.len() < GROUPS
            && let Some(name) = group(line)
        {
            groups.push(name);
        } else if let Some((mut l, at)) = lamp(line)
            && lamps.len() < LAMPS
            && let Some(name) = groups.get(at)
        {
            l.lumens *= share(name.as_str());
            lamps.push(l);
        }
    }
    if Scan(setting(ON)).int().unwrap_or(0) == 0 {
        lamps.clear();
    }
    Lamps {
        lamps,
        haze: share(HAZE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Valet's sample lines, with lines it passes by: a lamp line of 8 numbers, one whose group is
    /// named after it, one that does not start with its word.
    #[test]
    fn lamps_take_their_group_s_strength_as_valet_reads_them() {
        let text = "group front\r\ngroup rear\n\
                    lamp 0xb60a41e1 0 2.5 10 0.2 0.1\n\
                    lamp 1b6861aa 1 3 4 5 6 1 ; shows on smoke\n\
                    lamp 1b6861aa 1 3 4 5 6 0 0.5 -1 0.25cm\n\
                    lamp 22 1 3 4 5 6 0 1\n\
                    lamp 23 2 3 4 5 6\n \
                    lamp 24 0 3 4 5 6\n\
                    lamp 25 -1 3 4 5 6\n";
        let players = "[Lights]\nfront=2 ; brighter\nrear=500\nhaze=0.5";
        let got = read(text, Some(players));
        assert_eq!(got.haze, 0.5);
        let codes: Vec<u32> = got.lamps.iter().map(|l| l.code).collect();
        assert_eq!(codes, [0xb60a_41e1, 0x1b68_61aa, 0x1b68_61aa]);
        let [front, smoke, placed] = &got.lamps[..] else {
            panic!("{got:?}");
        };
        assert_eq!((front.lumens, front.reach), (5.0, 10.0));
        assert_eq!(
            front.size,
            Size {
                along: 0.2,
                across: 0.1
            }
        );
        assert_eq!((front.smoke, front.at), (Smoke::Passes, None));
        assert_eq!((smoke.lumens, smoke.smoke), (3.0, Smoke::Shows));
        assert_eq!(placed.at, Some([0.5, -1.0, 0.25]));
        assert_eq!(placed.smoke, Smoke::Passes);
    }

    #[test]
    fn the_player_can_turn_them_off_and_bad_shares_are_whole() {
        let text = "group a\nlamp 1 0 2 3 4 5";
        assert_eq!(read(text, Some("[lights]\non=0")).lamps.len(), 0);
        assert_eq!(read(text, Some("[lights]\non=")).lamps.len(), 0);
        let whole = read(text, Some("[lights]\na=-1\nhaze=x1"));
        assert_eq!((whole.lamps[0].lumens, whole.haze), (2.0, 0.0));
        let none = read(text, None);
        assert_eq!((none.lamps[0].lumens, none.haze), (2.0, 1.0));
        let empty = read(text, Some("[lights]\na="));
        assert_eq!(empty.lamps[0].lumens, 0.0);
        let groups = "group g\n".repeat(10);
        let ninth = read(&format!("{groups}lamp 1 8 1 1 1 1"), None);
        assert_eq!(ninth.lamps.len(), 0);
        let many = "lamp 1 0 1 1 1 1\n".repeat(LAMPS + 1);
        assert_eq!(read(&format!("group a\n{many}"), None).lamps.len(), LAMPS);
        assert_eq!(
            group(&format!("group {}", "n".repeat(40))).unwrap().len(),
            GROUP_NAME
        );
        assert_eq!(Scan(" -0x10").hex(), Some(0xffff_fff0));
        assert_eq!(Scan("0xg").hex(), Some(0));
    }

    #[test]
    fn finds_the_file_in_any_case_with_the_player_s_beside_it() {
        let host = crate::files::Memory::new();
        let dir = Path::new("mods").join("golf");
        host.put(
            &dir.join("Valet_Lights.TXT"),
            b"group a\nlamp 1 0 2 3 4 5".to_vec(),
        );
        host.put(
            &Path::new("mods").join("GOLF.ini"),
            b"[lights]\na=3".to_vec(),
        );
        let found = find(&host, &dir).unwrap();
        assert_eq!(found.lamps.lamps[0].lumens, 6.0);
        assert_eq!(found.files.len(), 2);
        assert!(find(&host, Path::new("mods")).is_none());
    }
}
