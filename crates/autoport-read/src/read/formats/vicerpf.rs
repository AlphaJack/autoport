//! vicerpf mods (format G) and the packs that build one at install time: a vicerpf mod folder,
//! an installer's `modifs.zip` + `liste.txt` (Seat Leon), and `MVP1` (Principe Multivia).
//!
//! Layouts: `FORMATS.md`, "vicerpf" and "Multivia recipe".

use std::collections::BTreeMap;
use std::io::Read;

use autoport_ir::ir::installer::{File, Installer, Make, Patch, Piece};
use autoport_ir::ir::recipe::StockPart;
use autoport_ir::names::VicerpfKey;
use autoport_ir::text::{self, SHA_LEN};

/// Why a vicerpf mod's files, an installer's `liste.txt` and diffs, or an `MVP1` recipe do not read.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `vicerpf-mod.json` is not JSON.
    #[error("{0}")]
    Json(#[source] serde_json::Error),
    /// `vicerpf-mod.json` has no `name`.
    #[error("vicerpf-mod.json has no name")]
    NoName,
    /// A `liste.txt` line (from 1) does not parse.
    #[error("liste.txt line {line}: not `kind|path|size|sha256|sha256|entry`")]
    ListeLine { line: usize },
    /// A `liste.txt` path leaves the mod folder.
    #[error("liste.txt line {line}: unsafe path {path}")]
    ListePath { line: usize, path: String },
    /// A diff reaches outside itself or its result.
    #[error("damaged diff")]
    Diff,
    /// A `liste.txt` line names an entry `modifs.zip` lacks.
    #[error("{path}: no {entry} in modifs.zip")]
    NoEntry { path: String, entry: String },
    /// Not `MVP1`, or its body is damaged.
    #[error("damaged MVP1 recipe")]
    Recipe,
    /// A recipe's path leaves the mod folder.
    #[error("unsafe path {0}")]
    RecipePath(String),
}

/// A car a vicerpf mod adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Car {
    pub name: String,
    pub shown: String,
}

/// A vicerpf mod folder's manifest.
pub const MANIFEST: &str = "vicerpf-mod.json";

/// The top folders of a Vice City Studio mod that are the studio's own, not the game's.
///
/// `ModActions.IsProjectDirectory`: `vcs/` (its Lua scripts, buttons and `cars.txt`, which its
/// mod loader reads) and the sources its editors keep (`FaceSkins.Folder`, `AnimationEdits.Folder`).
/// vicerpf installs none of them.
pub const STUDIO_FOLDERS: [&str; 7] = [
    "vcs",
    "tuning",
    "liveries",
    "pictures",
    "vcs-sources",
    "skins",
    "animations",
];

/// Whether `rel`, a file of a mod folder with `/` between its parts, lies in one of
/// [`STUDIO_FOLDERS`].
#[must_use]
pub fn studio_own(rel: &str) -> bool {
    rel.split_once('/')
        .is_some_and(|(top, _)| STUDIO_FOLDERS.iter().any(|f| top.eq_ignore_ascii_case(f)))
}

/// `vicerpf-mod.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub name: String,
    pub build: String,
    pub cars: Vec<Car>,
    pub files: Vec<String>,
}

