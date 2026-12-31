//! V car models into VI ones, over a stock donor car.
//!
//! The approach Vehicle Forge takes (`compiler/`, GPL-3.0-only): the VI file is a stock car's
//! `.zft` with its geometries replaced, so its skeleton, physics, shaders and the game's data
//! that names it stay valid. `OpenRage`'s `or-io` (MIT) reads both games' models and edits a VI
//! resource in place.
//!
//! Read the V model ([`source`](crate::read::source)) and the donor ([`donor`](crate::read::donor)); cut the source into one mesh
//! per shader ([`mesh`](crate::fit::mesh)), each vertex on the donor bone of its V bone's name ([`skin`](crate::read::skin)); write
//! each over a donor level 0 geometry, every declared channel filled, and hide the geometries
//! left ([`write`](mod@write)). Before that the source is moved (and optionally scaled) so its wheels sit on
//! the donor's, each wheel part on its donor bone; the donor's collision is kept and how far the
//! body ends past it is reported ([`fit`](crate::fit::place)). V shaders map to Vehicle Forge's glass, light and
//! opaque families ([`material`](crate::fit::material)). A car goes only over a car and a bike only over a bike, the
//! source's kind told by its metadata or its skeleton ([`body`](crate::fit::body)). After the write, the model and drawable boxes are refitted
//! ([`bounds`](crate::write::bounds)), the seats and steering wheel (a bike's handlebars and seats) move to the V model's with their collision children
//! ([`occupant`](crate::fit::occupant)), each written geometry's shader is keyed to its V colour map ([`bind`](crate::write::bind)), and the
//! textures those shaders draw with are embedded in the model ([`textures`](crate::write::textures)): stock cars have no
//! texture dictionary of their own (none of six searched in `levels.rpf`). A far level of detail is
//! simplified to near the donor's weight ([`mesh`](crate::fit::mesh)).
//!
//! What was found probing `or-io` (rev 5f5c0d5) on 1.0.2.1 files:
//! - The chassis collision of `akane` and `comet7` is geometry with no BVH, which carries shrunk
//!   copies of its vertices; `or-io` moves no such vertex, so the collision keeps the donor's
//!   shape. Celta's and Vehicle Forge's cars change their composites in ways `or-io` refuses.
//! - Stock cars from the game read (`akane_hi`: 355 bones, 33 geometries). Car `.zft` files
//!   other tools wrote (Valoria's, Czft's, a VISE stream car) are refused by its layout checks.
//! - A car is a few geometries by material, each over many bones: vertices carry their bone.
//! - V blend indices are swizzled (a rigid vertex's index is byte 2, its weight lane 2).
//! - Channel 33 (deformation records): `or-io` derives new records only where all are of one
//!   reference form, which few car geometries are; [`deform`](crate::write::deform) ports Vehicle Forge's copy from
//!   the nearest rigid donor vertex of the bone.
//! - Rigid geometries' meshlet lists carry a u16 per meshlet (header bit 30) that `or-io` does
//!   not rebuild under; they are dropped, as Vehicle Forge's encoder drops them, and bit 17
//!   (16-bit joints) is set as stock buffers set it.
//! - Row 0 texel densities not within 5 % of a power of 4 times their area ratio are snapped to
//!   one ([`streaming`](crate::write::streaming)); one geometry of `akane_hi` has a foreign pointer into its vertex buffer
//!   and takes no new vertices.

pub mod fit;
pub mod read;
pub mod rsc8;
pub mod vector;
pub mod write;

use std::sync::Arc;

use autoport_core::ir::Body;
use bytes::Bytes;

use or_io::container::rpf::Rpf9GrowError;
use or_io::gta6::headerless::{
    EmbedError, GeometryReplaceError, HeaderlessError, MaterialLayoutError,
};

/// What tells a source's kind, for [`Error::Body`].
const SKELETON: &str = "its skeleton (handlebars and no right-hand wheels make a bike)";
const METADATA: &str = "its V metadata";

