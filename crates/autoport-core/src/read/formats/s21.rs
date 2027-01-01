//! s21carloader car folders: `s21car.json` lists grafts (new archive entries cloned `like` a stock
//! one) and the car's parts of the shared lists. Built at start by `s21cars.rs`.
//!
//! A car can also come packed in its own DLL ([`dll_files`]).

use std::fmt;

use serde_json::Value;

use crate::ir::s21::{
    APPEND_MAGIC, Append, Block, Change, DIFF_CHANGES, DIFF_COUNT, DIFF_FNV, DIFF_RESERVED,
    DIFF_SIZE, Diff, FRAGMENT_ALIGN, FRAGMENT_FIXES, FRAGMENT_HEAD, FRAGMENT_MAGIC,
    FRAGMENT_RECORDS, FRAGMENT_TYPES, Fragment, Item, Items, Moved, Place, Reference, WALK_ENTRY,
    WalkEntry,
};
use crate::names::{Name as _, PartKind, S21File, S21Key};

/// Why an `s21car.json`, or a DLL that should hold one, does not read.
#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    /// `at` (a graft, a part or the car) lacks the text `key`.
    NoText {
        at: String,
        key: S21Key,
    },
    /// `at`'s `key` is there but not text.
    NotText {
        at: String,
        key: S21Key,
    },
    NotList {
        key: S21Key,
    },
    /// A graft's `ty` is not a 32-bit number.
    NotNumber {
        at: String,
    },
    NotPe,
    /// An `S21PTCH1` file is cut short, or names a file outside the game.
    Patch(String),
    /// The DLL's record of `s21car.json` does not read.
    RecordCut,
    /// An `S21DIFF1` file is not one, or is cut short or of the wrong length.
    Diff(&'static str),
    /// An `S21REG01` file is not one, or is cut short or of the wrong length.
    Fragment(&'static str),
    /// An `S21PSIN1` file is not one, or is cut short or too long.
    Append(&'static str),
    /// A `.s21walk` file is not one walk entry.
    Walk(&'static str),
    /// A `.s21tints` file is not UTF-8 text.
    Tints(&'static str),
    NoTable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "s21car.json: {e}"),
            Self::NoText { at, key } => write!(f, "s21car.json: {at} has no text `{key}`"),
            Self::NotText { at, key } => write!(f, "s21car.json: {at}: `{key}` is not text"),
            Self::NotList { key } => write!(f, "s21car.json: `{key}` is not a list"),
            Self::NotNumber { at } => write!(f, "s21car.json: {at}: `ty` is not a number"),
            Self::NotPe => f.write_str("not a 64-bit PE image"),
            Self::Patch(why) => write!(f, "S21PTCH1: {why}"),
            Self::RecordCut => f.write_str("the s21car.json record is cut off"),
            Self::Diff(why)
            | Self::Fragment(why)
            | Self::Append(why)
            | Self::Walk(why)
            | Self::Tints(why) => f.write_str(why),
            Self::NoTable => f.write_str("no s21 file table"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Car {
    pub name: String,
    pub grafts: Vec<Graft>,
    pub parts: Vec<Part>,
    /// The kinds of the parts s21 does not know, as the file spells them: left out.
    pub unknown_parts: Vec<String>,
    pub register: Option<String>,
    /// `S21PTCH1` texture patches (file names).
    pub patches: Vec<String>,
    /// Whether the car goes on the game's car list (`vehiclecontent`): hazey's cars say
    /// `"content": false`, having no sheets of their own there (hazeybuild `main.rs`).
    pub content: bool,
    /// `"live_dials"`: zVipeer's `0-zvipeer-cars.dll` puts the car on the game's list of live
    /// dials (`data/dials`) at start, its donor's row under the car's model key, as a shared graft
    /// of its own; Autoport adds the same row (`write/valet.rs`).
    pub live_dials: bool,
    /// The stock car whose engine sound it takes (`crate::sound`): `"sound"` (hazey's cars, for
    /// `hazeyloader.dll`) or `"audio"` (`LNcarLoader`'s `LNbuild`).
    pub sound: Option<String>,
}

/// One same-length byte range of an `S21PTCH1` texture patch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchPart {
    pub offset: u64,
    /// FNV-1a of the game's own bytes there.
    pub old_fnv: u64,
    /// Where the new bytes are in the patch file.
    pub at: usize,
    pub len: usize,
}

/// An `S21PTCH1` texture patch: byte ranges of one game file (s21build `main.rs:patch_build`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// The game file, `/`-separated.
    pub file: String,
    /// Its size, as the patch was made for.
    pub size: u64,
    pub parts: Vec<PatchPart>,
}

pub const PATCH_MAGIC: &[u8] = b"S21PTCH1";
pub use crate::ir::s21::DIFF_MAGIC;
const U32: usize = size_of::<u32>();
/// `S21PTCH1` header fields (layout: `FORMATS.md`).
const PATCH_PARTS: usize = 12;
const PATCH_SIZE: usize = 16;
const PATCH_PATH_LEN: usize = 24;
const PATCH_PATH: usize = 28;
/// A part's start count and FNV-1a, and the bytes before its starts.
const PART_STARTS: usize = 24;
const PART_FNV: usize = 32;
const PART_HEAD: usize = 40;

/// Decodes an `S21DIFF1` file (`.s21diff`, layout: [`crate::ir::s21::Diff`]).
///
/// # Errors
/// Not an `S21DIFF1` file, a change past its end, or of the wrong length.
pub fn diff(d: &[u8]) -> Result<Diff, Error> {
    if !d.starts_with(DIFF_MAGIC) {
        return Err(Error::Diff("not an S21DIFF1 file"));
    }
    let wrong = || Error::Diff("S21DIFF1 of the wrong length");
    let outside = || Error::Diff("a change outside");
    let bytes = |at: usize, n: usize| d.get(at..at.checked_add(n)?);
    let u32_at =
        |at: usize| -> Option<u32> { Some(u32::from_le_bytes(bytes(at, U32)?.try_into().ok()?)) };
    let u64_at =
        |at: usize| -> Option<u64> { Some(u64::from_le_bytes(bytes(at, U64)?.try_into().ok()?)) };
    let size = u64_at(DIFF_SIZE).ok_or_else(wrong)?;
    let fnv = u64_at(DIFF_FNV).ok_or_else(wrong)?;
    let count = u32_at(DIFF_COUNT).ok_or_else(wrong)?;
    let reserved = u32_at(DIFF_RESERVED).ok_or_else(wrong)?;
    let mut at = DIFF_CHANGES;
    let mut changes = Vec::new();
    for _ in 0..count {
        let offset = u32_at(at).ok_or_else(outside)?;
        let len = u32_at(at + U32).ok_or_else(outside)?;
        at += 2 * U32;
        let len = usize::try_from(len).map_err(|_| outside())?;
        let change = bytes(at, len).ok_or_else(outside)?;
        at += len;
        changes.push(Change {
            at: offset,
            bytes: change.to_vec(),
        });
    }
    if at != d.len() {
        return Err(wrong());
    }
    Ok(Diff {
        size,
        fnv,
        reserved,
        changes,
    })
}

/// Decodes an `S21REG01` file (`.s21reg`, layout: [`crate::ir::s21::Fragment`]).
///
/// # Errors
/// Not an `S21REG01` file, a block past its end, or of the wrong length.
pub fn fragment(f: &[u8]) -> Result<Fragment, Error> {
    if f.len() < FRAGMENT_HEAD || !f.starts_with(FRAGMENT_MAGIC) {
        return Err(Error::Fragment("not an S21REG01 file"));
    }
    let outside = || Error::Fragment("an S21REG01 block outside");
    let u32_at = |at: usize| -> Result<u32, Error> {
        let b = f.get(at..at + U32).ok_or_else(outside)?;
        Ok(u32::from_le_bytes(b.try_into().map_err(|_| outside())?))
    };
    let count = |at: usize| usize::try_from(u32_at(at)?).map_err(|_| outside());
    let (blocks, records, fixes) = (
        count(FRAGMENT_TYPES)?,
        count(FRAGMENT_RECORDS)?,
        count(FRAGMENT_FIXES)?,
    );
    let mut at = FRAGMENT_HEAD;
    let mut out = Fragment::default();
    for _ in 0..blocks {
        let kind = u32_at(at)?;
        let len = count(at + U32)?;
        at += 2 * U32;
        let bytes = f.get(at..at + len).ok_or_else(outside)?.to_vec();
        out.blocks.push(Block { kind, bytes });
        at += len.next_multiple_of(FRAGMENT_ALIGN);
    }
    if at + 2 * U32 * (records + fixes) != f.len() {
        return Err(Error::Fragment("S21REG01 of the wrong length"));
    }
    for n in 0..records + fixes {
        let place = Place {
            block: u32_at(at)?,
            at: u32_at(at + U32)?,
        };
        if n < records {
            out.records.push(place);
        } else {
            out.fixes.push(place);
        }
        at += 2 * U32;
    }
    Ok(out)
}

/// An `S21PSIN1` file being read: its bytes and where the next number is.
struct Words<'a> {
    f: &'a [u8],
    at: usize,
}

impl Words<'_> {
    fn bytes(&mut self, n: usize) -> Result<&[u8], Error> {
        let end = self.at.checked_add(n);
        let b = (end.and_then(|e| self.f.get(self.at..e)))
            .ok_or(Error::Append("S21PSIN1 cut short"))?;
        self.at += n;
        Ok(b)
    }

    fn word(&mut self) -> Result<u32, Error> {
        let b = self.bytes(U32)?;
        Ok(u32::from_le_bytes(
            b.try_into()
                .map_err(|_| Error::Append("S21PSIN1 cut short"))?,
        ))
    }

    fn count(&mut self) -> Result<usize, Error> {
        usize::try_from(self.word()?).map_err(|_| Error::Append("an S21PSIN1 count too large"))
    }

    fn place(&mut self) -> Result<Place, Error> {
        let block = self.word()?;
        Ok(Place {
            block,
            at: self.word()?,
        })
    }

    /// Items for the array at `array`: their size and count, (with a moved array's alignment
    /// between, by `align`) the items, then each one's references.
    fn items(&mut self, array: Place, align: Option<&mut u32>) -> Result<Items, Error> {
        let size = self.word()?;
        let n = self.count()?;
        if let Some(a) = align {
            *a = self.word()?;
        }
        let len = usize::try_from(size).map_err(|_| Error::Append("an S21PSIN1 item too large"))?;
        let mut items = Vec::new();
        for _ in 0..n {
            let bytes = self.bytes(len)?.to_vec();
            items.push(Item {
                bytes,
                references: Vec::new(),
            });
        }
        for i in &mut items {
            for _ in 0..self.count()? {
                let at = self.word()?;
                i.references.push((at, self.place()?));
            }
        }
        Ok(Items { array, size, items })
    }
}

/// Decodes an `S21PSIN1` file (`.s21models`, `.s21rims`, `.s21handling`; layout:
/// [`crate::ir::s21::Append`]).
///
/// # Errors
/// Not an `S21PSIN1` file, cut short, or with bytes after its end.
pub fn append(f: &[u8]) -> Result<Append, Error> {
    if !f.starts_with(APPEND_MAGIC) {
        return Err(Error::Append("not an S21PSIN1 file"));
    }
    let mut w = Words {
        f,
        at: APPEND_MAGIC.len(),
    };
    let parts = w.count()?;
    let fixes = w.count()?;
    let appended = w.count()?;
    let moved = w.count()?;
    let mut out = Append::default();
    for _ in 0..parts {
        let block = w.word()?;
        let n = w.count()?;
        let bytes = w.bytes(n)?.to_vec();
        out.parts.push(crate::ir::s21::Part { block, bytes });
    }
    for _ in 0..fixes {
        let from = w.place()?;
        out.fixes.push(Reference {
            from,
            to: w.place()?,
        });
    }
    for _ in 0..appended {
        let array = w.place()?;
        out.appended.push(w.items(array, None)?);
    }
    for _ in 0..moved {
        let array = w.place()?;
        let mut align = 0;
        let items = w.items(array, Some(&mut align))?;
        out.moved.push(Moved { items, align });
    }
    if w.at != f.len() {
        return Err(Error::Append("bytes after an S21PSIN1's end"));
    }
    Ok(out)
}

/// Decodes a `.s21walk` file: one walk entry, its key and value (little-endian `u64` each).
///
/// # Errors
/// Not [`WALK_ENTRY`] bytes long.
pub fn walk(f: &[u8]) -> Result<WalkEntry, Error> {
    let f =
        <[u8; WALK_ENTRY]>::try_from(f).map_err(|_| Error::Walk("a walk entry is not 16 bytes"))?;
    let (key, value) = f.split_at(size_of::<u64>());
    let word = |b: &[u8]| u64::from_le_bytes(b.try_into().unwrap_or_default());
    Ok(WalkEntry {
        key: word(key),
        value: word(value),
    })
}

/// Decodes a `.s21tints` file: tint items, XML text.
///
/// # Errors
/// Not UTF-8.
pub fn tints(f: Vec<u8>) -> Result<String, Error> {
    String::from_utf8(f).map_err(|_| Error::Tints("tint items that are not UTF-8 text"))
}

/// Reads an `S21PTCH1` file (layout: `FORMATS.md`, "s21 shared lists"). Only same-length parts
/// are taken.
///
/// # Errors
/// Cut short, a path outside the game, or a part that changes the file's length.
pub fn read_patch(b: &[u8]) -> Result<Patch, Error> {
    let cut = || Error::Patch("cut short".into());
    let bytes = |o: usize, n: usize| b.get(o..o + n).ok_or_else(cut);
    let u32_at = |o: usize| -> Result<usize, Error> {
        let raw: [u8; U32] = bytes(o, U32)?.try_into().map_err(|_| cut())?;
        usize::try_from(u32::from_le_bytes(raw)).map_err(|_| cut())
    };
    let u64_at = |o: usize| -> Result<u64, Error> {
        let raw: [u8; U64] = bytes(o, U64)?.try_into().map_err(|_| cut())?;
        Ok(u64::from_le_bytes(raw))
    };
    if !b.starts_with(PATCH_MAGIC) {
        return Err(Error::Patch("no magic".into()));
    }
    let (n, size, pl) = (
        u32_at(PATCH_PARTS)?,
        u64_at(PATCH_SIZE)?,
        u32_at(PATCH_PATH_LEN)?,
    );
    let path = bytes(PATCH_PATH, pl)?;
    let file = std::str::from_utf8(path)
        .map_err(|_| Error::Patch("the path is not text".into()))?
        .replace('\\', "/");
    if file.contains("..") || file.contains(':') || file.starts_with('/') {
        return Err(Error::Patch(format!("{file}: not a game file")));
    }
    let mut at = PATCH_PATH + pl;
    let mut parts = Vec::new();
    for _ in 0..n {
        let offset = u64_at(at)?;
        let old = u64_at(at + U64)?;
        let new = u64_at(at + 2 * U64)?;
        let starts = u32_at(at + PART_STARTS)?;
        let old_fnv = u64_at(at + PART_FNV)?;
        if old != new {
            return Err(Error::Patch(format!(
                "a part at 0x{offset:x} changes the length"
            )));
        }
        let len = usize::try_from(new).map_err(|_| cut())?;
        at += PART_HEAD + U64 * starts;
        if b.len() < at + len {
            return Err(cut());
        }
        parts.push(PatchPart {
            offset,
            old_fnv,
            at,
            len,
        });
        at += len;
    }
    if at != b.len() {
        return Err(Error::Patch("trailing bytes".into()));
    }
    Ok(Patch { file, size, parts })
}

/// The resource type of a model (`.zft`).
pub const MODEL_TYPE: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Graft {
    pub file: String,
    pub archive: Option<String>,
    pub name: String,
    /// Resource type; absent for an entry that replaces one already in the archive.
    pub ty: Option<u32>,
    pub like: Option<String>,
    pub path: String,
    /// For an `S21DIFF1` file: the entry it changes, when not the one in `like`.
    pub from: Option<String>,
    pub from_archive: Option<String>,
    /// Bytes of a resource's virtual block (0: not a resource).
    pub virt: u64,
    /// Names (64-bit keys, hex) of textures the entry needs besides its donor's.
    pub needs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kind: PartKind,
    pub path: String,
}

fn text(v: &Value, key: S21Key, at: &str) -> Result<String, Error> {
    v.get(key.as_str())
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| Error::NoText {
            at: at.to_owned(),
            key,
        })
}