/// Reads a `vicerpf-mod.json`.
///
/// # Errors
/// Not JSON, or no `name`.
pub fn manifest(text: &str) -> Result<Manifest, Error> {
    let j: serde_json::Value = serde_json::from_str(text).map_err(Error::Json)?;
    let s = |v: &serde_json::Value, k: VicerpfKey| {
        v.get(k.as_str())
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let name = s(&j, VicerpfKey::Name);
    if name.is_empty() {
        return Err(Error::NoName);
    }
    let list = |k: VicerpfKey| {
        j.get(k.as_str())
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    Ok(Manifest {
        name,
        build: s(&j, VicerpfKey::Build),
        cars: list(VicerpfKey::Cars)
            .iter()
            .map(|c| Car {
                name: s(c, VicerpfKey::Name).to_ascii_lowercase(),
                shown: s(c, VicerpfKey::Shown),
            })
            .filter(|c| !c.name.is_empty())
            .collect(),
        files: list(VicerpfKey::Files)
            .iter()
            .filter_map(|f| f.as_str().map(str::to_owned))
            .collect(),
    })
}

/// How a `liste.txt` line makes its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `N`: the zip's own file.
    New,
    /// `=`: vicerpf's `car copy` output, as it is.
    Copied,
    /// `C`: `car copy` output with a diff.
    CopiedDiff,
    /// `M`: a stock entry of the game with a diff.
    StockDiff,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub path: String,
    pub size: u64,
    pub sha256: [u8; 32],
    /// SHA-256 the source must have (diff lines).
    pub source: Option<[u8; 32]>,
    /// The zip entry with the bytes or the diff.
    pub entry: String,
}

/// A path that stays inside the mod folder.
pub(crate) fn safe(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && !path.contains(':')
        && path
            .split('/')
            .all(|p| !p.is_empty() && p != "." && p != "..")
}

/// Reads an installer's `liste.txt`.
///
/// # Errors
/// A line that does not parse, or a path leaving the mod folder.
pub fn liste(text: &str) -> Result<Vec<Line>, Error> {
    let mut out = Vec::new();
    for (n, l) in text.lines().enumerate() {
        let l = l.trim();
        if l.is_empty() {
            continue;
        }
        let damaged = || Error::ListeLine { line: n + 1 };
        let cols: Vec<&str> = l.split('|').collect();
        let [kind, path, size, made, source, entry] = cols[..] else {
            return Err(damaged());
        };
        let kind = match kind {
            "N" => Kind::New,
            "=" => Kind::Copied,
            "C" => Kind::CopiedDiff,
            "M" => Kind::StockDiff,
            _ => return Err(damaged()),
        };
        if !safe(path) {
            return Err(Error::ListePath {
                line: n + 1,
                path: path.to_owned(),
            });
        }
        let diff = matches!(kind, Kind::CopiedDiff | Kind::StockDiff);
        let line = Line {
            kind,
            path: path.to_owned(),
            size: size.parse().map_err(|_| damaged())?,
            sha256: text::hex32(made).ok_or_else(damaged)?,
            source: if diff {
                Some(text::hex32(source).ok_or_else(damaged)?)
            } else {
                None
            },
            entry: entry.to_owned(),
        };
        if line.entry.is_empty() != (kind == Kind::Copied) {
            return Err(damaged());
        }
        out.push(line);
    }
    Ok(out)
}

const I32: usize = size_of::<i32>();
/// Bytes of a diff record's head: `at` and `n` (`i32` each).
const DIFF_RECORD: usize = 2 * I32;

/// An installer's `liste.txt` (`text`) and the other entries of its `modifs.zip`, decoded.
///
/// # Errors
/// The list does not read, it names an entry the zip lacks, or a diff is damaged.
pub fn installer(text: &str, entries: &BTreeMap<String, Vec<u8>>) -> Result<Installer, Error> {
    let mut files = Vec::new();
    for l in liste(text)? {
        let size = usize::try_from(l.size).map_err(|_| Error::Diff)?;
        let entry = || {
            entries.get(&l.entry).ok_or_else(|| Error::NoEntry {
                path: l.path.clone(),
                entry: l.entry.clone(),
            })
        };
        let patch = || -> Result<Patch, Error> {
            let source = l.source.ok_or(Error::Diff)?;
            let diff = entry()?;
            Ok(Patch {
                source,
                pieces: pieces(diff, size)?,
            })
        };
        let make = match l.kind {
            Kind::New => Make::New(entry()?.clone()),
            Kind::Copied => Make::Copied,
            Kind::CopiedDiff => Make::CopiedDiff(patch()?),
            Kind::StockDiff => Make::StockDiff(patch()?),
        };
        files.push(File {
            path: l.path,
            size,
            sha256: l.sha256,
            make,
        });
    }
    Ok(Installer { files })
}

/// An installer diff's records, which copy bytes of a source or bring their own, making `size`
/// bytes.
fn pieces(diff: &[u8], size: usize) -> Result<Vec<Piece>, Error> {
    let mut out = Vec::new();
    let (mut i, mut made) = (0usize, 0usize);
    while i < diff.len() {
        let rec = diff.get(i..i + DIFF_RECORD).ok_or(Error::Diff)?;
        let at = i32::from_le_bytes(rec[..I32].try_into().map_err(|_| Error::Diff)?);
        let n = usize::try_from(i32::from_le_bytes(
            rec[I32..].try_into().map_err(|_| Error::Diff)?,
        ))
        .map_err(|_| Error::Diff)?;
        i += DIFF_RECORD;
        if n > size - made {
            return Err(Error::Diff);
        }
        made += n;
        out.push(if at < 0 {
            let p = diff.get(i..i + n).ok_or(Error::Diff)?;
            i += n;
            Piece::Own(p.to_vec())
        } else {
            Piece::Source {
                at: usize::try_from(at).map_err(|_| Error::Diff)?,
                len: n,
            }
        });
    }
    if made != size {
        return Err(Error::Diff);
    }
    Ok(out)
}

/// What an `MVP1` build recipe makes, read up to its first model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildRecipe {
    pub files: usize,
    /// Paths of the files listed before the first model, and of that model.
    pub paths: Vec<String>,
    /// The stock cars its sources are `car copy` outputs of (`esskey`, `sanchez`).
    pub donors: Vec<String>,
    /// The game's entries it builds from as they are (2.0.0's six part models), by their path
    /// among its sources.
    pub stock: Vec<StockPart>,
}

