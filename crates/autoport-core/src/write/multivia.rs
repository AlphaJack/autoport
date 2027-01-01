//! The Principe Multivia's `MVP1` recipe, built as its installer's `files/builder.cs` does.
//!
//! Every file of a vicerpf mod adding `multivia`, from `car copy esskey multivia` and `car copy
//! sanchez multivia` output and the recipe's own bytes. The recipe comes decoded, as the IR's
//! [`Recipe`] (`read/formats/mvp1.rs` reads it). Layout: FORMATS.md -> "Multivia recipe".
//!
//! The recipe is position-based: its ops name offsets into the copies' files. Each source is
//! checked by SHA-256 before it is read, and each result after it is made, so a copy that differs
//! from the one the recipe was made against stops the build.

use std::collections::BTreeMap;
use std::fmt;

use sha2::Digest as _;

use crate::ir::recipe::{
    Box3, DIMS, Data, Engine, HEAD, Make, Model, Origin, Piece, Recipe, Set, Source, TRI, Triangle,
};
use crate::text::SHA_LEN;

#[derive(Debug)]
pub enum Error {
    /// An offset or a number of the recipe is out of range of the bytes it is for.
    Damaged,
    /// A source the recipe names is not among the copies' files.
    NoSource(String),
    /// A source is not the file the recipe was made against.
    OtherSource(String),
    /// A file made is not the one the recipe lists.
    NotListed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Damaged => f.write_str("damaged MVP1 recipe"),
            Self::NoSource(p) => write!(f, "{p}: car copy did not make it"),
            Self::OtherSource(p) => write!(f, "{p}: car copy made other bytes than the recipe's"),
            Self::NotListed(p) => write!(f, "{p}: made other bytes than the recipe lists"),
        }
    }
}

impl std::error::Error for Error {}

type R<T> = Result<T, Error>;

/// The mod's manifest, which Autoport does not need: the car is named by its copy.
pub const MANIFEST: &str = "vicerpf-mod.json";
/// Model values: `stock * scale + shift`, by rule.
const RULES: [(f64, f64); 5] = [
    (1.1, 0.0),
    (1.21, 0.0),
    (1.331, 0.0),
    (1.1, 0.0266),
    (1.1, -0.0280),
];
/// Moved engine corners: `+ SHIFT - ORIGIN`.
const SHIFT: [f64; DIMS] = [0.0, 0.0675, -0.005];
const ORIGIN: [f64; DIMS] = [0.0, 0.0266, -0.0280];
/// Which axis each stored coordinate is, by a box's axis code.
const AXES: [[usize; DIMS]; DIMS] = [[2, 1, 0], [2, 0, 1], [0, 1, 2]];
/// Bytes of a stored corner: three packed coordinates.
const CORNER: usize = 8;
/// Where a geometry's position box starts after its vertex block.
const BOX_AT: usize = 0x60;
/// Where a box's steps start.
const BOX_STEP: usize = 16;
/// Where a box's axis code is.
const BOX_AXIS: usize = 12;
/// Largest packed coordinate: 24 bits for the first two, 16 for the third.
const MAX_WIDE: f64 = 16_777_215.0;
const MAX_NARROW: f64 = 65_535.0;
/// Bits of a packed coordinate's low byte, and of a triangle word's corner indexes.
const BYTE: u32 = 8;
const LOW: u32 = 0xff;
const WORD16: u32 = 16;
const MASK16: u32 = 0xffff;
const CORNER_BITS: u32 = 7;
const CORNER_MASK: u32 = 0x7f;
/// A triangle word keeps its group's number from this bit (the game's damage look needs it).
const GROUP_SHIFT: u32 = 21;
/// A triangle index header: group count `u16`, triangles `u32` at +4, corners `u32` at +8, then
/// 16 bytes per group, then a `u32` word per triangle, then `u16` corners.
const TRIS_AT: usize = 4;
const CORNERS_AT: usize = 8;
const GROUPS_AT: usize = 12;
const GROUP_LEN: usize = 16;

#[must_use]
pub fn sha(b: &[u8]) -> [u8; SHA_LEN] {
    sha2::Sha256::digest(b).into()
}

