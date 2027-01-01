//! Valet's lamps (`valet_lights.txt`) as data: a light preset of the car's own, which VISE loads
//! as an add-on archetype file, and the car's lamp rows pointed at it.
//!
//! A lamp row of a car's `lights.zmt` (type `ba860a07`) names, by its 64-bit key and a group, the
//! light preset the game makes the lamp's lights from: an archetype of the game's
//! `am_lights_proxy.ztyp` (`levels.rpf`, nested archive [`ARCHIVE`], entry [`ENTRY`]), whose light
//! extension (`7af058f7`) holds the groups, each with its light rows (`f54b227b`). Many cars share
//! a preset, so Valet sets each light as the game makes it (`f_made`). Here, for a car with lamps
//! ([`Lamps`]), [`apply`] copies the archetype its lamp rows name under a name of the car's own
//! ([`file_name`]), with one group per lamp line and preset group it matches: the preset group's
//! rows with Valet's values set. The car's matching lamp rows then name that archetype and group;
//! no other car's lamps change. The file is the game's whole, as VISE's `stream-prop` makes an
//! add-on archetype file: only the new archetype is listed, the rest stays unreferenced.
//!
//! What is checked first, and refused otherwise: the record types and sizes of the presets file
//! ([`Presets::parse`]) and of the car's lamp rows. Layout: FORMATS.md -> "Valet (`valet.ini`)".
//!
//! After Valet's `src/loader/features.c` (`f_made`, `f_there`, `f_half`, `f_whole`; H4zeyaf,
//! <https://github.com/H4zeyaf/Valet>, `d5a3df0`), and VISE's `scripts/stream-prop/map_types.py`
//! (`make`, `_grow_block`).

use std::fmt;

use vicerpf_core::hash::joaat;

use crate::hash::name_hash;
use crate::ir::lamps::{Lamp, Lamps};
use crate::le;

mod layout;
mod pso;
mod ztyp;

use layout::{ARCHETYPE, GROUP, LIGHT, LIGHTS, ROOT, Source, archetypes, group, put};
use pso::{Pso, Spec, T_HASH, T_HASH64, T_VEC3, Want, Words};

type R<T> = Result<T, Error>;

/// Where the game keeps its light presets: `am_lights_proxy.ztyp`, entry [`ENTRY`] of the nested
/// archive [`ARCHIVE`] of [`FILE`].
pub const FILE: &str = "levels.rpf";
pub const ARCHIVE: u64 = 0x611e_d07d_4850_d4cc;
pub const ENTRY: u64 = 0x7a6d_fc42_12c5_aa60;
/// The extension of a car's preset file.
pub const EXT: &str = "ztyp";
/// What ends the name of a car's preset, `<car>_valet_lamps`, and of its groups,
/// `<car>_valet_lamp_<n>`.
const PRESET_END: &str = "_valet_lamps";
const GROUP_END: &str = "_valet_lamp_";

/// The presets the game tells apart by their key as it makes a lamp's lights (0x14014ab81 to
/// 0x14014abd4): the siren, headlight, other headlight and searchlight proxies. A lamp row of one
/// keeps it.
const BY_KEY: [u64; 4] = [
    0x3c03_4112_c0ae_7d80,
    0x2c9f_9d62_92f4_c1ac,
    0xe9e7_bce0_e111_fc4e,
    0xf2b6_d0cb_e6b1_e19b,
];

/// A car's lamp row: the lamp's code, its preset's key and group, its offset on its joint.
const CODE: usize = 0;
const PRESET: usize = 0x08;
const PRESET_GROUP: usize = 0x10;
const OFFSET: usize = 0x30;
const LAMP_ROW: Spec = Spec {
    what: "lamp row",
    tag: 0xBA86_0A07,
    size: 0x40,
    fields: &[
        Want {
            name: 0xE6E1_7F14,
            offset: CODE,
            code: T_HASH,
            element: None,
        },
        Want {
            name: 0xEA42_CB63,
            offset: PRESET,
            code: T_HASH64,
            element: None,
        },
        Want {
            name: 0x0665_32DD,
            offset: PRESET_GROUP,
            code: T_HASH,
            element: None,
        },
        Want {
            name: 0x0116_6164,
            offset: OFFSET,
            code: T_VEC3,
            element: None,
        },
    ],
};

/// How near a lamp row's offset is to a lamp's to be its (`f_there`).
const NEAR: f32 = 0.0002;