/// The folder of an `MVP1` recipe's sources that are the game's entries, as its installer
/// extracts them with vicerpf: `donor/<file>/<archive>.rpf/<key>.<ext>`.
pub const STOCK_DIR: &str = "donor";

/// The game entry `path` names: `donor/<file>.rpf/<16 hex>.rpf/<16 hex>.<ext>`.
#[must_use]
pub fn stock_part(path: &str) -> Option<StockPart> {
    let rest = path.strip_prefix(STOCK_DIR)?.strip_prefix('/')?;
    let &[file, archive, entry] = rest.split('/').collect::<Vec<_>>().as_slice() else {
        return None;
    };
    let hex = |s: &str| {
        if s.len() == HEX_KEY {
            u64::from_str_radix(s, HEX_RADIX).ok()
        } else {
            None
        }
    };
    let archive = archive.strip_suffix(".rpf")?;
    let (key, _) = entry.split_once('.')?;
    let archive = hex(archive)?;
    let key = hex(key)?;
    file.rsplit_once('.')
        .is_some_and(|(stem, ext)| ext.eq_ignore_ascii_case("rpf") && text::is_name(stem))
        .then(|| StockPart {
            path: path.to_owned(),
            file: file.to_owned(),
            archive,
            key,
        })
}

/// Hex digits of a 64-bit key, and their radix.
const HEX_KEY: usize = 16;
const HEX_RADIX: u32 = 16;

/// The game entries among the sources an `MVP1` recipe's inflated `body` names: each a
/// length-prefixed path ([`stock_part`]), wherever it is (the models' sources are not walked).
fn stock_parts(body: &[u8]) -> Vec<StockPart> {
    let mut out: Vec<StockPart> = Vec::new();
    let dir = format!("{STOCK_DIR}/");
    for (at, _) in body
        .windows(dir.len())
        .enumerate()
        .filter(|(_, w)| *w == dir.as_bytes())
    {
        let Some(len) = at
            .checked_sub(I32)
            .and_then(|p| body.get(p..at))
            .and_then(|b| b.try_into().ok())
            .and_then(|b: [u8; I32]| usize::try_from(i32::from_le_bytes(b)).ok())
        else {
            continue;
        };
        let part = body
            .get(at..at.saturating_add(len))
            .and_then(|b| std::str::from_utf8(b).ok())
            .and_then(stock_part);
        if let Some(p) = part
            && !out.iter().any(|x| x.path == p.path)
        {
            out.push(p);
        }
    }
    out
}

