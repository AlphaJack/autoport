//! Valet's `valet.ini`: what an s21 car asks of Valet, beside its `s21car.json`.
//!
//! An INI file as Windows' `GetPrivateProfileString` reads it: sections and keys in any case, the
//! first of each counting, a value cut at `;` and trimmed. A player's `<car>.ini` beside the car's
//! switch goes before the car's own `[gauges]`. What each section asks, and what Autoport makes of
//! it: FORMATS.md -> "Valet (`valet.ini`)"; written into the game's tables by `write/valet.rs`.
//!
//! After Valet's `src/loader/features.c` (`f_ini`, `f_setting`, `f_hex`, `f_name_code`,
//! `f_read_car`, `f_glow_file`; H4zeyaf, <https://github.com/H4zeyaf/Valet>, `d5a3df0`), and its
//! `docs/valet-ini.md`.

use std::collections::BTreeSet;
use std::fmt;

use vicerpf_core::hash::joaat;

use crate::ir::glow::{Bar, Glow, Point};

/// The file, in the car's folder; Valet's own lamp and glow files beside it.
pub const FILE: &str = "valet.ini";
pub const LIGHTS: &str = "valet_lights.txt";
pub const GLOW: &str = "valet_glow.txt";

const CAR: &str = "car";
const CODE: &str = "code";
const DONOR: &str = "donor";
const SOUND: &str = "sound";
const LIKE: &str = "like";
/// What `[sound] like` says for the game's own sound.
const OFF: &str = "off";
const GAUGES: &str = "gauges";
const ROOF: &str = "roof";
const ON: &str = "on";
const SPOILER: &str = "spoiler";
const PARENT: &str = "parent";
const ITEM: &str = "item";
const ID: &str = "id";
const KIT: &str = "kit";
const COPY: &str = "copy";
const PART: &str = "part";
/// `[part1]` to `[part24]`.
const PARTS: u32 = 24;
const NAMES: &str = "names";
/// `[names]` `text1` to `text7`.
const TEXT: &str = "text";
const TEXTS: u32 = 7;
const DENTS: &str = "dents";
const KEEP: &str = "keep";
const PRINT: &str = "print";
/// `[dents]` `ends` and `middle`, and what Valet takes when one is not given.
const ENDS: &str = "ends";
const MIDDLE: &str = "middle";
const WHOLE: f32 = 1.0;
/// `[keep]` `joints`, of which Valet takes up to [`JOINTS`].
const JOINTS_KEY: &str = "joints";
const JOINTS: usize = 6;
/// Longest text Valet hands the script hook.
const WORDS: usize = 63;
const COMMENT: char = ';';
const HEX: u32 = 16;
/// `valet_glow.txt`'s lines: `bar <lamp code, hex> <first point> <how many>` and
/// `point <x> <y> <z> <how far along the bar>`, each from the line's start.
const BAR: &str = "bar";
const POINT: &str = "point";
/// Most bars and points Valet reads of it (features.c `F_BARS`, `F_SPOTS`).
const BARS: usize = 64;
const POINTS: usize = 4000;

/// Why a `valet.ini`, or its `valet_glow.txt`, asks nothing of Valet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No `[car] code`: Valet leaves the car alone.
    NoCode,
    /// `valet_glow.txt` names no lamp (no `bar` line): Valet adds no points.
    NoBars,
    /// A bar of `valet_glow.txt` names points past its last: Valet adds none.
    PastPoints { lamp: u32 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCode => write!(f, "{FILE}: no [{CAR}] {CODE}, left alone"),
            Self::NoBars => write!(f, "{GLOW}: no points of light added; it has no {BAR} line"),
            Self::PastPoints { lamp } => write!(
                f,
                "{GLOW}: no points of light added; {BAR} {lamp:08x} names points it does not have"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// A catalogue item of the car's own: `[item]`, or a mod shop part's (`[part<n>]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its section, as `item` or `part3`.
    pub section: String,
    /// Its internal name; its code is the hash of it.
    pub id: String,
    pub code: u32,
    /// What is wrong with it, when Valet would not add it.
    pub fault: Option<&'static str>,
}

/// A section that asks Valet for something, with no values Autoport takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ask {
    /// `[gauges] on`, with a donor: needles on the dials.
    Gauges,
    /// `[roof] on`: room for more convertibles.
    Roof,
    /// `[spoiler]` with a joint to hang on: a spoiler that moves with the speed.
    Spoiler,
    /// `[dents] print`: dents scaled.
    Dents,
    /// `[keep] print` with joints: parts that stay on.
    Keep,
}