/// The V model `source` (a `.yft` or `.ydr`) and its texture dictionaries (`.ytd`)
/// converted over the donor `.zft` (`donor`), fitted as `fitting` says.
///
/// A car goes only over a car, a bike only over a bike; the seats and steering wheel or handlebars
/// move to the source's.
/// The textures its shaders draw with are embedded in the model.
/// The source is read at its `detail`th level of detail, or a lower one where the donor has too few geometries for it.
/// `progress` is told each step as it starts.
///
/// # Errors
/// See [`Error`].
pub fn convert(
    source: &[u8],
    dictionaries: &[Bytes],
    donor: &[u8],
    fitting: fit::body::Fitting,
    detail: usize,
    progress: &dyn Fn(&str),
) -> Result<write::model::Converted, Error> {
    progress("reading the textures");
    let mut held = read::textures::read(source)?;
    for d in dictionaries {
        held.extend(read::textures::read(d)?);
    }
    progress("reading the donor");
    let (_, stock) = read::donor::read(donor)?;
    let onto = fit::place::wheels(&stock.bones, &stock.places);
    let (mut level, mut short) = (detail, None);
    loop {
        progress(&format!("reading the source at level of detail {level}"));
        let mut model = read::source::read(source, level)?;
        let (body, told) = fitting.source.map_or_else(
            || (fit::body::of(&model.bones), SKELETON),
            |b| (b, METADATA),
        );
        if body != fitting.donor {
            return Err(Error::Body {
                source: body,
                told,
                donor: fitting.donor,
            });
        }
        if model.detail < level {
            // no lower level: why the last one did not fit
            if let Some(e) = short {
                return Err(e);
            }
            progress(&format!(
                "the source has no level of detail {level}, reading {}",
                model.detail
            ));
        }
        progress("fitting the body to the donor's wheels");
        let from = fit::place::wheels(&model.bones, &model.places);
        let wheels = fit::place::Pairing {
            source: &from,
            donor: &onto,
        };
        let fitted = fit::place::fit(&mut model, wheels, stock.bound, fitting.mode);
        match write::model::convert(&model, donor, &held, fitting.donor, progress) {
            Err(e @ Error::NoRoom { .. }) => {
                progress(&format!(
                    "no room for level of detail {}, trying the next one",
                    model.detail
                ));
                short = Some(e);
                level += 1;
            }
            written => {
                let mut out = written?;
                out.report.splice(0..0, fitted.report);
                return Ok(out);
            }
        }
    }
}

/// A donor geometry `or-io` would not write a mesh over.
#[derive(Debug, Clone)]
pub struct MeshRefused {
    /// The donor's model and geometry, by index.
    pub model: usize,
    pub geometry: usize,
    /// The mesh's vertex count.
    pub vertices: usize,
    pub why: Arc<GeometryReplaceError>,
}

impl std::fmt::Display for MeshRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "geometry {}/{}: refused a mesh of {} vertices: {}",
            self.model, self.geometry, self.vertices, self.why
        )
    }
}