impl BuildRecipe {
    /// The car the recipe adds: the folder of its `vehicle_metadata.rpf` files or its model's name.
    #[must_use]
    pub fn car(&self) -> Option<String> {
        self.paths.iter().find_map(|p| {
            if let Some(rest) = p.split_once("vehicle_metadata.rpf/").map(|x| x.1) {
                return rest.split_once('/').map(|x| x.0.to_ascii_lowercase());
            }
            let m = p.strip_prefix("stream/")?.strip_suffix(".zft")?;
            Some(
                m.trim_end_matches("_hi")
                    .trim_end_matches("_mid")
                    .to_ascii_lowercase(),
            )
        })
    }
}

/// Largest `MVP1` body inflated.
const MAX_BODY: u64 = 256 << 20;
const MVP1: &[u8; 4] = b"MVP1";
/// Where an `MVP1` recipe's deflate body starts: after the magic and the body's size.
const BODY_AT: usize = MVP1.len() + I32;
/// Bytes of an `MVP1` op: source (`i8`), offset and length (`i32` each).
const OP_LEN: usize = size_of::<i8>() + 2 * I32;
/// The command that makes a new car from a stock one.
const CAR_COPY: &str = "car copy ";

/// The inflated body of an `MVP1` recipe.
///
/// # Errors
/// Not `MVP1`, or its body is damaged.
pub fn recipe_body(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if bytes.get(..MVP1.len()) != Some(MVP1) {
        return Err(Error::Recipe);
    }
    let size = u64::try_from(i32::from_le_bytes(
        bytes
            .get(MVP1.len()..BODY_AT)
            .and_then(|b| b.try_into().ok())
            .ok_or(Error::Recipe)?,
    ))
    .map_err(|_| Error::Recipe)?;
    if size > MAX_BODY {
        return Err(Error::Recipe);
    }
    let mut body = Vec::new();
    flate2::read::DeflateDecoder::new(&bytes[BODY_AT..])
        .take(size)
        .read_to_end(&mut body)
        .map_err(|_| Error::Recipe)?;
    if body.len() as u64 != size {
        return Err(Error::Recipe);
    }
    Ok(body)
}

/// Reads the file list of an `MVP1` recipe.
///
/// # Errors
/// Not `MVP1`, or its body is damaged.
pub fn build_recipe(bytes: &[u8]) -> Result<BuildRecipe, Error> {
    let body = recipe_body(bytes)?;
    let mut r = &body[..];
    let i32_ = |r: &mut &[u8]| -> Result<usize, Error> {
        let mut b = [0u8; I32];
        r.read_exact(&mut b).map_err(|_| Error::Recipe)?;
        usize::try_from(i32::from_le_bytes(b)).map_err(|_| Error::Recipe)
    };
    let skip = |r: &mut &[u8], n: usize| -> Result<(), Error> {
        *r = r.get(n..).ok_or(Error::Recipe)?;
        Ok(())
    };
    let text = |r: &mut &[u8]| -> Result<String, Error> {
        let n = i32_(r)?;
        let s = r.get(..n).ok_or(Error::Recipe)?;
        let s = String::from_utf8(s.to_vec()).map_err(|_| Error::Recipe)?;
        skip(r, n)?;
        Ok(s)
    };
    let files = i32_(&mut r)?;
    let mut out = BuildRecipe {
        files,
        paths: Vec::new(),
        donors: Vec::new(),
        stock: stock_parts(&body),
    };
    let donor = |src: &str, out: &mut BuildRecipe| {
        if let Some((d, _)) = src.split_once('/')
            && d != STOCK_DIR
            && !out.donors.iter().any(|x| x == d)
        {
            out.donors.push(d.to_ascii_lowercase());
        }
    };
    for _ in 0..files {
        let mut kind = [0u8];
        r.read_exact(&mut kind).map_err(|_| Error::Recipe)?;
        let path = text(&mut r)?;
        if !safe(&path) {
            return Err(Error::RecipePath(path));
        }
        out.paths.push(path);
        skip(&mut r, SHA_LEN)?;
        if kind[0] != 0 {
            // a model: its source, then transforms this reader does not walk
            donor(&text(&mut r)?, &mut out);
            break;
        }
        // its size
        skip(&mut r, I32)?;
        for _ in 0..i32_(&mut r)? {
            donor(&text(&mut r)?, &mut out);
            skip(&mut r, SHA_LEN)?;
        }
        let ops = i32_(&mut r)?;
        let op_bytes = ops.checked_mul(OP_LEN).ok_or(Error::Recipe)?;
        skip(&mut r, op_bytes)?;
        let fresh = i32_(&mut r)?;
        skip(&mut r, fresh)?;
    }
    Ok(out)
}