fn u32_at(b: &[u8], at: usize) -> R<u32> {
    let w = b.get(at..at + size_of::<u32>()).ok_or(Error::Damaged)?;
    Ok(u32::from_le_bytes(
        w.try_into().map_err(|_| Error::Damaged)?,
    ))
}

fn u16_at(b: &[u8], at: usize) -> R<usize> {
    let w = b.get(at..at + size_of::<u16>()).ok_or(Error::Damaged)?;
    Ok(usize::from(u16::from_le_bytes(
        w.try_into().map_err(|_| Error::Damaged)?,
    )))
}

fn f32_at(b: &[u8], at: usize) -> R<f64> {
    Ok(f64::from(f32::from_bits(u32_at(b, at)?)))
}

fn put(b: &mut [u8], at: usize, v: &[u8]) -> R<()> {
    b.get_mut(at..at + v.len())
        .ok_or(Error::Damaged)?
        .copy_from_slice(v);
    Ok(())
}

fn index(v: u32) -> usize {
    usize::try_from(v).unwrap_or(usize::MAX)
}

/// Builds every file of `recipe` from `sources` (the copies' files as `<donor>/<path in the
/// mod>`). The manifest is left out when its source is missing.
///
/// # Errors
/// An offset of the recipe is out of range, or a source or result is not the one it was made for.
pub fn build(recipe: &Recipe, sources: &BTreeMap<String, Vec<u8>>) -> R<BTreeMap<String, Vec<u8>>> {
    let mut out = BTreeMap::new();
    for file in &recipe.files {
        let made = match &file.make {
            Make::Data(d) => match data(d, sources) {
                Err(Error::NoSource(_)) if file.path == MANIFEST => continue,
                made => made?,
            },
            Make::Model(m) => model(m, sources)?,
        };
        if sha(&made) != file.sha {
            return Err(Error::NotListed(file.path.clone()));
        }
        out.insert(file.path.clone(), made);
    }
    Ok(out)
}

fn source<'a>(s: &Source, sources: &'a BTreeMap<String, Vec<u8>>) -> R<&'a [u8]> {
    let b = sources
        .get(&s.name)
        .ok_or_else(|| Error::NoSource(s.name.clone()))?;
    if sha(b) != s.sha {
        return Err(Error::OtherSource(s.name.clone()));
    }
    Ok(b)
}

/// A data file: spans of the sources and of the recipe's own bytes. A source made other bytes
/// is reported before a missing one, as the builder reads all sources first.
fn data(d: &Data, sources: &BTreeMap<String, Vec<u8>>) -> R<Vec<u8>> {
    let mut src = Vec::new();
    let mut missing = None;
    for s in &d.sources {
        match source(s, sources) {
            Ok(b) => src.push(b),
            Err(Error::NoSource(p)) => {
                missing.get_or_insert(p);
                src.push(&[]);
            }
            Err(e) => return Err(e),
        }
    }
    if let Some(p) = missing {
        return Err(Error::NoSource(p));
    }
    let (mut made, mut used) = (Vec::with_capacity(d.size), 0);
    for span in &d.spans {
        let (at, n) = (span.at, span.len);
        let bytes = match span.from {
            Origin::Fresh => {
                used += n;
                d.fresh.get(used - n..used)
            }
            Origin::Source(s) => src.get(s).and_then(|b| b.get(at..at.checked_add(n)?)),
        };
        made.extend_from_slice(bytes.ok_or(Error::Damaged)?);
    }
    if made.len() != d.size {
        return Err(Error::Damaged);
    }
    Ok(made)
}

/// A model: the source's system block with values scaled or replaced, the recipe's own
/// geometry, and the engine's triangles taken from the source into it.
fn model(m: &Model, sources: &BTreeMap<String, Vec<u8>>) -> R<Vec<u8>> {
    let file = source(&m.source, sources)?;
    let stock = file.get(HEAD..).ok_or(Error::Damaged)?;
    let mut sys = stock.get(..m.size).ok_or(Error::Damaged)?.to_vec();
    for v in &m.values {
        let at = v.at * size_of::<f32>();
        match v.set {
            Set::Own(value) => put(&mut sys, at, &value)?,
            Set::Rule(rule) => {
                let (scale, shift) = *RULES.get(usize::from(rule)).ok_or(Error::Damaged)?;
                #[expect(clippy::cast_possible_truncation, reason = "as builder.cs: (float)v")]
                let v = f32_at(stock, at)?.mul_add(scale, shift) as f32;
                put(&mut sys, at, &v.to_le_bytes())?;
            }
        }
    }
    let mut g = m.geometry.clone();
    for e in &m.engines {
        engine(e, stock, &mut g)?;
    }
    Ok([&m.head[..], &sys, &g].concat())
}

