//! A V car model (`.yft`, Legacy or Enhanced) as parts: the triangles each bone moves, with
//! the shader each draws with, at one level of detail.

use or_io::Asset;
use or_io::codec::mesh::{GrcFvfChannel, Mesh, VertexReader};
use or_io::gta5::{DrawableTarget, RmcDrawable};

use crate::Error;
use crate::vector::origin;

const CORNERS: usize = 3;

/// The triangles one bone moves, drawn with one shader.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    /// The bone's name (`chassis`, `wheel_lf`, `door_dside_f`, ...).
    pub bone: String,
    /// An index into the model's shaders.
    pub shader: u16,
    pub positions: Vec<[f32; 3]>,
    /// Empty when the source has none.
    pub normals: Vec<[f32; 3]>,
    /// Texture coordinate 0; empty when the source has none.
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
}

/// A V shader: its effect's name hash and the texture names its slots bind, in slot order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Material {
    pub effect: u32,
    pub textures: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Source {
    /// The level of detail read (0: the highest).
    pub detail: usize,
    pub bones: Vec<String>,
    /// Each bone's bind position, from its inverse bind; `None` where that is singular.
    pub places: Vec<Option<[f32; 3]>>,
    pub parts: Vec<Part>,
    /// Its shaders, by the index a part's `shader` names.
    pub materials: Vec<Material>,
}

/// Reads a V `.yft` or `.ydr` at its `detail`th level of detail with models (0: the highest), or
/// its lowest when it has fewer.
///
/// # Errors
/// Not a model `or-io` reads, or one with no level of detail.
pub fn read(bytes: &[u8], detail: usize) -> Result<Source, Error> {
    match or_io::from_bytes(bytes).map_err(Error::Source)? {
        Asset::Fragment(f) => from_drawable(
            &f.common_drawable
                .as_ref()
                .ok_or(Error::NotAModel("fragment without a drawable"))?
                .base,
            detail,
        ),
        Asset::FragmentGen9(f) => from_drawable(
            &f.common_drawable
                .as_ref()
                .ok_or(Error::NotAModel("fragment without a drawable"))?
                .base,
            detail,
        ),
        Asset::Drawable(d) => from_drawable(&d.base, detail),
        Asset::DrawableGen9(d) => from_drawable(&d.base, detail),
        _ => Err(Error::NotAModel("file of another kind")),
    }
}

fn from_drawable<T: DrawableTarget>(d: &RmcDrawable<T>, detail: usize) -> Result<Source, Error> {
    let places: Vec<Option<[f32; 3]>> = d.skeleton.as_ref().map_or_else(Vec::new, |s| {
        s.inverse_transforms
            .iter()
            .map(|m| origin([&m.col0, &m.col1, &m.col2, &m.col3].map(|c| [c.x, c.y, c.z])))
            .collect()
    });
    let bones: Vec<String> = d.skeleton.as_ref().map_or_else(Vec::new, |s| {
        s.bones.iter().map(|b| b.name.clone()).collect()
    });
    let (detail, lod) = d
        .lod_group
        .lods
        .iter()
        .filter(|l| !l.models.is_empty())
        .take(detail + 1)
        .enumerate()
        .last()
        .ok_or(Error::NotAModel("drawable without a level of detail"))?;
    let mut parts: Vec<Part> = Vec::new();
    for model in &lod.models {
        for (g, geometry) in model.geometries.iter().enumerate() {
            let shader = model.shader_indices.get(g).copied().unwrap_or(0);
            let reader = VertexReader::new(&*geometry.vertex_buffer);
            let bound = bone_of_vertices(
                reader.as_ref(),
                &geometry.matrix_palette,
                model.matrix_index,
            );
            let mesh = Mesh::decode(reader, T::indices(&geometry.index_buffer));
            split(&mut parts, &mesh, &bound, &bones, shader);
        }
    }
    let materials = d.shader_group.as_deref().map_or_else(Vec::new, |group| {
        group
            .shaders
            .iter()
            .map(|shader| Material {
                effect: T::effect_hash(shader),
                textures: T::bound_names(shader, group)
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
            })
            .collect()
    });
    Ok(Source {
        detail,
        bones,
        places,
        parts,
        materials,
    })
}

