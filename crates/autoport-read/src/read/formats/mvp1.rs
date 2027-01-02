//! A Principe Multivia `MVP1` build recipe decoded into the IR ([`autoport_ir::ir::recipe`]): its body
//! inflated, and each file's ops read in order. Layout: FORMATS.md -> "Multivia recipe".

use crate::read::formats::vicerpf::{self, Error};
use autoport_ir::ir::recipe::{
    Box3, DIMS, Data, Engine, File, HEAD, Make, Model, Origin, Piece, Recipe, Set, Slot, Source,
    Span, TRI, Triangle, Value,
};

type R<T> = Result<T, Error>;

/// A data file's op whose source is this takes the recipe's own bytes.
const NEW_BYTES: i8 = -1;
/// A model value whose rule is this is the recipe's own 4 bytes.
const OWN_VALUE: u8 = u8::MAX;
/// A file's kind: a data file; any other is a model.
const DATA: u8 = 0;
/// Fields of a slot: where from, how long, where to.
const SLOT: usize = 3;
/// A piece reference: the piece in the high byte, the triangle in the low 24 bits.
const PIECE_SHIFT: u32 = 24;
const PIECE_MASK: u32 = 0x00ff_ffff;
/// Triangle flags per byte, the first in the high bit.
const FLAGS: usize = 8;

/// The recipe's body, read in order.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> R<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or(Error::Recipe)?;
        self.0 = b;
        Ok(a)
    }
    fn array<const N: usize>(&mut self) -> R<[u8; N]> {
        self.bytes(N)?.try_into().map_err(|_| Error::Recipe)
    }
    fn byte(&mut self) -> R<u8> {
        let [b] = self.array()?;
        Ok(b)
    }
    fn len(&mut self) -> R<usize> {
        let n = i32::from_le_bytes(self.array()?);
        usize::try_from(n).map_err(|_| Error::Recipe)
    }
    fn text(&mut self) -> R<String> {
        let n = self.len()?;
        String::from_utf8(self.bytes(n)?.to_vec()).map_err(|_| Error::Recipe)
    }
    fn ints(&mut self, n: usize) -> R<Vec<usize>> {
        (0..n).map(|_| self.len()).collect()
    }
    fn f32s<const N: usize>(&mut self) -> R<[f32; N]> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = f32::from_le_bytes(self.array()?);
        }
        Ok(out)
    }
    fn source(&mut self) -> R<Source> {
        Ok(Source {
            name: self.text()?,
            sha: self.array()?,
        })
    }
}

/// Decodes an `MVP1` recipe: every file it makes and how.
///
/// # Errors
/// Not `MVP1`, its body is damaged, or a path leaves the mod.
pub fn decode(bytes: &[u8]) -> R<Recipe> {
    let body = vicerpf::recipe_body(bytes)?;
    let mut r = Reader(&body);
    let mut files = Vec::new();
    for _ in 0..r.len()? {
        let kind = r.byte()?;
        let path = r.text()?;
        if !vicerpf::safe(&path) {
            return Err(Error::RecipePath(path));
        }
        let sha = r.array()?;
        let make = if kind == DATA {
            Make::Data(data(&mut r)?)
        } else {
            Make::Model(model(&mut r)?)
        };
        files.push(File { path, sha, make });
    }
    Ok(Recipe { files })
}

fn data(r: &mut Reader<'_>) -> R<Data> {
    let size = r.len()?;
    let n = r.len()?;
    let sources = (0..n).map(|_| r.source()).collect::<R<_>>()?;
    let mut spans = Vec::new();
    for _ in 0..r.len()? {
        let s = i8::from_le_bytes([r.byte()?]);
        let from = if s == NEW_BYTES {
            Origin::Fresh
        } else {
            Origin::Source(usize::try_from(s).map_err(|_| Error::Recipe)?)
        };
        spans.push(Span {
            from,
            at: r.len()?,
            len: r.len()?,
        });
    }
    let n = r.len()?;
    Ok(Data {
        size,
        sources,
        spans,
        fresh: r.bytes(n)?.to_vec(),
    })
}