/// `[dents]`: the share of a dent that shows at the front and rear (`ends`) and at the doors
/// (`middle`), from 0 (none) to 1 (as the game has it), the player's `<car>.ini` over the car's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shares {
    pub ends: f32,
    pub middle: f32,
}

impl Shares {
    /// Whether Valet takes them: each from 0 to 1, one below 1 (`f_read_car`, `f_dents`).
    #[must_use]
    pub fn taken(self) -> bool {
        let share = 0.0..=WHOLE;
        share.contains(&self.ends)
            && share.contains(&self.middle)
            && (self.ends < WHOLE || self.middle < WHOLE)
    }
}

/// What a `valet.ini` asks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Valet {
    /// The car's 64-bit name code, and its donor's.
    pub code: u64,
    pub donor: u64,
    /// `[sound] like`: a game car's engine sound, by name.
    pub sound: Option<String>,
    pub asks: BTreeSet<Ask>,
    pub item: Option<Item>,
    pub parts: Vec<Item>,
    /// `[names]`: texts by their label's 32-bit name.
    pub texts: Vec<(u32, String)>,
    /// `[dents]` `ends` and `middle`, with [`Ask::Dents`].
    pub dents: Option<Shares>,
    /// `[keep]` `joints`: the model's joint numbers whose parts stay on, with [`Ask::Keep`].
    pub joints: Vec<i64>,
}

impl Valet {
    /// Whether it asks for `what`.
    #[must_use]
    pub fn wants(&self, what: Ask) -> bool {
        self.asks.contains(&what)
    }
}

/// An INI file's sections, each with its keys, in their order.
#[derive(Debug, Default)]
pub(super) struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    pub(super) fn parse(text: &str) -> Self {
        let mut ini = Self::default();
        for line in text.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.split_once(']')) {
                ini.sections.push((name.0.trim().to_owned(), Vec::new()));
            } else if let Some((k, v)) = line.split_once('=')
                && let Some((_, keys)) = ini.sections.last_mut()
            {
                let v = v.split(COMMENT).next().unwrap_or_default();
                keys.push((k.trim().to_owned(), v.trim().to_owned()));
            }
        }
        ini
    }

    /// The value of `key` in `section`, the first of each, empty or not; `None` when not there.
    pub(super) fn given(&self, at: Key<'_>) -> Option<&str> {
        let Key { section, key } = at;
        let keys = &self
            .sections
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(section))?
            .1;
        let (_, v) = keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        Some(v.as_str())
    }

    /// [`Ini::given`], `None` when empty too.
    fn get(&self, at: Key<'_>) -> Option<&str> {
        self.given(at).filter(|v| !v.is_empty())
    }

    /// A hex number as `strtoull` reads it: leading digits, an optional `0x`; 0 for none.
    fn hex(&self, at: Key<'_>) -> u64 {
        self.get(at).map_or(0, hex)
    }

    /// A number as `atoi` reads it, not 0.
    fn on(&self, at: Key<'_>) -> bool {
        self.get(at).is_some_and(|v| leading_int(v) != 0)
    }
}

/// A key of a section.
#[derive(Clone, Copy)]
pub(super) struct Key<'a> {
    pub(super) section: &'a str,
    pub(super) key: &'a str,
}

