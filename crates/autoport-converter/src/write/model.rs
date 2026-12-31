//! The source's meshes written over the donor's level 0 geometries, every channel each declares
//! filled, and every donor geometry left over collapsed to a point.
//!
//! Channel 33: `or-io` derives new records only where a geometry's records are all of the
//! reference form under one lane 0, which few car geometries are. So before the write each target's
//! records are made that form (the vertex's own position, lane 0 `0x8000`), which `or-io` then
//! carries over, and after it they are written again from the donor's rigid vertices
//! ([`deform`](mod@crate::write::deform)).

use std::collections::BTreeSet;
use std::sync::Arc;

use autoport_core::ir::Body;
use autoport_core::span::Span;
use or_io::container::rpf::{Rpf9Form, Rpf9Role, Rpf9Sections};
use or_io::gta6::headerless::{
    Geometry, GeometryAt, GeometryEdit, GeometryReplaceError, GeometryWriteError, Model,
    ModelTexture, Palette, Shader, SkeletonOwner, read_drawable_with_bound, read_skeleton_of,
    replace_geometry,
};

use crate::fit::material::{family, role};
use crate::fit::mesh::{Chunk, MAX_VERTICES, MIN_VERTICES, chunks, simplified};
use crate::fit::occupant::{occupied, seat};
use crate::read::layout::{BUFFER_WORDS, COUNT, RECORD_COUNTS, places, row0};
use crate::read::skin::Rig;
use crate::read::source::{Part, Source};
use crate::read::textures::{Held, tiled};
use crate::rsc8::Loose;
use crate::write::bind::{Drawn, bind, maps};
use crate::write::bounds::{around, refit};
use crate::write::deform::{self, OWNED, Samples};
use crate::write::streaming::{ratio, snapped};
use crate::write::textures::embed;
use crate::{Error, MeshRefused, Write};

/// Channels by declaration index.
const UV_TANGENTS: std::ops::RangeInclusive<u8> = 9..=11;
const WEIGHTS: u8 = 16;
/// The first grid a far level of detail is simplified on, in metres; each next one is twice as
/// coarse, up to the last.
const FIRST_CELL: f32 = 0.005;
const LAST_CELL: f32 = 0.5;
const MILLIMETRES: f32 = 1000.0;
/// How many times the donor level's vertices a mesh set may hold before it is simplified.
const BUDGET: usize = 2;
const SECOND_WEIGHTS: u8 = 17;
const JOINTS: u8 = 20;
const SECOND_JOINTS: u8 = 21;
const COLOURS: std::ops::RangeInclusive<u8> = 24..=26;
const UVS: std::ops::RangeInclusive<u8> = 28..=33;
/// Row 0's words: texture coordinates 28 to 30 by density; 31's word is read only for its sign,
/// which `or-io` keeps.
const DENSITIES: std::ops::Range<u8> = 28..31;
const DENSITY_BYTES: usize = 4;
/// Blend-index forms by DXGI code and size: one byte holds bones up to 255; 16 bytes keep a
/// per-vertex field `or-io` cannot derive, so the vertex count stays.
const BYTE_CODES: [u8; 2] = [0x3E, 0x1E];
const FIXED: (u8, u8) = (0x03, 16);
/// Index buffer header bits, as (byte, mask) of its first word. Bit 30 adds per-meshlet words
/// after the vertex list, which `or-io` cannot derive and refuses to rebuild under; Vehicle Forge's
/// encoder (`compiler/meshlet_buffer.py`) writes rigid buffers without them. Bit 17 is the byte
/// shift of a 16-bit joint stream: stock buffers set it exactly where channel 20 is `0x39`.
const MESHLET_WORDS: (usize, u8) = (3, 0x40);
const WIDE_JOINTS: (usize, u8) = (2, 0x02);
/// The meshlet record states bit 30 again as bit 31 of its counts word.
const RECORD_FLAG: (usize, u8) = (RECORD_COUNTS + 3, 0x80);
const RECORD_BYTES: usize = RECORD_COUNTS + 4;
/// A meshlet list's header words, words per meshlet record, and the words it pads to.
const HEAD_WORDS: usize = 3;
const MESHLET_RECORD_WORDS: usize = 4;
const PAD_WORDS: usize = 4;
const TWO_BYTE: (u8, u8) = (0x39, 2);
/// Channel 4 holds normals (and in one form tangents).
const NORMALS: u8 = 4;
/// A texture coordinate in the 16-bit form holds -4 to 4.
const SHORT_UV: (u8, u8) = (0x26, 4);
const SHORT_UV_REACH: f32 = 3.999;
const LEVEL: usize = 0;
/// A colour no donor value gives.
const WHITE: [f32; 4] = [1.0; 4];
const ALONE: [f32; LANES] = [1.0, 0.0, 0.0, 0.0];
/// Lanes of a weight or blend-index element, and corners of a triangle.
const LANES: usize = 4;
const CORNERS: usize = 3;
/// What `or-io`'s refusals of a mesh whose meshlet index data passes its 16-bit fields say (too
/// many meshlets, list entries or triangles before a meshlet): a smaller mesh fits.
const PAST_U16: &str = "65,535";

