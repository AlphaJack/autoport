//! A stock VI car (`.zft`, loose) as the geometries each bone moves, at each level of detail.

use or_io::gta6::headerless::{Model, SkeletonOwner, read_drawable_with_bound, read_skeleton_of};

use crate::Error;
use crate::read::skin::Rig;
use crate::rsc8::Loose;
use crate::vector::origin;

/// One geometry of the donor, where `or-io`'s writers find it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    /// Level of detail (0 is the highest), model and geometry index.
    pub level: usize,
    pub model: usize,
    pub geometry: usize,
    /// The bone it moves with.
    pub bone: String,
    /// An index into the donor's shaders.
    pub shader: u16,
    pub vertices: u32,
    pub triangles: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Donor {
    pub name: String,
    pub bones: Vec<String>,
    /// Each bone's bind position; `None` where its inverse bind is singular.
    pub places: Vec<Option<[f32; 3]>>,
    /// The fragment's collision box (min, max).
    pub bound: Option<([f32; 3], [f32; 3])>,
    pub slots: Vec<Slot>,
    pub shaders: usize,
}

/// Reads a loose VI fragment.
///
/// # Errors
/// Not a loose resource, or not a fragment `or-io` reads.
pub fn read(bytes: &[u8]) -> Result<(Loose, Donor), Error> {
    let loose = Loose::read(bytes)?;
    let v = &loose.virtual_section;
    let f = read_drawable_with_bound(v, Some(&loose.physical)).map_err(Error::Donor)?;
    let skeleton = read_skeleton_of(v, SkeletonOwner::Fragment).map_err(Error::Donor)?;
    let all = skeleton.map_or_else(Vec::new, |s| s.bones);
    let bones: Vec<String> = all.iter().map(|b| b.name.clone()).collect();
    let rig = Rig {
        names: bones.iter().map(|b| b.to_ascii_lowercase()).collect(),
        hashes: all.iter().map(|b| b.hash).collect(),
    };
    let mut slots = Vec::new();
    for (level, models) in f.drawable.levels.iter().enumerate() {
        for (m, model) in models.iter().flatten().enumerate() {
            for (g, geometry) in model.geometries.iter().enumerate() {
                let Ok(geometry) = geometry else { continue };
                let bone = bone_of(model, &geometry.vertices.joints, &rig)
                    .and_then(|b| bones.get(b).cloned())
                    .unwrap_or_default();
                slots.push(Slot {
                    level,
                    model: m,
                    geometry: g,
                    bone,
                    shader: geometry.shader,
                    vertices: geometry.vertex_count,
                    triangles: geometry.triangles.len(),
                });
            }
        }
    }
    let donor = Donor {
        name: f.name,
        places: all.iter().map(|b| origin(b.inverse_bind)).collect(),
        bound: f.bound.as_ref().map(|b| (b.box_min, b.box_max)),
        bones,
        slots,
        shaders: f.drawable.shaders.len(),
    };
    Ok((loose, donor))
}

/// The bone most of a geometry's vertices follow (blend index lane 0 through the model's
/// palette), else the model's own bone.
fn bone_of(model: &Model, joints: &[(u8, Vec<[u16; 4]>)], rig: &Rig) -> Option<usize> {
    let lane0 = joints.first().map_or(&[][..], |(_, j)| j.as_slice());
    let mut counts: std::collections::BTreeMap<u16, usize> = std::collections::BTreeMap::new();
    for j in lane0 {
        *counts.entry(j[0]).or_default() += 1;
    }
    let Some((&index, _)) = counts.iter().max_by_key(|(_, n)| **n) else {
        return Some(usize::from(model.matrix_index));
    };
    rig.of_index(model.palette.as_ref().ok()?, index)
}