const CAR_CODE: Key<'_> = Key {
    section: CAR,
    key: CODE,
};
const CAR_DONOR: Key<'_> = Key {
    section: CAR,
    key: DONOR,
};
const SOUND_LIKE: Key<'_> = Key {
    section: SOUND,
    key: LIKE,
};
const GAUGES_ON: Key<'_> = Key {
    section: GAUGES,
    key: ON,
};
const ROOF_ON: Key<'_> = Key {
    section: ROOF,
    key: ON,
};
const SPOILER_JOINT: Key<'_> = Key {
    section: SPOILER,
    key: PARENT,
};
const DENTS_PRINT: Key<'_> = Key {
    section: DENTS,
    key: PRINT,
};
const KEEP_PRINT: Key<'_> = Key {
    section: KEEP,
    key: PRINT,
};
const DENTS_ENDS: Key<'_> = Key {
    section: DENTS,
    key: ENDS,
};
const DENTS_MIDDLE: Key<'_> = Key {
    section: DENTS,
    key: MIDDLE,
};
const KEEP_JOINTS: Key<'_> = Key {
    section: KEEP,
    key: JOINTS_KEY,
};

/// The leading hex number of `v` (`strtoull(v, NULL, 16)`); `None` for none.
fn hex_of(v: &str) -> Option<u64> {
    let v = v.trim_start();
    let v = v
        .strip_prefix("0x")
        .or_else(|| v.strip_prefix("0X"))
        .unwrap_or(v);
    let end = v.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(v.len());
    u64::from_str_radix(&v[..end], HEX).ok()
}

/// [`hex_of`], 0 for none.
fn hex(v: &str) -> u64 {
    hex_of(v).unwrap_or(0)
}

/// The leading decimal number of `v` (`%u`); `None` for none.
fn decimal(v: &str) -> Option<u32> {
    let end = v.find(|c: char| !c.is_ascii_digit()).unwrap_or(v.len());
    v[..end].parse().ok()
}

/// The leading decimal number of `v` (`atoi`); 0 for none.
fn leading_int(v: &str) -> i64 {
    let v = v.trim_start();
    let digits = v.strip_prefix(['-', '+']).unwrap_or(v);
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    let n: i64 = digits[..end].parse().unwrap_or(0);
    if v.starts_with('-') { -n } else { n }
}

/// The leading number of `v` as `strtof` reads it; `None` for none.
fn float(v: &str) -> Option<f32> {
    let v = v.trim_start();
    let mut end = v.len();
    loop {
        if let Ok(n) = v[..end].parse() {
            return Some(n);
        }
        end = v[..end].char_indices().next_back()?.0;
    }
}

/// The leading number of `v` as `atof` reads it; 0 for none.
fn leading_float(v: &str) -> f32 {
    float(v).unwrap_or(0.0)
}

/// A setting as Valet's `f_setting` reads it: the player's file over the car's, then `otherwise`;
/// a value given empty counts.
fn setting<'a>(files: [&'a Ini; 2], at: Key<'_>, otherwise: &'a str) -> &'a str {
    let [theirs, ours] = files;
    theirs
        .given(at)
        .or_else(|| ours.given(at))
        .unwrap_or(otherwise)
}

/// `[dents]` `ends` and `middle`, by [`setting`]; 1 when not given.
fn shares(files: [&Ini; 2]) -> Shares {
    let whole = WHOLE.to_string();
    Shares {
        ends: leading_float(setting(files, DENTS_ENDS, &whole)),
        middle: leading_float(setting(files, DENTS_MIDDLE, &whole)),
    }
}

/// `[keep]` `joints`: up to [`JOINTS`] numbers, as `strtol` reads them one after the other.
fn joints(ini: &Ini) -> Vec<i64> {
    let mut out = Vec::new();
    for word in ini.get(KEEP_JOINTS).unwrap_or_default().split_whitespace() {
        let digits = word.strip_prefix(['-', '+']).unwrap_or(word);
        if out.len() == JOINTS || !digits.starts_with(|c: char| c.is_ascii_digit()) {
            break;
        }
        out.push(leading_int(word));
        if digits.contains(|c: char| !c.is_ascii_digit()) {
            break;
        }
    }
    out
}