fn opt_text(v: &Value, key: S21Key, at: &str) -> Result<Option<String>, Error> {
    match v.get(key.as_str()) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Error::NotText {
            at: at.to_owned(),
            key,
        }),
    }
}

/// Whether `key` is set: there, and not `null`, `false`, `""` or `"no"`.
fn is_set(v: &Value, key: S21Key) -> bool {
    match v.get(key.as_str()) {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty() && !s.eq_ignore_ascii_case("no"),
        Some(_) => true,
    }
}

fn list(v: &Value, key: S21Key) -> Result<&[Value], Error> {
    match v.get(key.as_str()) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(a)) => Ok(a),
        Some(_) => Err(Error::NotList { key }),
    }
}

/// A car's manifest, in its folder.
pub const FILE: &str = "s21car.json";
/// The description of the grafts of a loader's `shared` folder.
pub const SHARED_JSON: &str = "shared.json";
/// The folder, in s21carloader's own, of grafts given whatever cars are on.
pub const SHARED_DIR: &str = "shared";
/// The folders s21carloader, `LNcarLoader` and hazey's fork keep their own files in, below
/// `mods\`, lowercase.
pub const LOADER_DIRS: [&str; 3] = ["s21carloader", "lncarloader", "hazeyloader"];

/// The grafts of a description: `s21car.json`, or the `shared.json` of s21carloader's (and
/// `LNcarLoader`'s) `shared` folder, grafts given whatever cars are on (s21build `main.rs`).
///
/// # Errors
/// `grafts` is not a list of grafts this reader knows.
fn grafts_of(v: &Value) -> Result<Vec<Graft>, Error> {
    list(v, S21Key::Grafts)?
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let at = format!("graft {i}");
            let ty = match g.get(S21Key::Ty.as_str()) {
                None | Some(Value::Null) => None,
                Some(t) => Some(
                    t.as_u64()
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or_else(|| Error::NotNumber { at: at.clone() })?,
                ),
            };
            Ok(Graft {
                file: text(g, S21Key::File, &at)?,
                archive: opt_text(g, S21Key::Archive, &at)?,
                name: text(g, S21Key::Name, &at)?,
                ty,
                like: opt_text(g, S21Key::Like, &at)?,
                path: text(g, S21Key::Path, &at)?,
                from: opt_text(g, S21Key::From, &at)?,
                from_archive: opt_text(g, S21Key::FromArchive, &at)?,
                virt: g
                    .get(S21Key::Virt.as_str())
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                needs: list(g, S21Key::Needs)?
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .collect()
}

/// The grafts of a `shared.json`, as `grafts_of` reads them.
///
/// # Errors
/// The text is not JSON, or its `grafts` do not read.
pub fn read_grafts(json: &str) -> Result<Vec<Graft>, Error> {
    let v: Value = serde_json::from_str(json).map_err(Error::Json)?;
    grafts_of(&v)
}

/// # Errors
/// The text is not an `s21car.json` this reader knows.
pub fn read(json: &str) -> Result<Car, Error> {
    let v: Value = serde_json::from_str(json).map_err(Error::Json)?;
    let grafts = grafts_of(&v)?;
    let mut parts = Vec::new();
    let mut unknown_parts = Vec::new();
    for (i, p) in list(&v, S21Key::Parts)?.iter().enumerate() {
        let at = format!("part {i}");
        let kind = text(p, S21Key::Kind, &at)?;
        let path = text(p, S21Key::Path, &at)?;
        match PartKind::of(&kind) {
            Some(kind) => parts.push(Part { kind, path }),
            None => unknown_parts.push(kind),
        }
    }
    let sound = match opt_text(&v, S21Key::Sound, "the car")? {
        Some(s) => Some(s),
        None => opt_text(&v, S21Key::Audio, "the car")?,
    };
    Ok(Car {
        name: text(&v, S21Key::Name, "the car")?,
        grafts,
        parts,
        unknown_parts,
        register: opt_text(&v, S21Key::Register, "the car")?,
        patches: list(&v, S21Key::Patches)?
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        content: !matches!(v.get(S21Key::Content.as_str()), Some(Value::Bool(false))),
        live_dials: is_set(&v, S21Key::LiveDials),
        sound,
    })
}

/// A model's levels of detail, after its name.
const LODS: [&str; 3] = ["_hi", "_mid", "_lo"];

impl Car {
    /// The stock car its new models are made like: the first model graft whose `like` is a stock
    /// model's key, without its level of detail (`jugular_hi` -> `jugular`).
    #[must_use]
    pub fn like_donor(&self) -> Option<String> {
        (self.grafts.iter())
            .filter(|g| g.ty == Some(MODEL_TYPE))
            .find_map(|g| {
                let key = u64::from_str_radix(g.like.as_deref()?, crate::text::HEX).ok()?;
                let name = crate::game::stock::resource_name(key, [])?;
                let base = LODS.iter().find_map(|l| name.strip_suffix(l));
                Some(base.unwrap_or(&name).to_owned())
            })
    }
}

/// Shared tables a `.s21diff` file name points at: `dials.s21diff` -> `dials`, `rt_hi.s21diff` -> `rt`.
#[must_use]
pub fn table_of(file_name: &str) -> Option<String> {
    let stem = file_name.strip_suffix(".s21diff")?;
    let base = stem.split('_').next().unwrap_or(stem);
    Some(base.to_ascii_lowercase())
}

/// What starts the extension of every s21 file kind, known ([`S21File`]) or not.
const S21_EXT: &str = "s21";

/// The s21 files of the car's folder that its `s21car.json` does not name, each with why.
///
/// `files`: the folder's file names, lowercase; an s21 file is one of an [`S21File`] kind, or any
/// other `.s21*`. s21build reads only what the car names, so they are left out.
#[must_use]
pub fn unnamed(car: &Car, files: &[String]) -> Vec<String> {
    let in_json: Vec<String> = (car.grafts.iter().map(|g| g.path.as_str()))
        .chain(car.parts.iter().map(|p| p.path.as_str()))
        .chain(car.register.as_deref())
        .chain(car.patches.iter().map(String::as_str))
        .map(|p| {
            p.rsplit(['/', '\\'])
                .next()
                .unwrap_or(p)
                .to_ascii_lowercase()
        })
        .collect();
    files
        .iter()
        .filter(|n| !in_json.contains(n))
        .filter_map(|n| {
            let ext = n.rsplit_once('.')?.1;
            let kind = match S21File::of(ext) {
                Some(k) => k.as_str(),
                None if ext.starts_with(S21_EXT) => "an s21 kind s21build does not know",
                None => return None,
            };
            Some(format!(
                "{n}: left out, s21car.json does not name it ({kind})"
            ))
        })
        .collect()
}

/// Most files read from a DLL's table.
const MAX_DLL_FILES: usize = 4096;
const U64: usize = size_of::<u64>();
/// Bytes of a DLL table record: four `u64`.
const RECORD: usize = 4 * U64;
/// Longest file name a DLL table record may give.
const MAX_NAME: u64 = 255;

// A 64-bit PE image (Microsoft's PE format), as `pe_sections` reads it.
/// Where the DOS header keeps the offset of the PE signature.
const E_LFANEW: usize = 0x3c;
const PE_SIGNATURE: &[u8] = b"PE\0\0";
/// From the signature: the section count (`u16`).
const SECTION_COUNT: usize = 6;
/// From the signature: the optional header's size (`u16`).
const OPTIONAL_SIZE: usize = 20;
/// From the signature: the optional header.
const OPTIONAL: usize = 24;
/// The optional header's magic for a 64-bit image.
const PE32_PLUS: u16 = 0x20b;
/// From the signature: the image base (`u64`).
const IMAGE_BASE: usize = OPTIONAL + 24;
const SECTION_HEADER: usize = 40;
/// In a section header: virtual size, virtual address, raw size and raw offset (`u32` each).
const VIRTUAL_SIZE: usize = 8;
const VIRTUAL_ADDRESS: usize = 12;
const RAW_SIZE: usize = 16;
const RAW_AT: usize = 20;

/// The files of an s21 car packed in its own DLL (Royal Enfield Bullet 350).
///
/// A table of `(name VA, name length, data VA, data length)` records, `u64` each, whose last file is
/// `s21car.json`, with each file's data right after its name. Gives each file's name and its bytes'
/// place in `dll`.
///
/// # Errors
/// `dll` is not a PE image, or holds no such table.
pub fn dll_files(dll: &[u8]) -> Result<Vec<(String, std::ops::Range<usize>)>, Error> {
    const LAST: &[u8] = b"s21car.json";
    let sections = pe_sections(dll).ok_or(Error::NotPe)?;
    let to_off = |va: u64, len: u64| -> Option<std::ops::Range<usize>> {
        sections.iter().find_map(|&(start, size, raw, raw_size)| {
            let end = va.checked_add(len)?;
            if va < start || end > start + size.min(raw_size) {
                return None;
            }
            let o = usize::try_from(va - start + raw).ok()?;
            let len = usize::try_from(len).ok()?;
            Some(o..o.checked_add(len)?)
        })
    };
    let from_off = |o: usize| -> Option<u64> {
        let o = u64::try_from(o).ok()?;
        sections.iter().find_map(|&(start, size, raw, raw_size)| {
            (o >= raw && o < raw + size.min(raw_size)).then(|| o - raw + start)
        })
    };
    // The record of `s21car.json` points at the name, which comes right before the JSON.
    let mut from = 0;
    while let Some(i) = dll[from..]
        .windows(LAST.len() + 1)
        .position(|w| w == b"s21car.json{")
    {
        let name_at = from + i;
        from = name_at + 1;
        let Some(va) = from_off(name_at) else {
            continue;
        };
        let mut key = va.to_le_bytes().to_vec();
        key.extend_from_slice(&(LAST.len() as u64).to_le_bytes());
        let Some(last) = dll.windows(key.len()).position(|w| w == key.as_slice()) else {
            continue;
        };
        // Walks back while each record is a name followed by its data.
        let record = |at: usize| -> Option<(String, std::ops::Range<usize>)> {
            let end = at.checked_add(RECORD)?;
            let mut fields = dll
                .get(at..end)?
                .as_chunks::<U64>()
                .0
                .iter()
                .map(|b| u64::from_le_bytes(*b));
            let (nv, nl, dv, dl) = (
                fields.next()?,
                fields.next()?,
                fields.next()?,
                fields.next()?,
            );
            if nl == 0 || nl > MAX_NAME || dv != nv.checked_add(nl)? {
                return None;
            }
            let span = to_off(nv, nl)?;
            let name = std::str::from_utf8(dll.get(span)?).ok()?;
            if !name.bytes().all(|b| b.is_ascii_graphic()) || name.contains(['/', '\\']) {
                return None;
            }
            Some((name.to_owned(), to_off(dv, dl)?))
        };
        let mut files = vec![record(last).ok_or(Error::RecordCut)?];
        let mut at = last;
        while files.len() < MAX_DLL_FILES {
            let Some(r) = at.checked_sub(RECORD).and_then(record) else {
                break;
            };
            files.push(r);
            at -= RECORD;
        }
        files.reverse();
        return Ok(files);
    }
    Err(Error::NoTable)
}

/// A 64-bit PE image's sections: (virtual address with the image base, virtual size, file offset,
/// file size).
fn pe_sections(dll: &[u8]) -> Option<Vec<(u64, u64, u64, u64)>> {
    let u16_at = |o: usize| Some(u16::from_le_bytes(dll.get(o..o + 2)?.try_into().ok()?));
    let u32_at = |o: usize| {
        Some(u32::from_le_bytes(
            dll.get(o..o + size_of::<u32>())?.try_into().ok()?,
        ))
    };
    if dll.get(..2)? != b"MZ" {
        return None;
    }
    let pe = usize::try_from(u32_at(E_LFANEW)?).ok()?;
    if dll.get(pe..pe + PE_SIGNATURE.len())? != PE_SIGNATURE || u16_at(pe + OPTIONAL)? != PE32_PLUS
    {
        return None;
    }
    let base_at = pe + IMAGE_BASE;
    let base = u64::from_le_bytes(dll.get(base_at..base_at + U64)?.try_into().ok()?);
    let count = usize::from(u16_at(pe + SECTION_COUNT)?);
    let first = pe + OPTIONAL + usize::from(u16_at(pe + OPTIONAL_SIZE)?);
    (0..count)
        .map(|i| {
            let s = first + SECTION_HEADER * i;
            Some((
                base + u64::from(u32_at(s + VIRTUAL_ADDRESS)?),
                u64::from(u32_at(s + VIRTUAL_SIZE)?),
                u64::from(u32_at(s + RAW_AT)?),
                u64::from(u32_at(s + RAW_SIZE)?),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_entries_and_tints_decode_and_encode_back() {
        let f = [7u64.to_le_bytes(), 9u64.to_le_bytes()].concat();
        let w = walk(&f).unwrap();
        assert_eq!(w, WalkEntry { key: 7, value: 9 });
        assert_eq!(w.encode().to_vec(), f);
        assert!(walk(&f[1..]).is_err());
        assert_eq!(tints(b"<Item />".to_vec()).unwrap(), "<Item />");
        assert!(tints(vec![0xff]).is_err());
    }

    #[test]
    fn reads_car() {
        let car = read(
            r#"{"name":"golfgti","grafts":[{"file":"levels.rpf","archive":"c06c9f372dc51ddf",
            "name":"fdd573ab679c0cc6","ty":3,"like":"9132b1fa6b156c7c","h32":1,"virt":2,"path":"golfgti.zft"},
            {"file":"audio.rpf","archive":"224809cfb0444ed7","name":"1f59393d72ae05bb",
            "path":"game_common.s21diff","from":"1f59393d72ae05bb"}],
            "parts":[{"kind":"models","path":"golfgti.s21models"}]}"#,
        )
        .unwrap();
        assert_eq!(car.name, "golfgti");
        assert_eq!(car.grafts[0].like.as_deref(), Some("9132b1fa6b156c7c"));
        assert_eq!(car.grafts[0].ty, Some(3));
        assert_eq!(car.grafts[0].virt, 2);
        assert_eq!(car.grafts[1].ty, None);
        assert_eq!(car.grafts[1].from.as_deref(), Some("1f59393d72ae05bb"));
        assert_eq!(table_of("rt_hi.s21diff").as_deref(), Some("rt"));
        assert_eq!(table_of("dials.s21diff").as_deref(), Some("dials"));
        assert!(car.content);
    }

    /// zVipeer's and hazey's keys for their own plugins: `live_dials`, `sound`, and `content`
    /// off the car list.
    #[test]
    fn reads_what_a_pack_s_own_plugin_does() {
        let car = read(
            r#"{"name":"g468","grafts":[],"content":false,"sound":"jugular",
            "title":"Touring","model":"09b2d002d0e18de2","live_dials":"yes"}"#,
        )
        .unwrap();
        assert!(!car.content && car.live_dials);
        assert_eq!(car.sound.as_deref(), Some("jugular"));
        let ln = read(r#"{"name":"c","audio":"carbonizzare"}"#).unwrap();
        assert_eq!(ln.sound.as_deref(), Some("carbonizzare"));
        let off = read(r#"{"name":"c","content":true,"live_dials":"no"}"#).unwrap();
        assert!(off.content && !off.live_dials);
        assert!(read(r#"{"name":"c","sound":1}"#).is_err());
    }

    /// The donor a car's models are made like, by the key of a stock model.
    #[test]
    fn the_donor_is_the_stock_model_a_graft_is_like() {
        let like = |name: &str| format!("{:016x}", crate::hash::name_hash(name));
        let car = read(&format!(
            r#"{{"name":"g468","grafts":[
            {{"file":"f","name":"1","ty":5,"like":"{}","path":"a"}},
            {{"file":"f","name":"2","ty":3,"like":"{}","path":"b"}}]}}"#,
            like("futo"),
            like("jugular_hi")
        ))
        .unwrap();
        assert_eq!(car.like_donor().as_deref(), Some("jugular"));
        assert_eq!(read(r#"{"name":"c"}"#).unwrap().like_donor(), None);
    }

    /// Every s21 file kind is either named by the car (and read) or logged as left out; a part
    /// kind's file is one of them.
    #[test]
    fn no_s21_file_is_left_out_unsaid() {
        for k in PartKind::ALL {
            assert!(
                S21File::of(&format!("{S21_EXT}{}", k.as_str())).is_some(),
                "{k}: no s21 file kind"
            );
        }
        let names: Vec<String> = (S21File::ALL.iter())
            .map(|k| format!("x.{k}"))
            .chain(["x.s21new".to_owned(), "x.zft".to_owned()])
            .collect();
        let none = read(r#"{"name":"x"}"#).unwrap();
        let left = unnamed(&none, &names);
        assert_eq!(left.len(), S21File::ALL.len() + 1);
        assert!(left.iter().any(|l| l.starts_with("x.s21new: left out")));
        let parts: Vec<String> = (PartKind::ALL.iter())
            .map(|k| format!(r#"{{"kind":"{k}","path":"x.s21{k}"}}"#))
            .collect();
        let all = read(&format!(
            r#"{{"name":"x","register":"x.s21reg","patches":["x.s21patch"],
            "grafts":[{{"file":"f","name":"1","path":"sub/x.s21diff"}}],"parts":[{}]}}"#,
            parts.join(",")
        ))
        .unwrap();
        assert_eq!(
            unnamed(&all, &names),
            [
                "x.s21new: left out, s21car.json does not name it (an s21 kind s21build does not know)"
            ]
        );
    }

    #[test]
    fn reads_texture_patches() {
        let path = b"data/x.ttpf";
        let mut b = PATCH_MAGIC.to_vec();
        for v in [0u32, 1] {
            b.extend(v.to_le_bytes());
        }
        b.extend(4096u64.to_le_bytes());
        b.extend(u32::try_from(path.len()).unwrap().to_le_bytes());
        b.extend(path);
        for v in [0x100u64, 3, 3] {
            b.extend(v.to_le_bytes());
        }
        b.extend(1u32.to_le_bytes());
        b.extend(0u32.to_le_bytes());
        b.extend(7u64.to_le_bytes());
        b.extend(0x100u64.to_le_bytes());
        b.extend(b"new");
        let p = read_patch(&b).unwrap();
        assert_eq!((p.file.as_str(), p.size), ("data/x.ttpf", 4096));
        assert_eq!(
            p.parts,
            [PatchPart {
                offset: 0x100,
                old_fnv: 7,
                at: b.len() - 3,
                len: 3
            }]
        );
        assert!(read_patch(&b[..b.len() - 1]).is_err());
        let grown = 28 + path.len() + 16;
        b[grown] = 4;
        assert!(read_patch(&b).is_err());
    }
}
