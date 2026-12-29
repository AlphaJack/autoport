//! The Principe Multivia's `MVP1` recipe, built as its installer's `files/builder.cs` does.
//!
//! Every file of a vicerpf mod adding `multivia`, from `car copy esskey multivia` and `car copy
//! sanchez multivia` output and the recipe's own bytes. Layout: FORMATS.md -> "Multivia recipe".
//!
//! The recipe is position-based: its ops name offsets into the copies' files. Each source is
//! checked by SHA-256 before it is read, and each result after it is made, so a copy that differs
//! from the one the recipe was made against stops the build.

use std::collections::BTreeMap;
use std::fmt;

use sha2::Digest as _;

use crate::read::formats::text::SHA_LEN;
use crate::read::formats::vicerpf;

#[derive(Debug)]
pub enum Error {
    Recipe(vicerpf::Error),
    /// The body ends or a number is out of range.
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
            Self::Recipe(e) => write!(f, "{e}"),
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
/// A data file's op whose source is this takes the recipe's own bytes.
const NEW_BYTES: i8 = -1;
/// A model value whose rule is this is the recipe's own 4 bytes.
const OWN_VALUE: u8 = u8::MAX;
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
const DIMS: usize = 3;
/// A slot: where from, how long, where to.
const SLOT: usize = 3;
const TRI: usize = 3;
/// Which axis each stored coordinate is, by a box's axis code.
const AXES: [[usize; DIMS]; DIMS] = [[2, 1, 0], [2, 0, 1], [0, 1, 2]];
/// A model's resource header, kept as the recipe gives it.
const HEAD: usize = 16;
/// Bytes of a stored corner: three packed coordinates.
const CORNER: usize = 8;
/// Where a geometry's position box starts after its vertex block.
const BOX_AT: usize = 0x60;
/// A box: min `f32` x3, axis code `u32`, step `f32` x3.
const BOX_LEN: usize = 28;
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
/// A piece reference: the piece in the high byte, the triangle in the low 24 bits.
const PIECE_SHIFT: u32 = 24;
const PIECE_MASK: u32 = 0x00ff_ffff;

/// The recipe's body, read in order.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> R<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or(Error::Damaged)?;
        self.0 = b;
        Ok(a)
    }
    fn array<const N: usize>(&mut self) -> R<[u8; N]> {
        self.bytes(N)?.try_into().map_err(|_| Error::Damaged)
    }
    fn i32(&mut self) -> R<i32> {
        Ok(i32::from_le_bytes(self.array()?))
    }
    fn len(&mut self) -> R<usize> {
        usize::try_from(self.i32()?).map_err(|_| Error::Damaged)
    }
    fn text(&mut self) -> R<String> {
        let n = self.len()?;
        String::from_utf8(self.bytes(n)?.to_vec()).map_err(|_| Error::Damaged)
    }
    fn ints(&mut self, n: usize) -> R<Vec<usize>> {
        (0..n).map(|_| self.len()).collect()
    }
}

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

/// Builds every file of the recipe `dat` from `sources` (the copies' files as
/// `<donor>/<path in the mod>`). The manifest is left out when its source is missing.
///
/// # Errors
/// The recipe is damaged, or a source or result is not the one it was made for.
pub fn build(dat: &[u8], sources: &BTreeMap<String, Vec<u8>>) -> R<BTreeMap<String, Vec<u8>>> {
    let body = vicerpf::recipe_body(dat).map_err(Error::Recipe)?;
    let mut r = Reader(&body);
    let mut out = BTreeMap::new();
    for _ in 0..r.len()? {
        let [kind] = r.array()?;
        let path = r.text()?;
        if !vicerpf::safe(&path) {
            return Err(Error::Recipe(vicerpf::Error::RecipePath(path)));
        }
        let want: [u8; SHA_LEN] = r.array()?;
        let made = if kind == 0 {
            match data(&mut r, sources) {
                Err(Error::NoSource(_)) if path == MANIFEST => continue,
                made => made?,
            }
        } else {
            model(&mut r, sources)?
        };
        if sha(&made) != want {
            return Err(Error::NotListed(path));
        }
        out.insert(path, made);
    }
    Ok(out)
}

fn source<'a>(r: &mut Reader<'_>, sources: &'a BTreeMap<String, Vec<u8>>) -> R<&'a [u8]> {
    let name = r.text()?;
    let want: [u8; SHA_LEN] = r.array()?;
    let b = sources
        .get(&name)
        .ok_or_else(|| Error::NoSource(name.clone()))?;
    if sha(b) != want {
        return Err(Error::OtherSource(name));
    }
    Ok(b)
}

