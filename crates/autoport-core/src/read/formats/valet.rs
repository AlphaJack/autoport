//! Valet's `valet.ini`: what an s21 car asks of Valet, beside its `s21car.json`.
//!
//! An INI file as Windows' `GetPrivateProfileString` reads it: sections and keys in any case, the
//! first of each counting, a value cut at `;` and trimmed. A player's `<car>.ini` beside the car's
//! switch goes before the car's own `[gauges]`. What each section asks, and what Autoport makes of
//! it: FORMATS.md -> "Valet (`valet.ini`)"; written into the game's tables by `write/valet.rs`.
//!
//! After Valet's `src/loader/features.c` (`f_ini`, `f_setting`, `f_hex`, `f_name_code`,
//! `f_read_car`; H4zeyaf, <https://github.com/H4zeyaf/Valet>, `d5a3df0`), and its
//! `docs/valet-ini.md`.

use std::collections::BTreeSet;
use std::fmt;

use vicerpf_core::hash::joaat;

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
/// Longest text Valet hands the script hook.
const WORDS: usize = 63;
const COMMENT: char = ';';
const HEX: u32 = 16;

/// Why a `valet.ini` asks nothing of Valet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No `[car] code`: Valet leaves the car alone.
    NoCode,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoCode => write!(f, "{FILE}: no [{CAR}] {CODE}, left alone"),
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
    /// `[keep] print`: parts that stay on.
    Keep,
}

/// What a `valet.ini` asks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    fn parse(text: &str) -> Self {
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

    /// The value of `key` in `section`, the first of each; `None` when not there or empty.
    fn get(&self, at: Key<'_>) -> Option<&str> {
        let Key { section, key } = at;
        let keys = &self
            .sections
            .iter()
            .find(|(s, _)| s.eq_ignore_ascii_case(section))?
            .1;
        let (_, v) = keys.iter().find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        Some(v.as_str()).filter(|v| !v.is_empty())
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
struct Key<'a> {
    section: &'a str,
    key: &'a str,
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

/// The leading hex number of `v` (`strtoull(v, NULL, 16)`); 0 for none.
fn hex(v: &str) -> u64 {
    let v = v.trim_start();
    let v = v
        .strip_prefix("0x")
        .or_else(|| v.strip_prefix("0X"))
        .unwrap_or(v);
    let end = v.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(v.len());
    u64::from_str_radix(&v[..end], HEX).unwrap_or(0)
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
            (Ask::Dents, ini.hex(DENTS_PRINT) != 0),
            (Ask::Keep, ini.hex(KEEP_PRINT) != 0),
        ]
        .into_iter()
        .filter_map(|(a, on)| on.then_some(a))
        .collect(),
        item: item(&ini),
        parts: parts(&ini),
        texts: texts(&ini),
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
}