/// A position box: per stored coordinate its min and step, and which axis it is.
struct Bounds {
    min: [f64; DIMS],
    step: [f64; DIMS],
    axis: [usize; DIMS],
}

impl Bounds {
    fn of(b: &Box3) -> R<Self> {
        Ok(Self {
            min: b.min.map(f64::from),
            step: b.step.map(f64::from),
            axis: *AXES.get(index(b.axis)).ok_or(Error::Damaged)?,
        })
    }

    /// The box at `at` of a geometry.
    fn read(b: &[u8], at: usize) -> R<Self> {
        let mut out = Box3 {
            min: [0.0; DIMS],
            axis: u32_at(b, at + BOX_AXIS)?,
            step: [0.0; DIMS],
        };
        for k in 0..DIMS {
            out.min[k] = f32::from_bits(u32_at(b, at + k * size_of::<f32>())?);
            out.step[k] = f32::from_bits(u32_at(b, at + BOX_STEP + k * size_of::<f32>())?);
        }
        Self::of(&out)
    }
}

/// The corners of each triangle of the index at `at`.
fn triangles(b: &[u8], at: usize) -> R<Vec<[usize; TRI]>> {
    let groups = u16_at(b, at)?;
    let total = index(u32_at(b, at + TRIS_AT)?);
    let words = at + GROUPS_AT + GROUP_LEN * groups;
    let mut list = words + size_of::<u32>() * total;
    let mut out = Vec::new();
    for m in 0..groups {
        let h = u32_at(b, at + GROUPS_AT + GROUP_LEN * m)?;
        let (corners, count) = (
            index(h & CORNER_MASK) + 1,
            index(h >> CORNER_BITS & CORNER_MASK) + 1,
        );
        for _ in 0..count {
            let w = u32_at(b, words + size_of::<u32>() * out.len())?;
            let mut t = [0; TRI];
            for (k, c) in t.iter_mut().enumerate() {
                let local = index(w >> (CORNER_BITS * u32::try_from(k).unwrap_or(0)) & CORNER_MASK);
                *c = u16_at(b, list + size_of::<u16>() * local)?;
            }
            out.push(t);
        }
        list += size_of::<u16>() * corners;
    }
    Ok(out)
}

/// A piece of the engine: the source's triangles `take` renumbered, by triangle.
type Renumbered = BTreeMap<usize, [usize; TRI]>;

/// One engine fix: corners of the source's triangles moved into the new geometry's box, and the
/// triangle list rewritten with them and the recipe's own triangles in drawing order.
fn engine(e: &Engine, stock: &[u8], geo: &mut [u8]) -> R<()> {
    let to_box = Bounds::read(geo, e.vertices + BOX_AT)?;
    let mut pieces = Vec::new();
    let mut before = 0;
    for p in &e.pieces {
        pieces.push(piece(p, stock, geo, &to_box, &mut before)?);
    }
    relist(geo, e.tri_index, &pieces, &e.order)
}