/// Why the lamps are not put in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// No `0DRP` at +0x10.
    NotPso,
    PastEnd {
        at: usize,
    },
    NotVirtual(u64),
    TooLarge,
    NoType(u32),
    TypeTwice(u32),
    RowSize {
        what: &'static str,
        size: usize,
        want: usize,
    },
    Field {
        what: &'static str,
        offset: usize,
    },
    NotAPool(u64),
    PastPool(u64),
    /// A reference into a pool of another type than the one it should name.
    WrongPool {
        r: u64,
        tag: u32,
    },
    NotWholeRows(&'static str),
    /// An array whose two count words differ.
    Counts {
        at: usize,
    },
    /// No pool of this type to add rows to.
    NoPool(&'static str),
    NoPreset(u64),
    /// The preset has no light extension, or more than one.
    NoLights(u64),
    NoGroup {
        preset: u64,
        group: u32,
    },
    /// Two groups of the car's preset would have the same key.
    KeyTwice(u32),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotPso => f.write_str("not a PSO resource (no 0DRP at +0x10)"),
            Self::PastEnd { at } => write!(f, "a word at 0x{at:x} is past the end"),
            Self::NotVirtual(p) => write!(f, "pointer 0x{p:x} is not into the virtual section"),
            Self::TooLarge => f.write_str("an offset is too large for the resource"),
            Self::NoType(t) => write!(f, "its schema has no type {t:08x}"),
            Self::TypeTwice(t) => write!(f, "its schema has type {t:08x} twice"),
            Self::RowSize { what, size, want } => {
                write!(f, "a {what} is {size} bytes, not {want}")
            }
            Self::Field { what, offset } => {
                write!(f, "a {what} has not the field expected at +0x{offset:x}")
            }
            Self::NotAPool(r) => write!(f, "reference {r:x} names no pool"),
            Self::PastPool(r) => write!(f, "reference {r:x} is past its pool"),
            Self::WrongPool { r, tag } => {
                write!(f, "reference {r:x} is into a pool of {tag:08x}")
            }
            Self::NotWholeRows(what) => write!(f, "a pool of {what}s is not whole rows"),
            Self::Counts { at } => write!(f, "the array at 0x{at:x} has two counts"),
            Self::NoPool(what) => write!(f, "no pool of {what}s"),
            Self::NoPreset(p) => write!(f, "no preset {p:016x} among the game's"),
            Self::NoLights(p) => write!(f, "preset {p:016x} has not one light extension"),
            Self::NoGroup { preset, group } => {
                write!(f, "preset {preset:016x} has no group {group:08x}")
            }
            Self::KeyTwice(k) => write!(f, "two groups would have the key {k:08x}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<le::Short> for Error {
    fn from(e: le::Short) -> Self {
        Self::PastEnd { at: e.at }
    }
}

/// The game's presets file, checked to be laid out as [`apply`] reads and writes it.
#[derive(Debug, Clone)]
pub struct Presets {
    bytes: Vec<u8>,
}

impl Presets {
    /// `bytes`, the decoded `am_lights_proxy.ztyp`, checked.
    ///
    /// # Errors
    /// It is not a PSO resource, a record type of it has another size or its fields elsewhere,
    /// or its archetypes do not read.
    pub fn parse(bytes: Vec<u8>) -> R<Self> {
        let p = Pso::parse(&bytes)?;
        for spec in [&ROOT, &ARCHETYPE, &LIGHTS, &GROUP, &LIGHT] {
            p.check(spec)?;
        }
        archetypes(&p)?;
        Ok(Self { bytes })
    }
}

/// Whether the lamp row at `row` is `lamp`'s (`f_there`): its code, and its offset when the lamp
/// gives one.
fn is_of(w: Words<'_>, row: usize, lamp: &Lamp) -> R<bool> {
    if w.u32(row + CODE)? != lamp.code {
        return Ok(false);
    }
    let Some(at) = lamp.at else {
        return Ok(true);
    };
    for (i, want) in at.into_iter().enumerate() {
        let got = f32::from_bits(w.u32(row + OFFSET + size_of::<f32>() * i)?);
        let near = (got - want).abs() < NEAR;
        if !near {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Which preset group each lamp row of the car takes: (row, source index), the sources, and lines
/// for the log of the lamps that change nothing.
#[derive(Debug, Default)]
struct Matched {
    rows: Vec<(usize, usize)>,
    sources: Vec<Source>,
    lines: Vec<String>,
}

/// Matches the lamp rows of `lights` (the car's `lights.zmt`, read) with `lamps`, each row with the
/// first lamp that is its, and the presets of `p`.
fn matched(p: &Pso<'_>, lamps: &[Lamp], lights: &Pso<'_>) -> R<Matched> {
    let w = lights.b;
    let mut out = Matched::default();
    let mut used = vec![false; lamps.len()];
    for row in lights.rows(&LAMP_ROW)? {
        let Some(lamp) = first_of(w, row, lamps)? else {
            continue;
        };
        used[lamp] = true;
        let source = Source {
            lamp,
            preset: w.u64(row + PRESET)?,
            group: w.u32(row + PRESET_GROUP)?,
        };
        match left(p, source) {
            Some(why) => out.note(format!(
                "lamp {:08x}: a row left as it is; {why}",
                lamps[lamp].code
            )),
            None => out.take(row, source),
        }
    }
    for (lamp, _) in lamps.iter().zip(used).filter(|(_, u)| !*u) {
        out.note(format!(
            "lamp {:08x}: no lamp row of the car's lights has it",
            lamp.code
        ));
    }
    Ok(out)
}

impl Matched {
    /// The row at `row` takes `source`.
    fn take(&mut self, row: usize, source: Source) {
        let k = self.sources.iter().position(|s| *s == source);
        let k = k.unwrap_or_else(|| {
            self.sources.push(source);
            self.sources.len() - 1
        });
        self.rows.push((row, k));
    }

    /// A line for the log, once.
    fn note(&mut self, line: String) {
        if !self.lines.contains(&line) {
            self.lines.push(line);
        }
    }
}

/// The first of `lamps` that the lamp row at `row` is of.
fn first_of(w: Words<'_>, row: usize, lamps: &[Lamp]) -> R<Option<usize>> {
    for (i, lamp) in lamps.iter().enumerate() {
        if is_of(w, row, lamp)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// Why a lamp row that names `source` keeps its preset, if it does: the game tells the preset by
/// its key, or `p` has not the preset group.
fn left(p: &Pso<'_>, source: Source) -> Option<String> {
    if BY_KEY.contains(&source.preset) {
        return Some(format!(
            "the game tells its preset {:016x} by its key",
            source.preset
        ));
    }
    group(p, source).err().map(|e| e.to_string())
}

/// The name of the car's preset, and of its file with [`EXT`]: `<car>_valet_lamps`.
#[must_use]
pub fn file_name(car: &str) -> String {
    format!("{}{PRESET_END}", car.to_ascii_lowercase())
}

/// The key of the group of the car's preset for `sources[k]`: `<car>_valet_lamp_<n>` for the
/// `n`th lamp (from 1), with `_<m>` after it for the `m`th other preset group the lamp's rows name.
fn group_key(car: &str, sources: &[Source], k: usize) -> u32 {
    let lamp = sources[k].lamp;
    let before = sources[..k].iter().filter(|s| s.lamp == lamp).count();
    let car = car.to_ascii_lowercase();
    let name = if before == 0 {
        format!("{car}{GROUP_END}{}", lamp + 1)
    } else {
        format!("{car}{GROUP_END}{}_{before}", lamp + 1)
    };
    joaat(&name)
}

/// A car's lamps to put in: the car's name and its lamps.
#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub car: &'a str,
    pub lamps: &'a Lamps,
}

/// What a car's lamps make.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Made {
    /// The car's preset file, decoded (named [`file_name`] with [`EXT`]); `None` when no lamp row
    /// takes one.
    pub file: Option<Vec<u8>>,
    /// What was done and what was left, for the log.
    pub lines: Vec<String>,
}

/// Gives the car of `request` a preset of its own made from `presets`.
///
/// Its file, and the matching rows of `lights` (the car's `lights.zmt`, decoded) pointed at it.
/// The first preset its rows name is the one copied (its drawable kept); each group is its lamp's
/// preset group's rows with the lamp's values set.
///
/// # Errors
/// `lights` is not a PSO resource whose lamp rows are laid out as expected, or the preset does
/// not go in.
pub fn apply(presets: &Presets, request: Request<'_>, lights: &mut [u8]) -> R<Made> {
    let p = Pso::parse(&presets.bytes)?;
    let rows = Pso::parse(lights)?;
    rows.check(&LAMP_ROW)?;
    let m = matched(&p, &request.lamps.lamps, &rows)?;
    let mut made = Made {
        file: None,
        lines: m.lines,
    };
    let Some(first) = m.sources.first() else {
        return Ok(made);
    };
    let name = file_name(request.car);
    let keys: Vec<u32> = (0..m.sources.len())
        .map(|k| group_key(request.car, &m.sources, k))
        .collect();
    if let Some(k) = keys
        .iter()
        .find(|k| keys.iter().filter(|o| o == k).count() > 1)
    {
        return Err(Error::KeyTwice(*k));
    }
    let groups: Vec<ztyp::Group> = m
        .sources
        .iter()
        .zip(&keys)
        .map(|(s, key)| ztyp::Group {
            key: *key,
            source: *s,
            lamp: request.lamps.lamps[s.lamp],
        })
        .collect();
    let preset = ztyp::Preset {
        name: &name,
        template: first.preset,
        groups: &groups,
        haze: request.lamps.haze,
    };
    made.file = Some(ztyp::write(&p, &preset)?);
    let key = name_hash(&name);
    for &(row, k) in &m.rows {
        put(lights, row + PRESET, key.to_le_bytes())?;
        put(lights, row + PRESET_GROUP, keys[k].to_le_bytes())?;
    }
    made.lines.push(format!(
        "{} lamp rows on a light preset of the car's own ({name}.{EXT}, {} groups, from preset {:016x})",
        m.rows.len(),
        groups.len(),
        first.preset
    ));
    Ok(made)
}

#[cfg(test)]
#[expect(
    clippy::redundant_pub_crate,
    reason = "`pub(crate)`: the synthetic presets and lights, for the s21 build's tests"
)]
pub(crate) mod tests;