fn model(r: &mut Reader<'_>) -> R<Model> {
    let source = r.source()?;
    let head = r.array::<HEAD>()?;
    let size = r.len()?;
    let n = r.len()?;
    let wheres = r.ints(n)?;
    let rules = r.bytes(n)?;
    let mut values = Vec::with_capacity(n);
    for (at, rule) in wheres.into_iter().zip(rules) {
        let set = if *rule == OWN_VALUE {
            Set::Own(r.array()?)
        } else {
            Set::Rule(*rule)
        };
        values.push(Value { at, set });
    }
    let n = r.len()?;
    let geometry = r.bytes(n)?.to_vec();
    let engines = (0..r.len()?).map(|_| engine(r)).collect::<R<_>>()?;
    Ok(Model {
        source,
        head,
        size,
        values,
        geometry,
        engines,
    })
}

fn engine(r: &mut Reader<'_>) -> R<Engine> {
    let vertices = r.len()?;
    let tri_index = r.len()?;
    let count = r.len()?;
    let pieces = (0..count).map(|_| piece(r)).collect::<R<_>>()?;
    Ok(Engine {
        vertices,
        tri_index,
        pieces,
        order: order(r)?,
    })
}

fn piece(r: &mut Reader<'_>) -> R<Piece> {
    let positions = r.len()?;
    let triangles_at = r.len()?;
    let min = r.f32s::<DIMS>()?;
    let axis = u32::from_le_bytes(r.array()?);
    let step = r.f32s::<DIMS>()?;
    let count = r.len()?;
    let to = r.len()?;
    let takes = r.len()?;
    let take = r.ints(takes)?;
    let slot_count = r.len()?;
    let slots = r
        .ints(SLOT * slot_count)?
        .as_chunks::<SLOT>()
        .0
        .iter()
        .map(|&[from, len, to]| Slot { from, len, to })
        .collect();
    Ok(Piece {
        positions,
        triangles_at,
        bounds: Box3 { min, axis, step },
        count,
        to,
        take,
        slots,
    })
}

/// A rewritten triangle index: a flag per triangle (set: the engine's), the engine's as piece
/// references, the recipe's own as three columns of `u16` corners.
fn order(r: &mut Reader<'_>) -> R<Vec<Triangle>> {
    let total = r.len()?;
    let is_engine = r.bytes(total.div_ceil(FLAGS))?;
    let refs_len = r.len()?;
    let mut refs = r
        .bytes(refs_len)?
        .as_chunks::<{ size_of::<u32>() }>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b));
    let own_len = r.len()?;
    let own: Vec<usize> = r
        .bytes(own_len)?
        .as_chunks::<{ size_of::<u16>() }>()
        .0
        .iter()
        .map(|b| usize::from(u16::from_le_bytes(*b)))
        .collect();
    let owned = own_len / (TRI * size_of::<u16>());
    let mut own_done = 0;
    let mut out = Vec::with_capacity(total);
    for done in 0..total {
        let flags = is_engine.get(done / FLAGS).ok_or(Error::Recipe)?;
        out.push(if flags >> (FLAGS - 1 - done % FLAGS) & 1 == 1 {
            let piece_ref = refs.next().ok_or(Error::Recipe)?;
            let piece = usize::try_from(piece_ref >> PIECE_SHIFT).map_err(|_| Error::Recipe)?;
            let triangle = usize::try_from(piece_ref & PIECE_MASK).map_err(|_| Error::Recipe)?;
            Triangle::Engine { piece, triangle }
        } else {
            let mut tri = [0; TRI];
            for (k, corner) in tri.iter_mut().enumerate() {
                *corner = *own.get(own_done + k * owned).ok_or(Error::Recipe)?;
            }
            own_done += 1;
            Triangle::Own(tri)
        });
    }
    Ok(out)
}
