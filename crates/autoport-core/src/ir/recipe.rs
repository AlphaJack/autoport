//! A Principe Multivia `MVP1` build recipe, decoded: the files it makes and the ops that make each
//! from the copies' files. A node of the car IR.
//!
//! The reader (`read/formats/mvp1.rs`) decodes the recipe's deflated body; the writer
//! (`write/multivia.rs`) runs the ops, as the installer's `files/builder.cs` does. Layout:
//! FORMATS.md -> "Multivia recipe".

use crate::text::SHA_LEN;

/// Bytes of a model's resource header, kept as the recipe gives it.
pub const HEAD: usize = 16;
/// Coordinates of a position.
pub const DIMS: usize = 3;
/// Corners of a triangle.
pub const TRI: usize = 3;

/// A SHA-256 digest.
pub type Sha = [u8; SHA_LEN];

/// A recipe as a car copy is built from it (`CopySource::Recipe`, decoded when scanned).
///
/// The stock cars its sources are `car copy` outputs of, the game's entries it takes as they are,
/// and every file it makes.
#[derive(Debug, Clone, PartialEq)]
pub struct Build {
    pub donors: Vec<String>,
    pub stock: Vec<StockPart>,
    pub recipe: Recipe,
}

/// A game entry an `MVP1` recipe builds from as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockPart {
    /// Its path among the recipe's sources.
    pub path: String,
    /// The game file (`levels.rpf`), its nested archive's key and the entry's key.
    pub file: String,
    pub archive: u64,
    pub key: u64,
}

/// Every file the recipe makes, in its order.
#[derive(Debug, Clone, PartialEq)]
pub struct Recipe {
    pub files: Vec<File>,
}

/// A file the recipe makes: its path in the mod, the digest of the bytes made, how they are made.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub path: String,
    pub sha: Sha,
    pub make: Make,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Make {
    Data(Data),
    Model(Model),
}

/// A file of the copies a file is made from (`<donor>/<path in the mod>`), by the digest of the
/// bytes the recipe was made against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    pub sha: Sha,
}

/// A data file: spans of its sources and of the recipe's own bytes, `size` in all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Data {
    pub size: usize,
    pub sources: Vec<Source>,
    pub spans: Vec<Span>,
    /// The recipe's own bytes, taken in order by the spans from [`Origin::Fresh`].
    pub fresh: Vec<u8>,
}

/// `len` bytes from `at` of a source, or the next `len` of the recipe's own bytes (`at` unused).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: Origin,
    pub at: usize,
    pub len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// The recipe's own bytes.
    Fresh,
    /// A source, by its place in [`Data::sources`].
    Source(usize),
}

/// A model: the source's system block (after its [`HEAD`]) with values set, the recipe's own
/// geometry, and the engine's triangles taken from the source into it.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub source: Source,
    pub head: [u8; HEAD],
    /// Bytes of the system block.
    pub size: usize,
    pub values: Vec<Value>,
    pub geometry: Vec<u8>,
    pub engines: Vec<Engine>,
}

/// A value of the system block, by its place in `f32`s, and what it becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value {
    pub at: usize,
    pub set: Set,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    /// The stock value scaled and shifted by a rule of the builder, by number.
    Rule(u8),
    /// The recipe's own 4 bytes.
    Own([u8; size_of::<f32>()]),
}

/// One engine fix of a model's geometry: the vertex block at `vertices` takes the source's
/// pieces, and the triangle index at `tri_index` is rewritten in `order`.
#[derive(Debug, Clone, PartialEq)]
pub struct Engine {
    pub vertices: usize,
    pub tri_index: usize,
    pub pieces: Vec<Piece>,
    /// Every triangle of the index, in drawing order.
    pub order: Vec<Triangle>,
}

/// A position box: min per stored coordinate, the code of which axis each is, step per stored
/// coordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Box3 {
    pub min: [f32; DIMS],
    pub axis: u32,
    pub step: [f32; DIMS],
}

/// A piece of the engine: the source's triangles `take` of the index at `triangles_at`, their
/// `count` corners read at `positions` in box `bounds` and written at `to` of the geometry.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub positions: usize,
    pub triangles_at: usize,
    pub bounds: Box3,
    pub count: usize,
    pub to: usize,
    pub take: Vec<usize>,
    pub slots: Vec<Slot>,
}

/// Per-corner bytes copied along with the positions: `len` per corner, from `from` of the source
/// to `to` of the geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub from: usize,
    pub len: usize,
    pub to: usize,
}

/// A triangle of a rewritten index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Triangle {
    /// A triangle of the source, by its piece and its number in the source's index.
    Engine { piece: usize, triangle: usize },
    /// The recipe's own, by its corners.
    Own([usize; TRI]),
}