/// A data file: spans of the sources and of the recipe's own bytes. Every op is read before a
/// missing source is reported, so the reader stays in step.
fn data(r: &mut Reader<'_>, sources: &BTreeMap<String, Vec<u8>>) -> R<Vec<u8>> {
    let size = r.len()?;
    let n = r.len()?;
    let mut src = Vec::new();
    let mut missing = None;
    for _ in 0..n {
        match source(r, sources) {
            Ok(b) => src.push(b),
            Err(Error::NoSource(p)) => {
                missing.get_or_insert(p);
                src.push(&[]);
            }
            Err(e) => return Err(e),
        }
    }
    let ops = r.len()?;
    let mut list = Vec::new();
    for _ in 0..ops {
        let [s] = r.array()?;
        let from = r.len()?;
        let len = r.len()?;
        list.push((i8::from_le_bytes([s]), from, len));
    }
    let n = r.len()?;
    let fresh = r.bytes(n)?;
    if let Some(p) = missing {
        return Err(Error::NoSource(p));
    }
    let (mut made, mut used) = (Vec::with_capacity(size), 0);
    for (s, at, n) in list {
        let span = if s == NEW_BYTES {
            used += n;
            fresh.get(used - n..used)
        } else {
            let b = usize::try_from(s).ok().and_then(|s| src.get(s));
            b.and_then(|b| b.get(at..at.checked_add(n)?))
        };
        made.extend_from_slice(span.ok_or(Error::Damaged)?);
    }
    if made.len() != size {
        return Err(Error::Damaged);
    }
    Ok(made)
}

/// A model: the source's system block with values scaled or replaced, the recipe's own
/// geometry, and the engine's triangles taken from the source into it.
fn model(r: &mut Reader<'_>, sources: &BTreeMap<String, Vec<u8>>) -> R<Vec<u8>> {
    let file = source(r, sources)?;
    let head = r.bytes(HEAD)?;
    let stock = file.get(HEAD..).ok_or(Error::Damaged)?;
    let size = r.len()?;
    let n = r.len()?;
    let wheres = r.ints(n)?;
    let rules = r.bytes(n)?;
    let mut sys = stock.get(..size).ok_or(Error::Damaged)?.to_vec();
    for (w, rule) in wheres.iter().zip(rules) {
        let at = w * size_of::<f32>();
        if *rule == OWN_VALUE {
            let value = r.bytes(size_of::<f32>())?;
            put(&mut sys, at, value)?;
        } else {
            let (scale, shift) = *RULES.get(usize::from(*rule)).ok_or(Error::Damaged)?;
            #[expect(clippy::cast_possible_truncation, reason = "as builder.cs: (float)v")]
            let v = f32_at(stock, at)?.mul_add(scale, shift) as f32;
            put(&mut sys, at, &v.to_le_bytes())?;
        }
    }
    let n = r.len()?;
    let mut g = r.bytes(n)?.to_vec();
    for _ in 0..r.len()? {
        engine(r, stock, &mut g)?;
    }
    Ok([head, &sys, &g].concat())
}

/// A position box: per stored coordinate its min and step, and which axis it is.
struct Bounds {
    min: [f64; 3],
    step: [f64; 3],
    axis: [usize; 3],
}

impl Bounds {
    fn read(b: &[u8], at: usize) -> R<Self> {
        let mut out = Self {
            min: [0.0; DIMS],
            step: [0.0; DIMS],
            axis: *AXES
                .get(index(u32_at(b, at + BOX_AXIS)?))
                .ok_or(Error::Damaged)?,
        };
        for k in 0..DIMS {
            out.min[k] = f32_at(b, at + k * size_of::<f32>())?;
            out.step[k] = f32_at(b, at + BOX_STEP + k * size_of::<f32>())?;
        }
        Ok(out)
    }
}