/// One piece of the engine: its corners moved into `geo` after the `before` placed already.
fn piece(
    p: &Piece,
    stock: &[u8],
    geo: &mut [u8],
    to_box: &Bounds,
    before: &mut usize,
) -> R<Renumbered> {
    let from = Bounds::of(&p.bounds)?;
    let tri = triangles(stock, p.triangles_at)?;
    let mut corners: Vec<usize> = Vec::new();
    for t in &p.take {
        corners.extend(tri.get(*t).ok_or(Error::Damaged)?);
    }
    corners.sort_unstable();
    corners.dedup();
    if corners.len() != p.count {
        return Err(Error::Damaged);
    }
    let renum: BTreeMap<usize, usize> = corners
        .iter()
        .enumerate()
        .map(|(i, corner)| (*corner, *before + i))
        .collect();
    let part = p
        .take
        .iter()
        .map(|t| (*t, tri[*t].map(|corner| renum[&corner])))
        .collect();
    for (i, corner) in corners.iter().enumerate() {
        let low = u32_at(stock, p.positions + CORNER * corner)?;
        let high = u32_at(stock, p.positions + CORNER * corner + size_of::<u32>())?;
        let stored = [
            f64::from(low >> BYTE),
            f64::from((low & LOW) | (high & MASK16) << BYTE),
            f64::from(high >> WORD16),
        ];
        let mut pos = [0.0; DIMS];
        for k in 0..DIMS {
            pos[from.axis[k]] = stored[k].mul_add(from.step[k], from.min[k]);
        }
        for k in 0..DIMS {
            pos[k] = pos[k] + SHIFT[k] - ORIGIN[k];
        }
        let mut packed = [0u64; DIMS];
        for k in 0..DIMS {
            let most = if k == 2 { MAX_NARROW } else { MAX_WIDE };
            let at = ((pos[to_box.axis[k]] - to_box.min[k]) / to_box.step[k]).round_ties_even();
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped to the packed range"
            )]
            let at = at.clamp(0.0, most) as u64;
            packed[k] = at;
        }
        #[expect(clippy::cast_possible_truncation, reason = "as builder.cs: (uint)")]
        let (lo, hi) = (
            (packed[0] << BYTE | packed[1] & u64::from(LOW)) as u32,
            (packed[1] >> BYTE | packed[2] << WORD16) as u32,
        );
        put(geo, p.to + CORNER * i, &lo.to_le_bytes())?;
        put(geo, p.to + CORNER * i + size_of::<u32>(), &hi.to_le_bytes())?;
        for slot in &p.slots {
            let bytes = stock
                .get(slot.from + slot.len * corner..slot.from + slot.len * (corner + 1))
                .ok_or(Error::Damaged)?;
            put(geo, slot.to + slot.len * i, bytes)?;
        }
    }
    *before += p.count;
    Ok(part)
}