/// The written `.zft` and what went where.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Converted {
    pub bytes: Vec<u8>,
    pub report: Vec<String>,
}

/// A donor geometry a chunk may take.
struct Target<'a> {
    at: GeometryAt,
    geometry: &'a Geometry,
    palette: &'a Palette,
    /// The largest blend index its form holds.
    reach: u16,
    /// Its shader's family (name hash).
    family: u32,
}

/// `source` written into the donor `.zft` (`donor`), a `body` (car or bike).
///
/// # Errors
/// The donor is not a fragment `or-io` reads and writes, or the source needs more geometries than
/// its level 0 offers.
pub fn convert(
    source: &Source,
    donor: &[u8],
    textures: &[Held],
    body: Body,
    progress: &dyn Fn(&str),
) -> Result<Converted, Error> {
    let mut loose = Loose::read(donor)?;
    let read = read_drawable_with_bound(&loose.virtual_section, Some(&loose.physical))
        .map_err(Error::Donor)?;
    let skeleton =
        read_skeleton_of(&loose.virtual_section, SkeletonOwner::Fragment).map_err(Error::Donor)?;
    let bones = skeleton.map_or_else(Vec::new, |s| s.bones);
    let rig = Rig {
        names: bones.iter().map(|b| b.name.to_ascii_lowercase()).collect(),
        hashes: bones.iter().map(|b| b.hash).collect(),
    };
    let models: &[Model] = read.drawable.levels[LEVEL].as_deref().unwrap_or_default();
    let samples = Samples::of(models, &rig);
    let shaders = &read.drawable.shaders;
    let want = |c: &Chunk| family_of(source, c.shader);
    let start = Rpf9Sections {
        form: Rpf9Form::BlockMapped,
        virtual_section: std::mem::take(&mut loose.virtual_section),
        physical: std::mem::take(&mut loose.physical),
    };
    // as many meshes as geometries, one fewer each time a geometry refuses every mesh; each cut
    // smaller while a mesh's meshlets pass `or-io`'s 16-bit fields
    let (mut room, mut cap) = (targets(models, shaders).0.len(), MAX_VERTICES);
    // a far level of detail stays near the donor's weight
    let budget = BUDGET * weight(models);
    let mut pieces;
    let (mut sections, (pairs, rest, refused)) = loop {
        pieces = pieces_for(source, &rig, (room, budget, cap), progress);
        progress(&format!(
            "writing {} meshes over {room} donor geometries",
            pieces.len()
        ));
        let mut trial = start.clone();
        let offered = targets(models, shaders);
        match assign(&pieces, offered, &mut trial, &rig, &want, progress) {
            Err(Error::NoRoom { refused, .. })
                if cap > MIN_VERTICES && refused.iter().any(past_u16) =>
            {
                cap /= 2;
                progress(&format!(
                    "a mesh's meshlets passed 65,535: cutting at {cap} vertices"
                ));
            }
            Err(Error::NoRoom { .. }) if room > 1 && pieces.len() >= room => {
                room -= 1;
                progress(&format!("a donor geometry refused: fitting {room} meshes"));
            }
            assigned => break (trial, assigned?),
        }
    };
    let mut report = placed(&refused, &pairs);
    for (at, g) in rest {
        report.push(hide(&mut sections, at, g));
    }
    refit_boxes(&mut sections, &pairs)?;
    progress("copying the donor's deformation records");
    restamp(&mut sections, &pairs, &samples, &rig)?;
    if samples.is_empty() {
        report.push("the donor has no rigid vertex with a deformation record".to_owned());
    }
    progress(&format!("moving the {}", occupied(body)));
    report.extend(seat(&mut sections, source, body)?);
    report.extend(dress(
        source,
        &pairs,
        shaders,
        textures,
        &mut sections,
        progress,
    )?);
    loose.virtual_section = sections.virtual_section;
    loose.physical = sections.physical;
    Ok(Converted {
        bytes: loose.write()?,
        report,
    })
}