/// Each vertex's bone: the blend index at its heaviest weight, through the geometry's palette,
/// else the model's bone (a rigid model). V stores both in a swizzled byte order (the one
/// index of a rigid vertex is byte 2), which reading them at the same lane makes moot.
fn bone_of_vertices(
    reader: Option<&VertexReader<'_>>,
    palette: &[u16],
    model_bone: u8,
) -> Vec<u16> {
    let Some(r) = reader else { return Vec::new() };
    (0..r.count())
        .map(|v| {
            let lane = r.get(GrcFvfChannel::Weight, v).map_or(0, |w| heaviest(&w));
            r.raw(GrcFvfChannel::Binding, v)
                .and_then(|b| b.get(lane))
                .and_then(|&i| palette.get(usize::from(i)).copied())
                .unwrap_or_else(|| u16::from(model_bone))
        })
        .collect()
}

/// The lane of the largest weight; the first of equals.
fn heaviest(weights: &[f32; 4]) -> usize {
    let mut best = 0;
    for (k, w) in weights.iter().enumerate() {
        if *w > weights[best] {
            best = k;
        }
    }
    best
}

/// Adds `mesh`'s triangles to the part of their first vertex's bone and `shader`, its vertices
/// renumbered.
fn split(parts: &mut Vec<Part>, mesh: &Mesh, bound: &[u16], bones: &[String], shader: u16) {
    let mut placed: std::collections::BTreeMap<(usize, u32), u32> =
        std::collections::BTreeMap::new();
    for t in mesh.indices.as_chunks::<CORNERS>().0 {
        let first = usize::try_from(t[0]).unwrap_or(usize::MAX);
        let bone = bound.get(first).map_or_else(
            || "chassis".to_owned(),
            |&b| {
                bones
                    .get(usize::from(b))
                    .cloned()
                    .unwrap_or_else(|| format!("bone{b}"))
            },
        );
        let at = parts
            .iter()
            .position(|p| p.bone == bone && p.shader == shader)
            .unwrap_or_else(|| {
                parts.push(Part {
                    bone,
                    shader,
                    ..Part::default()
                });
                parts.len() - 1
            });
        let part = &mut parts[at];
        let mut tri = [0u32; CORNERS];
        for (k, &i) in t.iter().enumerate() {
            let Ok(v) = usize::try_from(i) else { return };
            let Some(&pos) = mesh.positions.get(v) else {
                return;
            };
            tri[k] = *placed.entry((at, i)).or_insert_with(|| {
                part.positions.push(pos);
                if let Some(&n) = mesh.normals.get(v) {
                    part.normals.push(n);
                }
                if let Some(&uv) = mesh.uvs.get(v) {
                    part.uvs.push(uv);
                }
                u32::try_from(part.positions.len() - 1).unwrap_or(u32::MAX)
            });
        }
        part.triangles.push(tri);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_triangles_by_bone_and_shader() {
        let mesh = Mesh {
            positions: vec![
                [0.0; 3],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [5.0, 0.0, 0.0],
                [6.0, 0.0, 0.0],
                [5.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 6],
            uvs: vec![[0.5; 2]; 6],
            indices: vec![0, 1, 2, 3, 4, 5, 2, 1, 0],
        };
        let bones = vec!["chassis".to_owned(), "wheel_lf".to_owned()];
        let mut parts = Vec::new();
        split(&mut parts, &mesh, &[0, 0, 0, 1, 1, 1], &bones, 2);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].bone, "chassis");
        assert_eq!(parts[0].triangles, [[0, 1, 2], [2, 1, 0]]);
        assert_eq!(parts[0].positions.len(), 3);
        assert_eq!(parts[1].bone, "wheel_lf");
        assert_eq!(
            parts[1].positions,
            [[5.0, 0.0, 0.0], [6.0, 0.0, 0.0], [5.0, 1.0, 0.0]]
        );
        assert_eq!((parts[1].shader, parts[1].uvs.len()), (2, 3));
    }

    #[test]
    fn the_heaviest_lane_is_read() {
        assert_eq!(heaviest(&[0.0, 0.0, 1.0, 0.0]), 2);
        assert_eq!(heaviest(&[0.5, 0.5, 0.0, 0.0]), 0);
    }

    #[test]
    fn refuses_what_is_no_model() {
        assert!(read(b"not a resource", 0).is_err());
    }
}