/// The corners of each triangle of the index at `at`.
fn triangles(b: &[u8], at: usize) -> R<Vec<[usize; 3]>> {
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
type Piece = BTreeMap<usize, [usize; 3]>;

/// One engine fix: corners of the source's triangles moved into the new geometry's box, and the
/// triangle list rewritten with them and the recipe's own triangles in drawing order.
fn engine(reader: &mut Reader<'_>, stock: &[u8], geo: &mut [u8]) -> R<()> {
    let vertices = reader.len()?;
    let tri_index = reader.len()?;
    let count = reader.len()?;
    let to_box = Bounds::read(geo, vertices + BOX_AT)?;
    let mut pieces = Vec::new();
    let mut before = 0;
    for _ in 0..count {
        pieces.push(piece(reader, stock, geo, &to_box, &mut before)?);
    }
    relist(reader, geo, tri_index, &pieces)
}

/// One piece of the engine: its corners moved into `geo` after the `before` placed already.
fn piece(
    reader: &mut Reader<'_>,
    stock: &[u8],
    geo: &mut [u8],
    to_box: &Bounds,
    before: &mut usize,
) -> R<Piece> {
    let positions = reader.len()?;
    let triangles_at = reader.len()?;
    let bounds = reader.bytes(BOX_LEN)?;
    let from = Bounds::read(bounds, 0)?;
    let count = reader.len()?;
    let to = reader.len()?;
    let takes = reader.len()?;
    let take = reader.ints(takes)?;
    let slot_count = reader.len()?;
    let slots = reader.ints(SLOT * slot_count)?;
    let tri = triangles(stock, triangles_at)?;
    let mut corners: Vec<usize> = Vec::new();
    for t in &take {
        corners.extend(tri.get(*t).ok_or(Error::Damaged)?);
    }
    corners.sort_unstable();
    corners.dedup();
    if corners.len() != count {
        return Err(Error::Damaged);
    }
    let renum: BTreeMap<usize, usize> = corners
        .iter()
        .enumerate()
        .map(|(i, corner)| (*corner, *before + i))
        .collect();
    let part = take
        .iter()
        .map(|t| (*t, tri[*t].map(|corner| renum[&corner])))
        .collect();
    for (i, corner) in corners.iter().enumerate() {
        let low = u32_at(stock, positions + CORNER * corner)?;
        let high = u32_at(stock, positions + CORNER * corner + size_of::<u32>())?;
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
        put(geo, to + CORNER * i, &lo.to_le_bytes())?;
        put(geo, to + CORNER * i + size_of::<u32>(), &hi.to_le_bytes())?;
        for &[from_at, len, to_at] in slots.as_chunks::<SLOT>().0 {
            let bytes = stock
                .get(from_at + len * corner..from_at + len * (corner + 1))
                .ok_or(Error::Damaged)?;
            put(geo, to_at + len * i, bytes)?;
        }
    }
    *before += count;
    Ok(part)
}

/// The triangle list of `geo` at `tri_index` rewritten: each triangle the engine's (from `pieces`)
/// or the recipe's own, in drawing order, each group's corners listed as they first appear.
fn relist(reader: &mut Reader<'_>, geo: &mut [u8], tri_index: usize, pieces: &[Piece]) -> R<()> {
    let total = reader.len()?;
    let is_engine = reader.bytes(total.div_ceil(BYTE as usize))?;
    let refs_len = reader.len()?;
    let refs = reader.bytes(refs_len)?;
    let own_len = reader.len()?;
    let own = reader.bytes(own_len)?;
    let owned = own.len() / (TRI * size_of::<u16>());
    let groups = u16_at(geo, tri_index)?;
    if index(u32_at(geo, tri_index + TRIS_AT)?) != total {
        return Err(Error::Damaged);
    }
    let words = tri_index + GROUPS_AT + GROUP_LEN * groups;
    let mut list = words + size_of::<u32>() * total;
    let (mut engine_done, mut own_done, mut done) = (0, 0, 0);
    for group in 0..groups {
        let header = u32_at(geo, tri_index + GROUPS_AT + GROUP_LEN * group)?;
        let corners = index(header & CORNER_MASK) + 1;
        let count = index(header >> CORNER_BITS & CORNER_MASK) + 1;
        let mut local: BTreeMap<usize, u32> = BTreeMap::new();
        for _ in 0..count {
            let flags = is_engine.get(done / BYTE as usize).ok_or(Error::Damaged)?;
            let tri = if flags >> (BYTE as usize - 1 - done % BYTE as usize) & 1 == 1 {
                let piece_ref = u32_at(refs, size_of::<u32>() * engine_done)?;
                engine_done += 1;
                *pieces
                    .get(index(piece_ref >> PIECE_SHIFT))
                    .and_then(|p| p.get(&index(piece_ref & PIECE_MASK)))
                    .ok_or(Error::Damaged)?
            } else {
                let mut tri = [0; TRI];
                for (k, corner) in tri.iter_mut().enumerate() {
                    *corner = u16_at(own, size_of::<u16>() * (own_done + k * owned))?;
                }
                own_done += 1;
                tri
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
        b.extend([0, OWN_VALUE]);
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
        let built = build(&recipe(&b), &sources).unwrap();
        assert_eq!(
            built.keys().collect::<Vec<_>>(),
            ["stream/m.zft", "x/a.zmt"]
        );
        assert_eq!(built["x/a.zmt"], data);
        assert_eq!(built["stream/m.zft"], model);
        let mut other = sources;
        other.insert("esskey/a.zmt".into(), b"other".to_vec());
        assert!(matches!(
            build(&recipe(&b), &other),
            Err(Error::OtherSource(_))
        ));
    }
}