/// The report's lines for the refusals and for each mesh written.
fn placed(refused: &[MeshRefused], pairs: &[(&Chunk, Target<'_>)]) -> Vec<String> {
    let mut report: Vec<String> = refused.iter().map(ToString::to_string).collect();
    for (chunk, t) in pairs {
        report.push(format!(
            "geometry {}/{}: {} vertices, {} triangles from {}",
            t.at.model,
            t.at.geometry,
            chunk.positions.len(),
            chunk.triangles.len(),
            chunk.from.join(", ")
        ));
    }
    report
}

/// The model and drawable boxes grown around each written mesh.
fn refit_boxes(sections: &mut Rpf9Sections, pairs: &[(&Chunk, Target<'_>)]) -> Result<(), Error> {
    let fitted: Vec<_> = pairs
        .iter()
        .filter_map(|(chunk, t)| {
            around(&chunk.positions).map(|b| (t.at.level, t.at.model, t.at.geometry, b))
        })
        .collect();
    refit(&mut sections.virtual_section, &fitted).ok_or(Error::Lost("the model and drawable boxes"))
}

fn weight(models: &[Model]) -> usize {
    (models.iter())
        .flat_map(|m| m.geometries.iter().flatten())
        .map(|g| g.vertex_count as usize)
        .sum()
}

/// The source's meshes: at most `room` of them and `budget` vertices where it takes merging
/// families and simplifying.
fn pieces_for(
    source: &Source,
    rig: &Rig,
    (room, budget, cap): (usize, usize, usize),
    progress: &dyn Fn(&str),
) -> Vec<Chunk> {
    let over = |pieces: &[Chunk]| {
        pieces.len() > room || pieces.iter().map(|c| c.positions.len()).sum::<usize>() > budget
    };
    let mut pieces = chunks(&source.parts, rig, cap);
    if pieces.len() > room {
        // a lower level of detail has few geometries: one mesh per family, not per shader
        pieces = chunks(&by_family(source), rig, cap);
    }
    // still too many: a far level of detail, simplified on a grid coarser each time
    let mut cell = FIRST_CELL;
    while over(&pieces) && cell < LAST_CELL {
        progress(&format!(
            "{} meshes of {} vertices for {room} geometries and {budget} vertices: merging \
             vertices {:.0} mm apart",
            pieces.len(),
            pieces.iter().map(|c| c.positions.len()).sum::<usize>(),
            cell * MILLIMETRES
        ));
        pieces = chunks(&simplified(&by_family(source), cell), rig, cap);
        cell += cell;
    }
    pieces
}

/// Whether `or-io` refused a mesh for its size, not the geometry: its meshlets pass a 16-bit field.
fn past_u16(r: &MeshRefused) -> bool {
    matches!(
        &*r.why,
        GeometryReplaceError::Write(GeometryWriteError::Refused(why)) if why.contains(PAST_U16)
    )
}

/// The Vehicle Forge shader family a source shader maps to.
fn family_of(source: &Source, shader: u16) -> u32 {
    let effect = source
        .materials
        .get(usize::from(shader))
        .map_or(0, |m| m.effect);
    family(role(effect).0)
}

/// The source's parts, each drawn with the first shader of its family.
fn by_family(source: &Source) -> Vec<Part> {
    let mut first: Vec<(u32, u16)> = Vec::new();
    source
        .parts
        .iter()
        .map(|p| {
            let wanted = family_of(source, p.shader);
            let shader = if let Some(&(_, s)) = first.iter().find(|(f, _)| *f == wanted) {
                s
            } else {
                first.push((wanted, p.shader));
                p.shader
            };
            Part {
                shader,
                ..p.clone()
            }
        })
        .collect()
}

/// The textures tiled, the shaders bound to them, and the textures they draw with embedded;
/// lines saying what was done.
fn dress(
    source: &Source,
    pairs: &[(&Chunk, Target<'_>)],
    shaders: &[Shader],
    textures: &[Held],
    sections: &mut Rpf9Sections,
    progress: &dyn Fn(&str),
) -> Result<Vec<String>, Error> {
    progress(&format!("tiling {} textures", textures.len()));
    let (converted, mut report) = tiled(textures);
    progress("binding the shaders to their colour maps");
    let drawn: Vec<Drawn> = (pairs.iter())
        .map(|(c, t)| Drawn {
            source_shader: c.shader,
            vertices: c.positions.len(),
            donor_shader: t.geometry.shader,
        })
        .collect();
    let held: Vec<String> = converted.iter().map(|t| t.name.clone()).collect();
    let maps = maps(source, &drawn, &held);
    if maps.is_empty() {
        report.push("no written mesh has a colour map among the textures".to_owned());
        return Ok(report);
    }
    report
        .push(bind(sections, shaders, &maps).unwrap_or_else(|e| format!("shaders not bound: {e}")));
    let used: BTreeSet<&String> = maps.values().collect();
    let embedded: Vec<&ModelTexture> = converted
        .iter()
        .filter(|t| used.contains(&t.name))
        .collect();
    progress(&format!(
        "embedding {} textures in the model",
        embedded.len()
    ));
    embed(sections, &embedded)?;
    report.push(format!(
        "{} textures embedded in the model: {}",
        embedded.len(),
        embedded
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    ));
    Ok(report)
}

/// Every level 0 geometry, as a target where its blend indices can take new vertices.
fn targets<'a>(
    models: &'a [Model],
    shaders: &[Shader],
) -> (Vec<Target<'a>>, Vec<(GeometryAt, &'a Geometry)>) {
    let (mut open, mut closed) = (Vec::new(), Vec::new());
    for (model, m) in models.iter().enumerate() {
        for (geometry, g) in m.geometries.iter().enumerate() {
            let Ok(g) = g else { continue };
            let at = GeometryAt {
                level: LEVEL,
                model,
                geometry,
            };
            let joints = g.channels.iter().find(|c| c.index == JOINTS);
            match (joints, &m.palette, &g.positions) {
                (Some(c), Ok(palette), Ok(_)) if (c.code, c.size) != FIXED => open.push(Target {
                    at,
                    geometry: g,
                    palette,
                    reach: if BYTE_CODES.contains(&c.code) {
                        u16::from(u8::MAX)
                    } else {
                        u16::MAX
                    },
                    family: shaders
                        .get(usize::from(g.shader))
                        .map_or(0, |s| s.name_hash),
                }),
                _ => closed.push((at, g)),
            }
        }
    }
    open.sort_by_key(|t| std::cmp::Reverse(t.geometry.vertex_count));
    (open, closed)
}

type Assigned<'c, 'g> = (
    Vec<(&'c Chunk, Target<'g>)>,
    Vec<(GeometryAt, &'g Geometry)>,
    Vec<MeshRefused>,
);

/// Each chunk, largest first, written over the largest target left whose blend indices reach
/// its bones and which `or-io` writes; a target it refuses is tried no more for that chunk, and
/// its refusal is reported.
fn assign<'c, 'g>(
    pieces: &'c [Chunk],
    (open, mut rest): (Vec<Target<'g>>, Vec<(GeometryAt, &'g Geometry)>),
    sections: &mut Rpf9Sections,
    rig: &Rig,
    want: &dyn Fn(&Chunk) -> u32,
    progress: &dyn Fn(&str),
) -> Result<Assigned<'c, 'g>, Error> {
    let geometries = open.len();
    let mut order: Vec<&Chunk> = pieces.iter().collect();
    order.sort_by_key(|c| std::cmp::Reverse(c.positions.len()));
    let mut left: Vec<Option<Target<'g>>> = open.into_iter().map(Some).collect();
    let (mut pairs, mut refused) = (Vec::new(), Vec::new());
    for chunk in order {
        let highest = chunk.bones.iter().copied().max().unwrap_or(0);
        let (mut placed, mut dead) = (None, Vec::new());
        // Targets of the family the chunk's role wants first, each group largest first.
        let family = want(chunk);
        let mut tries: Vec<usize> = (0..left.len()).collect();
        tries.sort_by_key(|&k| left[k].as_ref().is_none_or(|t| t.family != family));
        for k in tries {
            let Some(t) = &left[k] else { continue };
            if u16::try_from(highest).map_or(true, |b| b > t.reach) {
                continue;
            }
            progress(&format!(
                "geometry {}/{}: a mesh of {} vertices",
                t.at.model,
                t.at.geometry,
                chunk.positions.len()
            ));
            let mut trial = sections.clone();
            prepare(&mut trial, t)?;
            let done = replace_geometry(
                &mut trial,
                Rpf9Role::DrawableWithBound,
                None,
                t.at,
                &edit(chunk, t, rig),
            );
            match done {
                Ok(_) => {
                    *sections = trial;
                    placed = Some(k);
                    break;
                }
                Err(e) => {
                    // Only a blend index past the form depends on the mesh; any other refusal
                    // holds for every mesh.
                    let by_mesh = matches!(
                        e,
                        GeometryReplaceError::Write(GeometryWriteError::Channel {
                            channel: JOINTS,
                            ..
                        })
                    );
                    if !by_mesh {
                        dead.push(k);
                    }
                    refused.push(MeshRefused {
                        model: t.at.model,
                        geometry: t.at.geometry,
                        vertices: chunk.positions.len(),
                        why: Arc::new(e),
                    });
                }
            }
        }
        for k in dead {
            if let Some(t) = left[k].take() {
                rest.push((t.at, t.geometry));
            }
        }
        let slot = placed
            .and_then(|k| left[k].take())
            .ok_or_else(|| Error::NoRoom {
                meshes: pieces.len(),
                geometries,
                refused: refused.clone(),
            })?;
        pairs.push((chunk, slot));
    }
    rest.extend(left.into_iter().flatten().map(|t| (t.at, t.geometry)));
    Ok((pairs, rest, refused))
}

fn span<'s>(section: &'s mut [u8], at: Span, what: &'static str) -> Result<&'s mut [u8], Error> {
    at.of_mut(section).ok_or(Error::Lost(what))
}

/// Words of a meshlet list without per-meshlet words: a 3-word header, 4 words per meshlet, a
/// word per triangle and the u16 vertex list, padded to 4 words.
fn without_meshlet_words(index: &[u8]) -> Option<u32> {
    let word = |k: usize| -> Option<usize> {
        let bytes: [u8; COUNT] = index.get(COUNT * k..COUNT * (k + 1))?.try_into().ok()?;
        usize::try_from(u32::from_le_bytes(bytes)).ok()
    };
    let meshlets = word(0)? & usize::from(u16::MAX);
    let triangles = word(1)?;
    let list = word(2)?;
    let words = (HEAD_WORDS + MESHLET_RECORD_WORDS * meshlets + triangles + list.div_ceil(2))
        .next_multiple_of(PAD_WORDS);
    u32::try_from(words).ok()
}

/// Geometry `geometry`'s index header and meshlet record without per-meshlet words.
fn unwords(sections: &mut Rpf9Sections, geometry: GeometryAt) -> Result<(), Error> {
    let at = places(&sections.virtual_section, geometry).ok_or(Error::Lost("a donor geometry"))?;
    let index = span(
        &mut sections.physical,
        Span {
            at: at.index_data.0,
            len: at.index_data.1,
        },
        "a donor index buffer",
    )?;
    index[MESHLET_WORDS.0] &= !MESHLET_WORDS.1;
    let words = without_meshlet_words(index).ok_or(Error::Lost("a donor index header"))?;
    span(
        &mut sections.virtual_section,
        Span {
            at: at.index_buffer + BUFFER_WORDS,
            len: COUNT,
        },
        "a donor index buffer",
    )?
    .copy_from_slice(&words.to_le_bytes());
    span(
        &mut sections.virtual_section,
        Span {
            at: at.record,
            len: RECORD_BYTES,
        },
        "a donor meshlet record",
    )?[RECORD_FLAG.0] &= !RECORD_FLAG.1;
    Ok(())
}

/// Target `t` made writable: its index header and meshlet record without per-meshlet words, and
/// its deformation records the reference form of its own positions.
fn prepare(sections: &mut Rpf9Sections, t: &Target<'_>) -> Result<(), Error> {
    let g = t.geometry;
    unwords(sections, t.at)?;
    let at = places(&sections.virtual_section, t.at).ok_or(Error::Lost("a donor geometry"))?;
    snap_densities(&mut sections.virtual_section, t)?;
    let (Some(c), Ok(positions)) = (deform::channel(g), &g.positions) else {
        return Ok(());
    };
    let records: Vec<u8> = positions
        .iter()
        .flat_map(|p| deform::own(OWNED, *p))
        .collect();
    let start = at.vertex_data.0 + c.offset as usize;
    span(
        &mut sections.physical,
        Span {
            at: start,
            len: records.len(),
        },
        "a donor deformation stream",
    )?
    .copy_from_slice(&records);
    Ok(())
}

/// `t`'s row 0 densities each made a power of 4 times its channel's area ratio as read.
fn snap_densities(v: &mut [u8], t: &Target<'_>) -> Result<(), Error> {
    let g = t.geometry;
    let Some(row) = row0(v, t.at) else {
        return Ok(());
    };
    let held = g.positions.as_deref().unwrap_or_default();
    for channel in DENSITIES {
        let Some((_, was)) = g.vertices.uvs.iter().find(|(i, _)| *i == channel) else {
            continue;
        };
        let at = row + DENSITY_BYTES * usize::from(channel - DENSITIES.start);
        let word = span(
            v,
            Span {
                at,
                len: DENSITY_BYTES,
            },
            "a donor density",
        )?;
        let stored = f32::from_le_bytes(
            word.try_into()
                .map_err(|_| Error::Lost("a donor density"))?,
        );
        if let Some(density) = snapped(stored, ratio(held, &g.triangles, was)) {
            word.copy_from_slice(&density.to_le_bytes());
        }
    }
    Ok(())
}

/// The deformation records of every written target, from the donor's rigid vertices, and the
/// 16-bit joint shift in the index header where its joints are 16-bit.
fn restamp(
    sections: &mut Rpf9Sections,
    pairs: &[(&Chunk, Target<'_>)],
    samples: &Samples,
    rig: &Rig,
) -> Result<(), Error> {
    let written = read_drawable_with_bound(&sections.virtual_section, Some(&sections.physical))
        .map_err(Write::Reread)?;
    let models = written.drawable.levels[LEVEL]
        .as_deref()
        .unwrap_or_default();
    for (chunk, t) in pairs {
        let g = models
            .get(t.at.model)
            .and_then(|m| m.geometries.get(t.at.geometry))
            .and_then(|g| g.as_ref().ok())
            .ok_or(Error::Lost("a written geometry"))?;
        let at =
            places(&sections.virtual_section, t.at).ok_or(Error::Lost("a written geometry"))?;
        let wide = g
            .channels
            .iter()
            .any(|c| c.index == JOINTS && (c.code, c.size) == TWO_BYTE);
        if wide {
            span(
                &mut sections.physical,
                Span {
                    at: at.index_data.0,
                    len: at.index_data.1,
                },
                "a written index buffer",
            )?[WIDE_JOINTS.0] |= WIDE_JOINTS.1;
        }
        let Some(c) = deform::channel(g) else {
            continue;
        };
        let records: Vec<u8> = (chunk.positions.iter().zip(&chunk.bones))
            .flat_map(|(p, b)| {
                samples
                    .record(*b, *p)
                    .unwrap_or_else(|| deform::own(OWNED | bone_lane(*b, rig), *p))
            })
            .collect();
        let start = at.vertex_data.0 + c.offset as usize;
        span(
            &mut sections.physical,
            Span {
                at: start,
                len: records.len(),
            },
            "a written deformation stream",
        )?
        .copy_from_slice(&records);
    }
    Ok(())
}

/// Lane 0's bone field for `bone`, below bit 15.
fn bone_lane(bone: usize, rig: &Rig) -> u16 {
    u16::try_from(bone)
        .ok()
        .filter(|b| *b < OWNED)
        .unwrap_or_else(|| u16::try_from(rig.chassis()).unwrap_or(0))
}

/// The edit that writes `chunk` over target `t`, a value for every channel it declares.
fn edit(chunk: &Chunk, t: &Target<'_>, rig: &Rig) -> GeometryEdit {
    let geometry = t.geometry;
    let n = chunk.positions.len();
    let tangents = chunk.tangents();
    let has = |index: u8| geometry.channels.iter().any(|c| c.index == index);
    let mut e = GeometryEdit {
        positions: chunk.positions.clone(),
        triangles: chunk.triangles.clone(),
        ..GeometryEdit::default()
    };
    if has(NORMALS) {
        e.normals.clone_from(&chunk.normals);
    }
    if !geometry.vertices.tangents.is_empty() {
        e.tangents.clone_from(&tangents);
    }
    for channel in &geometry.channels {
        let index = channel.index;
        let form = if (channel.code, channel.size) == SHORT_UV {
            UvForm::Short
        } else {
            UvForm::Float
        };
        if UVS.contains(&index) && (index != deform::CHANNEL || form == UvForm::Short) {
            let flat = DENSITIES.contains(&index) && flat(geometry, index);
            e.uvs.push((
                index,
                if flat {
                    vec![[0.0; 2]; n]
                } else {
                    uvs(&chunk.uvs, form)
                },
            ));
        }
        if COLOURS.contains(&index) {
            e.colours.push((index, vec![usual(geometry, index); n]));
        }
        if UV_TANGENTS.contains(&index) {
            e.uv_tangents.push((index, tangents.clone()));
        }
    }
    if has(WEIGHTS) {
        e.weights.push((WEIGHTS, vec![ALONE; n]));
    }
    if has(SECOND_WEIGHTS) {
        e.weights.push((SECOND_WEIGHTS, vec![[0.0; LANES]; n]));
    }
    let chassis = rig.index_of(t.palette, rig.chassis()).unwrap_or(0);
    let lane0 = chunk
        .bones
        .iter()
        .map(|b| [rig.index_of(t.palette, *b).unwrap_or(chassis), 0, 0, 0])
        .collect();
    e.joints.push((JOINTS, lane0));
    if has(SECOND_JOINTS) {
        e.joints.push((SECOND_JOINTS, vec![[0; LANES]; n]));
    }
    e
}

/// How a channel holds its texture coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UvForm {
    /// 16 bits each.
    Short,
    /// A float each.
    Float,
}

/// Texture coordinates for a channel; the 16-bit form shifted by whole tiles to centre them,
/// then clamped to what it holds.
fn uvs(from: &[[f32; 2]], form: UvForm) -> Vec<[f32; 2]> {
    if form == UvForm::Float || from.is_empty() {
        return from.to_vec();
    }
    #[expect(clippy::cast_precision_loss, reason = "a mean")]
    let count = from.len() as f32;
    let shift: [f32; 2] =
        std::array::from_fn(|k| (from.iter().map(|uv| uv[k]).sum::<f32>() / count).floor());
    from.iter()
        .map(|uv| {
            std::array::from_fn(|k| (uv[k] - shift[k]).clamp(-SHORT_UV_REACH, SHORT_UV_REACH))
        })
        .collect()
}

/// Whether `g`'s texture coordinate `index` covers no area as read, which `or-io` keeps by its
/// new values covering none.
fn flat(g: &Geometry, index: u8) -> bool {
    let held = g.positions.as_deref().unwrap_or_default();
    g.vertices
        .uvs
        .iter()
        .find(|(i, _)| *i == index)
        .is_some_and(|(_, was)| ratio(held, &g.triangles, was) == 0.0)
}

/// The colour most of `g`'s vertices hold in channel `index`.
fn usual(g: &Geometry, index: u8) -> [f32; 4] {
    let Some((_, list)) = g.vertices.colours.iter().find(|(i, _)| *i == index) else {
        return WHITE;
    };
    let mut counts: std::collections::BTreeMap<[u32; 4], usize> = std::collections::BTreeMap::new();
    for c in list {
        *counts.entry(c.map(f32::to_bits)).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map_or(WHITE, |(c, _)| c.map(f32::from_bits))
}

/// Donor geometry `at` drawn as nothing: every vertex moved to its first, else (where its vertex
/// buffer cannot be rewritten) its triangles replaced by one with no area.
fn hide(sections: &mut Rpf9Sections, at: GeometryAt, g: &Geometry) -> String {
    let name = format!("geometry {}/{}", at.model, at.geometry);
    let role = Rpf9Role::DrawableWithBound;
    let Err(moved) = replace_geometry(sections, role, None, at, &collapsed(g)) else {
        return format!("{name}: collapsed");
    };
    let mut trial = sections.clone();
    let edit = GeometryEdit {
        positions: g.positions.as_deref().unwrap_or_default().to_vec(),
        triangles: vec![[0; CORNERS]],
        ..GeometryEdit::default()
    };
    let done = unwords(&mut trial, at).and_then(|()| {
        replace_geometry(&mut trial, role, None, at, &edit)
            .map_err(|e| Error::from(Write::Geometry(e)))
    });
    match done {
        Ok(_) => {
            *sections = trial;
            format!("{name}: its triangles replaced by one with no area")
        }
        Err(e) => format!("{name}: kept as the donor's: {moved}; {e}"),
    }
}

/// `g` with every vertex at its first: drawn as nothing, its streams as read.
fn collapsed(g: &Geometry) -> GeometryEdit {
    let point = g
        .positions
        .as_ref()
        .ok()
        .and_then(|p| p.first().copied())
        .unwrap_or_default();
    GeometryEdit {
        positions: vec![point; g.vertex_count as usize],
        triangles: g.triangles.clone(),
        ..GeometryEdit::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_uvs_are_centred_by_whole_tiles() {
        let out = uvs(&[[10.25, -0.5], [11.75, 0.5]], UvForm::Short);
        assert_eq!(out, [[-0.75, -0.5], [0.75, 0.5]]);
        assert_eq!(uvs(&[[10.25, 0.0]], UvForm::Float), [[10.25, 0.0]]);
    }
}
