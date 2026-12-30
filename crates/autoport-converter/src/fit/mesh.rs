//! The source's parts as meshes a donor geometry can take: by shader, at most 65,536 vertices
//! each, every vertex with its donor bone, a normal and a texture-coordinate tangent.

use std::collections::BTreeMap;

use crate::read::skin::Rig;
use crate::read::source::Part;
use crate::vector::{Products, Vector};

/// The first cut tried.
///
/// A geometry's meshlet vertex lists hold u16 entries, and meshlets repeat the vertices they
/// share: half the range leaves them room (`or-io` refuses lists past 65,535 entries). A mesh
/// whose meshlets still pass it is cut smaller, down to [`MIN_VERTICES`].
pub const MAX_VERTICES: usize = 0x1_0000 / 2;
/// The smallest cut tried.
pub const MIN_VERTICES: usize = 0x1000;
const CORNERS: usize = 3;
/// Below this squared length a vector counts as none.
const TINY: f32 = 1e-12;
const AXES: usize = 3;

/// Vertices and triangles for one donor geometry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chunk {
    /// The source shader its parts draw with.
    pub shader: u16,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// Each vertex's donor bone.
    pub bones: Vec<usize>,
    pub triangles: Vec<[u32; 3]>,
    /// The source bones it holds, for the report.
    pub from: Vec<String>,
}

impl Chunk {
    /// The texture-coordinate 0 tangent of each vertex, `w` 1 where the cross product of normal
    /// and tangent runs along v.
    #[must_use]
    pub fn tangents(&self) -> Vec<[f32; 4]> {
        let count = self.positions.len();
        let mut along = vec![([0.0f32; AXES], [0.0f32; AXES]); count];
        for tri in &self.triangles {
            let corners = tri.map(|i| i as usize);
            let [first, second, third] = corners;
            let (e1, e2) = (
                self.positions[second].minus(self.positions[first]),
                self.positions[third].minus(self.positions[first]),
            );
            let (d1, d2) = (
                self.uvs[second].minus(self.uvs[first]),
                self.uvs[third].minus(self.uvs[first]),
            );
            let det = d1[0].mul_add(d2[1], -(d2[0] * d1[1]));
            if det.abs() < TINY {
                continue;
            }
            let inverse = det.recip();
            let du = std::array::from_fn(|k| e1[k].mul_add(d2[1], -(e2[k] * d1[1])) * inverse);
            let dv = std::array::from_fn(|k| e2[k].mul_add(d1[0], -(e1[k] * d2[0])) * inverse);
            for i in corners {
                along[i] = (along[i].0.plus(du), along[i].1.plus(dv));
            }
        }
        (self.normals.iter().zip(along))
            .map(|(&normal, (du, dv))| {
                let flat = du.minus(scale(normal, normal.dot(du)));
                let tangent = unit(flat).unwrap_or_else(|| perpendicular(normal));
                let sign = if normal.cross(tangent).dot(dv) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                [tangent[0], tangent[1], tangent[2], sign]
            })
            .collect()
    }
}

/// `parts` as chunks: grouped by shader in order of first use, each cut where it would pass `cap`
/// vertices ([`MAX_VERTICES`] first). A vertex without a normal takes its faces' mean.
#[must_use]
pub fn chunks(parts: &[Part], rig: &Rig, cap: usize) -> Vec<Chunk> {
    let mut shaders: Vec<u16> = Vec::new();
    for p in parts {
        if !shaders.contains(&p.shader) {
            shaders.push(p.shader);
        }
    }
    let mut out = Vec::new();
    for shader in shaders {
        let mut chunk = Chunk {
            shader,
            ..Chunk::default()
        };
        for part in parts.iter().filter(|p| p.shader == shader) {
            let bone = rig.follow(&part.bone);
            let mut placed: BTreeMap<u32, u32> = BTreeMap::new();
            for t in &part.triangles {
                if chunk.positions.len() + CORNERS > cap {
                    out.push(finished(std::mem::replace(
                        &mut chunk,
                        Chunk {
                            shader,
                            ..Chunk::default()
                        },
                    )));
                    placed.clear();
                }
                let tri = t.map(|i| {
                    *placed.entry(i).or_insert_with(|| {
                        let v = i as usize;
                        chunk.positions.push(part.positions[v]);
                        chunk
                            .normals
                            .push(part.normals.get(v).copied().unwrap_or_default());
                        chunk.uvs.push(part.uvs.get(v).copied().unwrap_or_default());
                        chunk.bones.push(bone);
                        u32::try_from(chunk.positions.len() - 1).unwrap_or(u32::MAX)
                    })
                });
                chunk.triangles.push(tri);
                if !chunk.from.contains(&part.bone) {
                    chunk.from.push(part.bone.clone());
                }
            }
        }
        if !chunk.triangles.is_empty() {
            out.push(finished(chunk));
        }
    }
    out
}