#[derive(Debug)]
pub enum Error {
    /// The V file is not a model, texture dictionary or archive `or-io` reads.
    Source(or_io::Error),
    /// The V file is a model of a kind that is not a car (a texture dictionary, ...).
    NotAModel(&'static str),
    /// The donor is not a loose VI resource.
    Rsc8(rsc8::Rsc8Error),
    /// The donor is a loose resource `or-io` does not read as a fragment.
    Donor(HeaderlessError),
    /// `or-io` refused to write the donor, or what it wrote does not read back.
    Write(Write),
    /// The source needs more geometries than the donor's level 0 has room for.
    NoRoom {
        meshes: usize,
        geometries: usize,
        refused: Vec<MeshRefused>,
    },
    /// A buffer read from the donor was not found where it was written.
    Lost(&'static str),
    /// The source is a car and the donor a bike, or the other way round; `told` says what tells
    /// the source's kind.
    Body {
        source: Body,
        told: &'static str,
        donor: Body,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Source(e) => write!(f, "the V file: {e}"),
            Self::NotAModel(kind) => write!(f, "the V file is a {kind}, not a model"),
            Self::Rsc8(e) => write!(f, "the donor: {e}"),
            Self::Donor(e) => write!(f, "the donor: {e}"),
            Self::Write(e) => write!(f, "writing the donor: {e}"),
            Self::NoRoom {
                meshes,
                geometries,
                refused,
            } => {
                write!(
                    f,
                    "the source makes {meshes} meshes (one per shader or family, cut at 32,768 vertices or fewer), and \
                     the donor's level 0 has {geometries} geometries that take new vertices"
                )?;
                for r in refused {
                    write!(f, "\n  {r}")?;
                }
                Ok(())
            }
            Self::Lost(what) => write!(f, "{what} was not found in the donor's bytes"),
            Self::Body {
                source,
                told,
                donor,
            } => write!(
                f,
                "the V model: a {source} by {told}; the donor is a {donor}, and a {source} is made only over a {source}"
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Source(e) => Some(e),
            Self::Rsc8(e) => Some(e),
            Self::Donor(e) => Some(e),
            Self::Write(e) => Some(e),
            Self::NotAModel(_) | Self::NoRoom { .. } | Self::Lost(_) | Self::Body { .. } => None,
        }
    }
}

/// What `or-io` refused to write into the donor, or what does not read back.
#[derive(Debug)]
pub enum Write {
    /// The written fragment does not read back.
    Reread(HeaderlessError),
    Geometry(GeometryReplaceError),
    Materials(MaterialLayoutError),
    /// The virtual section does not grow by the texture lists.
    Grow(Rpf9GrowError),
    Embed {
        texture: String,
        source: EmbedError,
    },
    /// More textures than a dictionary's 16-bit count, or than its lists' size takes.
    TooManyTextures(usize),
    /// The written dictionary does not read back.
    Dictionary(HeaderlessError),
    /// An embedded texture of it does not read back.
    Texture(HeaderlessError),
    /// A texture reads back under another word, or its pixels do not untile.
    OtherWord(String),
    /// A texture is not in the dictionary read back.
    Missing(String),
}

impl std::fmt::Display for Write {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reread(e) => write!(f, "the written fragment does not read back: {e}"),
            Self::Geometry(e) => e.fmt(f),
            Self::Materials(e) => e.fmt(f),
            Self::Grow(e) => e.fmt(f),
            Self::Embed { texture, source } => write!(f, "texture {texture}: {source}"),
            Self::TooManyTextures(n) => write!(f, "too many textures: {n}"),
            Self::Dictionary(e) => write!(f, "the embedded textures do not read back: {e}"),
            Self::Texture(e) => write!(f, "an embedded texture does not read back: {e}"),
            Self::OtherWord(t) => write!(
                f,
                "texture {t} reads back under another word, or its pixels do not untile"
            ),
            Self::Missing(t) => {
                write!(f, "texture {t} is not in the embedded dictionary read back")
            }
        }
    }
}

impl std::error::Error for Write {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Reread(e) | Self::Dictionary(e) | Self::Texture(e) => Some(e),
            Self::Geometry(e) => Some(e),
            Self::Materials(e) => Some(e),
            Self::Grow(e) => Some(e),
            Self::Embed { source, .. } => Some(source),
            Self::TooManyTextures(_) | Self::OtherWord(_) | Self::Missing(_) => None,
        }
    }
}

impl From<Write> for Error {
    fn from(e: Write) -> Self {
        Self::Write(e)
    }
}

impl From<rsc8::Rsc8Error> for Error {
    fn from(e: rsc8::Rsc8Error) -> Self {
        Self::Rsc8(e)
    }
}