/// The triangle list of `geo` at `tri_index` rewritten: each triangle of `order` the engine's
/// (from `pieces`) or the recipe's own, each group's corners listed as they first appear.
fn relist(geo: &mut [u8], tri_index: usize, pieces: &[Renumbered], order: &[Triangle]) -> R<()> {
    let total = order.len();
    let groups = u16_at(geo, tri_index)?;
    if index(u32_at(geo, tri_index + TRIS_AT)?) != total {
        return Err(Error::Damaged);
    }
    let words = tri_index + GROUPS_AT + GROUP_LEN * groups;
    let mut list = words + size_of::<u32>() * total;
    let mut done = 0;
    for group in 0..groups {
        let header = u32_at(geo, tri_index + GROUPS_AT + GROUP_LEN * group)?;
        let corners = index(header & CORNER_MASK) + 1;
        let count = index(header >> CORNER_BITS & CORNER_MASK) + 1;
        let mut local: BTreeMap<usize, u32> = BTreeMap::new();
        for _ in 0..count {
            let tri = match *order.get(done).ok_or(Error::Damaged)? {
                Triangle::Engine { piece, triangle } => *pieces
                    .get(piece)
                    .and_then(|p| p.get(&triangle))
                    .ok_or(Error::Damaged)?,
                Triangle::Own(tri) => tri,
            };
            let mut word = 0u32;
            for (k, corner) in tri.iter().enumerate() {
                let next = u32::try_from(local.len()).map_err(|_| Error::Damaged)?;
                let at = *local.entry(*corner).or_insert(next);
                if at == next {
                    let corner = u16::try_from(*corner).map_err(|_| Error::Damaged)?;
                    put(geo, list, &corner.to_le_bytes())?;
                    list += size_of::<u16>();
                }
                word |= at << (CORNER_BITS * u32::try_from(k).map_err(|_| Error::Damaged)?);
            }
            let group = u32::try_from(group).map_err(|_| Error::Damaged)?;
            put(
                geo,
                words + size_of::<u32>() * done,
                &(word | group << GROUP_SHIFT).to_le_bytes(),
            )?;
            done += 1;
        }
        if local.len() != corners {
            return Err(Error::Damaged);
        }
    }
    let all_corners = index(u32_at(geo, tri_index + CORNERS_AT)?);
    if done != total || list != words + size_of::<u32>() * total + size_of::<u16>() * all_corners {
        return Err(Error::Damaged);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::formats::mvp1::decode;
    use std::io::Write as _;

    fn text(out: &mut Vec<u8>, s: &str) {
        out.extend(i32::try_from(s.len()).unwrap().to_le_bytes());
        out.extend(s.as_bytes());
    }

    fn int(out: &mut Vec<u8>, n: usize) {
        out.extend(i32::try_from(n).unwrap().to_le_bytes());
    }

    /// `MVP1`, the body's size and the deflated body.
    fn recipe(body: &[u8]) -> Vec<u8> {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(body).unwrap();
        let mut out = b"MVP1".to_vec();
        int(&mut out, body.len());
        out.extend(z.finish().unwrap());
        out
    }

    /// A data file from a source span and new bytes, a model with one value scaled and one its
    /// own, and the manifest, whose source is missing: built, checked, the manifest left out.
    #[test]
    fn builds_data_and_models_from_the_copies() {
        let src = b"0123456789".to_vec();
        let stock: Vec<u8> = [
            &[7u8; HEAD][..],
            &2.0f32.to_le_bytes(),
            &5.0f32.to_le_bytes(),
        ]
        .concat();
        let sources = BTreeMap::from([
            ("esskey/a.zmt".to_owned(), src.clone()),
            ("esskey/stream/m.zft".to_owned(), stock.clone()),
        ]);
        let data = [&src[2..5], b"new"].concat();
        let model: Vec<u8> = [
            &[9u8; HEAD][..],
            &2.2f32.to_le_bytes(),
            &8.5f32.to_le_bytes(),
            b"geom",
        ]
        .concat();
        let mut b = Vec::new();
        int(&mut b, 3);
        // the data file
        b.push(0);
        text(&mut b, "x/a.zmt");
        b.extend(sha(&data));
        int(&mut b, data.len());
        int(&mut b, 1);
        text(&mut b, "esskey/a.zmt");
        b.extend(sha(&src));
        int(&mut b, 2);
        b.push(0);
        int(&mut b, 2);
        int(&mut b, 3);
        b.push(0xff);
        int(&mut b, 0);
        int(&mut b, 3);
        int(&mut b, 3);
        b.extend(b"new");
        // the model: value 0 scaled by rule 0, value 1 its own; geometry, no engine
        b.push(1);
        text(&mut b, "stream/m.zft");
        b.extend(sha(&model));
        text(&mut b, "esskey/stream/m.zft");
        b.extend(sha(&stock));
        b.extend([9u8; HEAD]);
        int(&mut b, 8);
        int(&mut b, 2);
        int(&mut b, 0);
        int(&mut b, 1);
        b.extend([0, u8::MAX]);
        b.extend(8.5f32.to_le_bytes());
        int(&mut b, 4);
        b.extend(b"geom");
        int(&mut b, 0);
        // the manifest
        b.push(0);
        text(&mut b, MANIFEST);
        b.extend([0; SHA_LEN]);
        int(&mut b, 1);
        int(&mut b, 1);
        text(&mut b, "esskey/vicerpf-mod.json");
        b.extend([0; SHA_LEN]);
        int(&mut b, 0);
        int(&mut b, 0);
        let built = build(&decode(&recipe(&b)).unwrap(), &sources).unwrap();
        assert_eq!(
            built.keys().collect::<Vec<_>>(),
            ["stream/m.zft", "x/a.zmt"]
        );
        assert_eq!(built["x/a.zmt"], data);
        assert_eq!(built["stream/m.zft"], model);
        let mut other = sources;
        other.insert("esskey/a.zmt".into(), b"other".to_vec());
        assert!(matches!(
            build(&decode(&recipe(&b)).unwrap(), &other),
            Err(Error::OtherSource(_))
        ));
    }
}