/// `parts` simplified for a far level of detail: the vertices of a part in one cube of side `cell`
/// merged into the first of them, and the triangles left with no area dropped.
#[must_use]
pub fn simplified(parts: &[Part], cell: f32) -> Vec<Part> {
    parts
        .iter()
        .map(|part| {
            let mut kept: BTreeMap<[i64; AXES], u32> = BTreeMap::new();
            let mut first: Vec<u32> = Vec::with_capacity(part.positions.len());
            let mut out = Part {
                positions: Vec::new(),
                normals: Vec::new(),
                uvs: Vec::new(),
                triangles: Vec::new(),
                ..part.clone()
            };
            for (v, p) in part.positions.iter().enumerate() {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "a car's cells are far within i64"
                )]
                let key = p.map(|x| (x / cell).floor() as i64);
                let at = *kept.entry(key).or_insert_with(|| {
                    out.positions.push(*p);
                    if let Some(n) = part.normals.get(v) {
                        out.normals.push(*n);
                    }
                    if let Some(uv) = part.uvs.get(v) {
                        out.uvs.push(*uv);
                    }
                    u32::try_from(out.positions.len() - 1).unwrap_or(u32::MAX)
                });
                first.push(at);
            }
            out.triangles = part
                .triangles
                .iter()
                .map(|t| t.map(|i| first.get(i as usize).copied().unwrap_or(0)))
                .filter(|[a, b, c]| a != b && b != c && a != c)
                .collect();
            out
        })
        .collect()
}

fn finished(mut chunk: Chunk) -> Chunk {
    let mut sums = vec![[0.0f32; AXES]; chunk.positions.len()];
    for t in &chunk.triangles {
        let [a, b, c] = t.map(|i| i as usize);
        let face = (chunk.positions[b].minus(chunk.positions[a]))
            .cross(chunk.positions[c].minus(chunk.positions[a]));
        for i in [a, b, c] {
            sums[i] = sums[i].plus(face);
        }
    }
    for (n, s) in chunk.normals.iter_mut().zip(sums) {
        *n = unit(*n).or_else(|| unit(s)).unwrap_or([0.0, 0.0, 1.0]);
    }
    chunk
}

fn scale(a: [f32; 3], s: f32) -> [f32; 3] {
    a.map(|x| x * s)
}

fn unit(a: [f32; 3]) -> Option<[f32; 3]> {
    let l = a.dot(a);
    (l > TINY).then(|| scale(a, l.sqrt().recip()))
}

/// Some unit vector at right angles to `n`.
fn perpendicular(n: [f32; 3]) -> [f32; 3] {
    let axis = if n[0].abs() < n[2].abs() {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    unit(n.cross(axis)).unwrap_or([1.0, 0.0, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(bone: &str, shader: u16) -> Part {
        Part {
            bone: bone.into(),
            shader,
            positions: vec![[0.0; 3], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            normals: Vec::new(),
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
        }
    }

    fn rig() -> Rig {
        Rig {
            names: vec!["chassis".into(), "door_dside_f".into()],
            hashes: vec![1, 2],
        }
    }

    #[test]
    fn groups_by_shader_and_fills_normals_and_tangents() {
        let parts = [
            quad("chassis", 0),
            quad("door_dside_f", 1),
            quad("bonnet", 0),
        ];
        let c = chunks(&parts, &rig(), MAX_VERTICES);
        assert_eq!(c.len(), 2);
        assert_eq!(
            (c[0].shader, c[0].positions.len(), c[0].triangles.len()),
            (0, 8, 4)
        );
        assert_eq!(c[0].bones, [0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(c[1].bones, [1, 1, 1, 1]);
        assert_eq!(c[0].normals[0], [0.0, 0.0, 1.0]);
        assert_eq!(c[0].tangents()[0], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(c[0].from, ["chassis", "bonnet"]);
    }

    #[test]
    fn cuts_at_the_vertex_limit() {
        let mut big = quad("chassis", 0);
        big.positions = vec![[0.0; 3]; MAX_VERTICES + 3];
        big.uvs = vec![[0.0; 2]; MAX_VERTICES + 3];
        let max = u32::try_from(MAX_VERTICES).unwrap();
        big.triangles = (0..=max / 3)
            .map(|k| [3 * k, 3 * k + 1, 3 * k + 2])
            .collect();
        let c = chunks(std::slice::from_ref(&big), &rig(), MAX_VERTICES);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|c| c.positions.len() <= MAX_VERTICES));
        assert_eq!(
            c.iter().map(|c| c.positions.len()).sum::<usize>(),
            3 * (MAX_VERTICES / 3 + 1)
        );
        let smaller = chunks(&[big], &rig(), MAX_VERTICES / 2);
        assert_eq!(smaller.len(), 3);
        assert!(
            smaller
                .iter()
                .all(|c| c.positions.len() <= MAX_VERTICES / 2)
        );
    }

    #[test]
    fn simplifying_merges_close_vertices() {
        let part = Part {
            bone: "chassis".to_owned(),
            positions: vec![
                [0.0; AXES],
                [0.001, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3], [1, 2, 3]],
            ..Part::default()
        };
        let out = simplified(&[part], 0.01);
        assert_eq!(out[0].positions.len(), 3);
        assert_eq!(out[0].triangles, vec![[0, 1, 2], [0, 1, 2]]);
    }
}