/// A text as Valet hands it on: at most [`WORDS`] bytes, cut at a character.
fn words(v: &str) -> String {
    let mut end = v.len().min(WORDS);
    while !v.is_char_boundary(end) {
        end -= 1;
    }
    v[..end].to_owned()
}

/// `[item]`: its code is the hash of its `id`; a `code` given must be that hash, and `kit` and
/// `copy` must be there (`f_read_car`).
fn item(ini: &Ini) -> Option<Item> {
    let of = |key| Key { section: ITEM, key };
    let id = ini.get(of(ID))?.to_owned();
    let hash = joaat(&id);
    let given = ini.hex(of(CODE));
    let fault = if given != 0 && given != u64::from(hash) {
        Some("its code is not the hash of its id")
    } else if ini.hex(of(KIT)) == 0 || ini.hex(of(COPY)) == 0 {
        Some("it needs code, kit and copy")
    } else {
        None
    };
    Some(Item {
        section: ITEM.to_owned(),
        id,
        code: hash,
        fault,
    })
}

/// `[part1]` to `[part24]` with an `id`; each needs `part` and `copy`.
fn parts(ini: &Ini) -> Vec<Item> {
    (1..=PARTS)
        .filter_map(|n| {
            let section = format!("{PART}{n}");
            let of = |key| Key {
                section: &section,
                key,
            };
            let id = ini.get(of(ID))?.to_owned();
            let whole = ini.hex(of(PART)) != 0 && ini.hex(of(COPY)) != 0;
            Some(Item {
                code: joaat(&id),
                id,
                fault: (!whole).then_some("it needs id, part and copy"),
                section,
            })
        })
        .collect()
}

/// `[names]` `text<n>=<label hex> <words>`; a line with no label or no words is none.
fn texts(ini: &Ini) -> Vec<(u32, String)> {
    (1..=TEXTS)
        .filter_map(|n| {
            let at = format!("{TEXT}{n}");
            let v = ini.get(Key {
                section: NAMES,
                key: &at,
            })?;
            let (label, rest) = v.split_once(' ').unwrap_or((v, ""));
            let label = u32::try_from(hex(label)).ok().filter(|l| *l != 0)?;
            let rest = rest.trim_start();
            (!rest.is_empty()).then(|| (label, words(rest)))
        })
        .collect()
}

/// `v` cut to 16 bits, as Valet keeps a bar's numbers (`uint16_t`).
fn low16(v: u32) -> u16 {
    let [a, b, ..] = v.to_le_bytes();
    u16::from_le_bytes([a, b])
}

/// A `bar` line, as `sscanf(line, "bar %x %u %u")` reads it.
fn bar(line: &str) -> Option<Bar> {
    let words: Vec<&str> = line.strip_prefix(BAR)?.split_whitespace().collect();
    let [lamp, first, count, ..] = words[..] else {
        return None;
    };
    let lamp = hex_of(lamp)?;
    let first = decimal(first)?;
    let count = decimal(count)?;
    Some(Bar {
        lamp: u32::try_from(lamp).ok()?,
        first: low16(first),
        count: low16(count),
    })
}

/// A `point` line, as `sscanf(line, "point %f %f %f %f")` reads it.
fn point(line: &str) -> Option<Point> {
    let words: Vec<&str> = line.strip_prefix(POINT)?.split_whitespace().collect();
    let [x, y, z, w, ..] = words[..] else {
        return None;
    };
    let [Some(x), Some(y), Some(z), Some(w)] = [x, y, z, w].map(float) else {
        return None;
    };
    Some([x, y, z, w])
}