/// The `car copy <donor> <car>` in an installer script, as (donor, car).
#[must_use]
pub fn car_copy(script: &str) -> Option<(String, String)> {
    script.lines().find_map(|l| {
        let at = l.find(CAR_COPY)?;
        let mut w = l[at + CAR_COPY.len()..].split_whitespace();
        let donor = w.next()?.trim_matches(['\'', '"']);
        let car = w.next()?.trim_matches(['\'', '"']);
        (text::is_name(donor) && text::is_name(car))
            .then(|| (donor.to_ascii_lowercase(), car.to_ascii_lowercase()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn recipe_body_refuses_a_recipe_cut_in_its_size() {
        assert!(matches!(recipe_body(b"MVP1\x01"), Err(Error::Recipe)));
    }

    #[test]
    fn manifest_and_liste() {
        let m = manifest(
            r#"{"name":"leon","build":"1.0.2.1","cars":[{"class":0,"name":"Leon","shown":"SEAT Leon"}],
                "files":["stream/leon.zft"]}"#,
        )
        .unwrap();
        assert_eq!(
            (m.cars[0].name.as_str(), m.cars[0].shown.as_str()),
            ("leon", "SEAT Leon")
        );
        assert!(manifest("{}").is_err());
        let h = "AB".repeat(32);
        let text = format!(
            "N|vicerpf-mod.json|10|{h}||1.neuf\n=|stream/x.zmt|3|{h}||\nC|stream/leon.zft|9|{h}|{h}|2.dif\r\nM|stream/veh_core.zpt|4|{h}|{h}|3.dif\n"
        );
        let l = liste(&text).unwrap();
        assert_eq!(
            l.iter().map(|l| l.kind).collect::<Vec<_>>(),
            [Kind::New, Kind::Copied, Kind::CopiedDiff, Kind::StockDiff]
        );
        assert_eq!(l[2].source, Some([0xab; 32]));
        assert!(liste(&format!("N|../evil|1|{h}||1.neuf")).is_err());
        assert!(liste(&format!("C|a|1|{h}||2.dif")).is_err());
        assert!(liste("X|a|1|||").is_err());
    }

    #[test]
    fn diffs() {
        let mut d = Vec::new();
        d.extend_from_slice(&(-1i32).to_le_bytes());
        d.extend_from_slice(&2i32.to_le_bytes());
        d.extend_from_slice(b"AB");
        d.extend_from_slice(&3i32.to_le_bytes());
        d.extend_from_slice(&2i32.to_le_bytes());
        assert_eq!(
            pieces(&d, 4).unwrap(),
            [Piece::Own(b"AB".to_vec()), Piece::Source { at: 3, len: 2 }]
        );
        assert!(pieces(&d, 5).is_err(), "result too short");
        assert!(pieces(&d, 3).is_err(), "result too long");
        assert!(pieces(&d[..9], 4).is_err(), "cut diff");
    }

    fn mvp1() -> Vec<u8> {
        let mut b = Vec::new();
        let s = |b: &mut Vec<u8>, t: &str| {
            b.extend_from_slice(&i32::try_from(t.len()).unwrap().to_le_bytes());
            b.extend_from_slice(t.as_bytes());
        };
        b.extend_from_slice(&2i32.to_le_bytes());
        b.push(0);
        s(
            &mut b,
            "packs.rpf/packs/base/data/vehicles/vehicle_metadata.rpf/bike/vehicleinfo.zmt",
        );
        b.extend_from_slice(&[0; 32]);
        b.extend_from_slice(&3i32.to_le_bytes());
        b.extend_from_slice(&2i32.to_le_bytes());
        s(&mut b, "esskey/packs.rpf/x.zmt");
        b.extend_from_slice(&[0; 32]);
        s(
            &mut b,
            "donor/levels.rpf/01ccdb4db30b8bc6.rpf/3917266ecdb067fb.zft",
        );
        b.extend_from_slice(&[0; 32]);
        b.extend_from_slice(&1i32.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0, 0, 3, 0, 0, 0]);
        b.extend_from_slice(&0i32.to_le_bytes());
        b.push(1);
        s(&mut b, "stream/bike.zft");
        b.extend_from_slice(&[0; 32]);
        s(&mut b, "sanchez/stream/bike.zft");
        b.extend_from_slice(&[9; 40]);
        // a model's transforms, not walked, with a stock part's path among them
        s(
            &mut b,
            "donor/levels.rpf/c06c9f372dc51ddf.rpf/14eded266362042c.zft",
        );
        b.extend_from_slice(&[9; 8]);
        let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        e.write_all(&b).unwrap();
        let mut out = b"MVP1".to_vec();
        out.extend_from_slice(&i32::try_from(b.len()).unwrap().to_le_bytes());
        out.extend(e.finish().unwrap());
        out
    }

    #[test]
    fn build_recipes() {
        let r = build_recipe(&mvp1()).unwrap();
        assert_eq!(r.files, 2);
        assert_eq!(r.donors, ["esskey", "sanchez"]);
        assert_eq!(r.car().as_deref(), Some("bike"));
        let parts: Vec<(&str, u64, u64)> = (r.stock.iter())
            .map(|p| (p.file.as_str(), p.archive, p.key))
            .collect();
        assert_eq!(
            parts,
            [
                ("levels.rpf", 0x01cc_db4d_b30b_8bc6, 0x3917_266e_cdb0_67fb),
                ("levels.rpf", 0xc06c_9f37_2dc5_1ddf, 0x14ed_ed26_6362_042c),
            ]
        );
        assert_eq!(
            r.stock[0].path,
            "donor/levels.rpf/01ccdb4db30b8bc6.rpf/3917266ecdb067fb.zft"
        );
        for malformed in [
            "donor/levels.rpf/01cc.rpf/3917266ecdb067fb.zft",
            "donor/levels.rpf/3917266ecdb067fb.zft",
            "donor/../01ccdb4db30b8bc6.rpf/3917266ecdb067fb.zft",
            "esskey/levels.rpf/01ccdb4db30b8bc6.rpf/3917266ecdb067fb.zft",
        ] {
            assert_eq!(stock_part(malformed), None, "{malformed}");
        }
        assert!(build_recipe(b"MVP1\x10\0\0\0junk").is_err());
        assert_eq!(
            car_copy("Vicerpf --layer vodka car copy akane leon --shown 'SEAT Leon'"),
            Some(("akane".into(), "leon".into()))
        );
        assert_eq!(car_copy("@('car', 'copy', $bike)"), None);
    }
}