/// Reads `text`, a `valet_glow.txt` beside the car whose model is `model` (its `[car] code`).
///
/// As Valet's `f_glow_file` does: its first 64 bars and 4000 points, other lines passed by. A
/// bar's `first` counts from the first point of the file, which goes after the model item's own.
///
/// # Errors
/// It has no bar, or a bar names points past its last: Valet adds none of them.
pub fn glow(text: &str, model: u64) -> Result<Glow, Error> {
    let mut out = Glow {
        model,
        points: Vec::new(),
        bars: Vec::new(),
    };
    for line in text.lines() {
        if out.bars.len() < BARS
            && let Some(b) = bar(line)
        {
            out.bars.push(b);
        } else if out.points.len() < POINTS
            && let Some(p) = point(line)
        {
            out.points.push(p);
        }
    }
    if out.bars.is_empty() {
        return Err(Error::NoBars);
    }
    let past = |b: &&Bar| usize::from(b.first) + usize::from(b.count) > out.points.len();
    if let Some(b) = out.bars.iter().find(past) {
        return Err(Error::PastPoints { lamp: b.lamp });
    }
    Ok(out)
}

/// Reads `text`, a `valet.ini`, with the player's `<car>.ini` (`players`) over it where Valet takes
/// one.
///
/// # Errors
/// It names no `[car] code`.
pub fn read(text: &str, players: Option<&str>) -> Result<Valet, Error> {
    let ini = Ini::parse(text);
    let theirs = Ini::parse(players.unwrap_or_default());
    let code = ini.hex(CAR_CODE);
    if code == 0 {
        return Err(Error::NoCode);
    }
    let donor = ini.hex(CAR_DONOR);
    let gauges_on = theirs
        .get(GAUGES_ON)
        .map_or_else(|| ini.on(GAUGES_ON), |v| leading_int(v) != 0);
    let like = theirs.get(SOUND_LIKE).or_else(|| ini.get(SOUND_LIKE));
    let dents = ini.hex(DENTS_PRINT) != 0;
    let joints = if ini.hex(KEEP_PRINT) == 0 {
        Vec::new()
    } else {
        joints(&ini)
    };
    Ok(Valet {
        code,
        donor,
        sound: like
            .filter(|v| !v.eq_ignore_ascii_case(OFF))
            .map(str::to_owned),
        asks: [
            (Ask::Gauges, gauges_on && donor != 0),
            (Ask::Roof, ini.on(ROOF_ON)),
            (
                Ask::Spoiler,
                ini.get(SPOILER_JOINT).is_some_and(|v| leading_int(v) > 0),
            ),
            (Ask::Dents, dents),
            (Ask::Keep, !joints.is_empty()),
        ]
        .into_iter()
        .filter_map(|(a, on)| on.then_some(a))
        .collect(),
        item: item(&ini),
        parts: parts(&ini),
        texts: texts(&ini),
        dents: dents.then(|| shares([&theirs, &ini])),
        joints,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
[car]
code=613D0521BAC9DE8F      ; your car's 64 bit name code
donor=460AE9E4BC7992D1

[Sound]
like=schafters
[gauges]
on=1
[roof]
ON=1
[spoiler]
parent=20
hinge=0 -0.135 -0.064
[item]
id=valet_sl63_item
code=aa267395
kit=de04b879
copy=6f41c811
name=My Car
[part1]
id=valet_sl63_mansory_hood
part=1a2b3c4d
copy=ae64ac90
[part2]
id=no_copy
part=1
[names]
text1=1c0946cd My Brand
text2=991c85a4
text3=0 Nothing
[dents]
print=66f3e931
";

    #[test]
    fn reads_every_section() {
        let v = read(SAMPLE, None).unwrap();
        assert_eq!(
            (v.code, v.donor),
            (0x613D_0521_BAC9_DE8F, 0x460A_E9E4_BC79_92D1)
        );
        assert_eq!(v.sound.as_deref(), Some("schafters"));
        assert_eq!(
            v.asks,
            BTreeSet::from([Ask::Gauges, Ask::Roof, Ask::Spoiler, Ask::Dents])
        );
        let item = v.item.unwrap();
        assert_eq!((item.code, item.fault), (0xaa26_7395, None));
        assert_eq!(v.parts.len(), 2);
        assert_eq!(v.parts[0].fault, None);
        assert!(v.parts[1].fault.is_some());
        assert_eq!(v.texts, [(0x1c09_46cd, "My Brand".to_owned())]);
    }

    #[test]
    fn the_player_s_file_goes_first_and_a_car_needs_its_code() {
        let v = read(SAMPLE, Some("[gauges]\non=0\n[sound]\nlike=off")).unwrap();
        assert!(!v.wants(Ask::Gauges));
        assert_eq!(v.sound, None);
        assert_eq!(read("[car]\ndonor=1", None), Err(Error::NoCode));
        let no_donor = read("[car]\ncode=0x1\n[gauges]\non=1", None).unwrap();
        assert!(!no_donor.wants(Ask::Gauges));
    }

    #[test]
    fn an_item_whose_code_is_not_its_id_s_hash_is_none_of_its_own() {
        let v = read("[car]\ncode=1\n[item]\nid=x\ncode=1\nkit=1\ncopy=1", None).unwrap();
        assert!(v.item.unwrap().fault.is_some());
        assert_eq!(hex("12zz"), 0x12);
        assert_eq!(leading_int(" -3x"), -3);
        assert_eq!(words(&"\u{e9}".repeat(40)).len(), 62);
    }

    #[test]
    fn dents_take_the_player_s_shares_and_keep_needs_its_joints() {
        let ini = "[car]\ncode=1\n[dents]\nprint=66f3e931\nends=0.4 ; front\nmiddle=0.8\n\
                   [keep]\nprint=66f3e931\njoints=5 17 44,48 3";
        let v = read(ini, None).unwrap();
        let shares = v.dents.unwrap();
        assert_eq!((shares.ends, shares.middle), (0.4, 0.8));
        assert!(shares.taken());
        assert_eq!(v.joints, [5, 17, 44]);
        assert!(v.wants(Ask::Keep) && v.wants(Ask::Dents));
        let theirs = read(ini, Some("[dents]\nends=1\nmiddle=")).unwrap();
        let shares = theirs.dents.unwrap();
        assert_eq!((shares.ends, shares.middle), (1.0, 0.0));
        let whole = read("[car]\ncode=1\n[dents]\nprint=1", None).unwrap();
        assert!(!whole.dents.unwrap().taken());
        let over = Shares {
            ends: 1.5,
            middle: 0.5,
        };
        assert!(!over.taken());
        let no_joints = read("[car]\ncode=1\n[keep]\nprint=1\njoints=x", None).unwrap();
        assert!(!no_joints.wants(Ask::Keep) && no_joints.dents.is_none());
        assert_eq!(leading_float(" 0.25cm"), 0.25);
        assert_eq!(leading_float("x"), 0.0);
    }

    /// Valet's sample lines, with lines it passes by: a bar's numbers cut to 16 bits, a point
    /// with three numbers, a line that does not start with its word.
    #[test]
    fn glow_takes_bars_and_points_as_valet_reads_them() {
        let text = "bar 0xb0fefe56 0 2\r\nbar 7b5e036f 65537 1 ; one\npoint 1 -2.5 0.25 0.5\n\
                    point 0 0 1\n point 9 9 9 9\npoint 3 4 5 1e0\nbar x 1 1\n";
        let g = glow(text, 7).unwrap();
        assert_eq!(g.model, 7);
        assert_eq!(
            g.bars,
            [
                Bar {
                    lamp: 0xb0fe_fe56,
                    first: 0,
                    count: 2
                },
                Bar {
                    lamp: 0x7b5e_036f,
                    first: 1,
                    count: 1
                }
            ]
        );
        assert_eq!(g.points, [[1.0, -2.5, 0.25, 0.5], [3.0, 4.0, 5.0, 1.0]]);
        assert_eq!(glow("point 1 2 3 4", 7), Err(Error::NoBars));
        assert_eq!(
            glow("bar 1f 1 1\npoint 1 2 3 4", 7),
            Err(Error::PastPoints { lamp: 0x1f })
        );
        let many = "point 0 0 0 0\n".repeat(POINTS + 1);
        let g = glow(&format!("bar 1 0 1\n{many}"), 7).unwrap();
        assert_eq!(g.points.len(), POINTS);
        assert!(
            Error::PastPoints { lamp: 0x1f }
                .to_string()
                .contains("0000001f")
        );
    }
}
