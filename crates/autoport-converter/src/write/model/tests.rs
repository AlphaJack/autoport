//! What the write of a converted model decides before `or-io` writes it, on made-up donor
//! geometries: which geometries take meshes, the edit of each, how the source is cut to the room,
//! and the report.

use std::cell::RefCell;

use or_io::gta6::headerless::{Channel, HeaderlessError, Vertices};
use or_io::string_hash_str;

use super::*;
use crate::fit::material::{GLASS_FAMILY, OPAQUE_FAMILY};
use crate::read::source::Material;

#[test]
fn short_uvs_are_centred_by_whole_tiles() {
    let out = uvs(&[[10.25, -0.5], [11.75, 0.5]], UvForm::Short);
    assert_eq!(out, [[-0.75, -0.5], [0.75, 0.5]]);
    assert_eq!(uvs(&[[10.25, 0.0]], UvForm::Float), [[10.25, 0.0]]);
    // far from their mean, clamped to what the form holds
    let out = uvs(&[[0.0, 0.0], [100.0, 0.0]], UvForm::Short);
    assert_eq!(out, [[-SHORT_UV_REACH, 0.0], [SHORT_UV_REACH, 0.0]]);
}

/// A channel `index` of DXGI form `code` and `size` bytes.
const fn channel(index: u8, code: u8, size: u8) -> Channel {
    Channel {
        index,
        offset: 0,
        size,
        code,
    }
}

/// A geometry of shader `shader` with `channels` and `vertices` vertices, its positions read.
fn geometry(shader: u16, vertices: u32, channels: Vec<Channel>) -> Geometry {
    Geometry {
        shader,
        vertex_count: vertices,
        channels,
        triangles: vec![[0, 1, 2]],
        positions: Ok(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]),
        vertices: Vertices::default(),
        vertex_data: Vec::new(),
        index_data: Vec::new(),
    }
}

/// A read that failed, for positions and geometries that do not read.
const fn unread() -> HeaderlessError {
    HeaderlessError::Null {
        what: "made up",
        at: 0,
    }
}

/// A shader of family `name_hash`.
fn shader(name_hash: u32) -> Shader {
    Shader {
        name_hash,
        texture_keys: Vec::new(),
        parameters: Vec::new(),
    }
}

/// Two models: the first's geometries with byte and 16-bit blend indices (open), the fixed
/// 16-byte form, none, unread positions (closed) and one that does not read; the second's palette
/// unread, so its geometry closed.
fn donor() -> Vec<Model> {
    let joints = |code, size| vec![channel(JOINTS, code, size)];
    let mut unpositioned = geometry(0, 7, joints(BYTE_CODES[0], 4));
    unpositioned.positions = Err(unread());
    vec![
        Model {
            geometries: vec![
                Ok(geometry(1, 10, joints(BYTE_CODES[0], 4))),
                Ok(geometry(0, 50, joints(TWO_BYTE.0, 8))),
                Ok(geometry(0, 30, joints(FIXED.0, FIXED.1))),
                Ok(geometry(0, 5, Vec::new())),
                Ok(unpositioned),
                Err(unread()),
            ],
            palette: Ok(Palette::Own),
            matrix_index: 0,
            render_mask: 1,
        },
        Model {
            geometries: vec![Ok(geometry(0, 20, joints(BYTE_CODES[1], 4)))],
            palette: Err(unread()),
            matrix_index: 0,
            render_mask: 1,
        },
    ]
}

const fn at(model: usize, geometry: usize) -> GeometryAt {
    GeometryAt {
        level: LEVEL,
        model,
        geometry,
    }
}

/// Geometries whose blend indices can take new vertices are targets, largest first, each
/// reaching as far as its form holds and of its shader's family; the rest are closed. The
/// donor's weight counts every geometry read.
#[test]
fn targets_are_the_geometries_whose_blend_indices_take_new_vertices() {
    let models = donor();
    let shaders = [shader(OPAQUE_FAMILY), shader(GLASS_FAMILY)];
    let (open, closed) = targets(&models, &shaders);
    let open: Vec<_> = open.iter().map(|t| (t.at, t.reach, t.family)).collect();
    assert_eq!(
        open,
        [
            (at(0, 1), u16::MAX, OPAQUE_FAMILY),
            (at(0, 0), u16::from(u8::MAX), GLASS_FAMILY)
        ]
    );
    let closed: Vec<_> = closed.iter().map(|(a, _)| *a).collect();
    assert_eq!(closed, [at(0, 2), at(0, 3), at(0, 4), at(1, 0)]);
    assert_eq!(weight(&models), 10 + 50 + 30 + 5 + 7 + 20);
}

/// A rig of the chassis and a door.
fn rig() -> Rig {
    Rig {
        names: vec!["chassis".into(), "door".into()],
        hashes: vec![0xc4a5, 0xd002],
    }
}

/// A triangle of three vertices: the chassis's, the door's and one of a bone the rig lacks.
fn triangle() -> Chunk {
    Chunk {
        shader: 0,
        positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        normals: vec![[0.0, 0.0, 1.0]; 3],
        uvs: vec![[10.0, 0.0], [11.0, 0.0], [10.0, 1.0]],
        bones: vec![0, 1, 5],
        triangles: vec![[0, 1, 2]],
        from: vec!["chassis".into(), "door".into()],
    }
}

/// The edit of a mesh over a geometry gives a value for every channel it declares: normals and
/// tangents, texture coordinates in the form each holds (a density with no area kept flat, the
/// deformation channel in its float form left to `or-io`), the usual colour, a whole weight on
/// lane 0, and each vertex's bone through the palette (the chassis for one it lacks).
#[test]
fn an_edit_fills_every_channel_the_geometry_declares() {
    let mut g = geometry(
        0,
        3,
        vec![
            channel(NORMALS, 0, 4),
            channel(28, 0, 8),
            channel(29, SHORT_UV.0, SHORT_UV.1),
            channel(30, 0, 8),
            channel(deform::CHANNEL, 0, 8),
            channel(24, 0, 4),
            channel(9, 0, 8),
            channel(WEIGHTS, 0, 4),
            channel(SECOND_WEIGHTS, 0, 4),
            channel(JOINTS, BYTE_CODES[0], 4),
            channel(SECOND_JOINTS, BYTE_CODES[0], 4),
        ],
    );
    g.vertices.tangents = vec![[1.0, 0.0, 0.0, 1.0]; 3];
    g.vertices.uvs = vec![
        (28, vec![[0.5, 0.5]; 3]),
        (30, vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
    ];
    let red = [1.0, 0.0, 0.0, 1.0];
    g.vertices.colours = vec![(24, vec![red, WHITE, red])];
    let rig = rig();
    let palette = Palette::Hashes(vec![rig.hashes[1], rig.hashes[0]]);
    let t = Target {
        at: at(0, 0),
        geometry: &g,
        palette: &palette,
        reach: u16::from(u8::MAX),
        family: OPAQUE_FAMILY,
    };
    let chunk = triangle();
    let e = edit(&chunk, &t, &rig);
    assert_eq!(e.positions, chunk.positions);
    assert_eq!(e.normals, chunk.normals);
    assert_eq!(e.tangents.len(), 3);
    let written: Vec<(u8, &[[f32; 2]])> = e.uvs.iter().map(|(i, v)| (*i, v.as_slice())).collect();
    assert_eq!(
        written,
        [
            (28, &[[0.0, 0.0]; 3][..]),
            (29, &[[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]][..]),
            (30, &chunk.uvs[..]),
        ]
    );
    assert_eq!(e.colours, [(24, vec![red; 3])]);
    assert_eq!(e.uv_tangents.len(), 1);
    assert_eq!(
        e.weights,
        [
            (WEIGHTS, vec![ALONE; 3]),
            (SECOND_WEIGHTS, vec![[0.0; 4]; 3])
        ]
    );
    assert_eq!(
        e.joints,
        [
            (JOINTS, vec![[1, 0, 0, 0], [0, 0, 0, 0], [1, 0, 0, 0]]),
            (SECOND_JOINTS, vec![[0; 4]; 3])
        ]
    );
}

/// A geometry left over is drawn as nothing: every vertex at its first, or at the origin where
/// its positions do not read. The colour most vertices hold is the usual one; white with none.
#[test]
fn a_geometry_left_over_collapses_to_its_first_vertex() {
    let mut g = geometry(0, 4, Vec::new());
    let e = collapsed(&g);
    assert_eq!(e.positions, [[0.0; 3]; 4]);
    assert_eq!(e.triangles, g.triangles);
    g.positions = Ok(vec![[1.0, 2.0, 3.0]]);
    assert_eq!(collapsed(&g).positions, [[1.0, 2.0, 3.0]; 4]);
    g.positions = Err(unread());
    assert_eq!(collapsed(&g).positions, [[0.0; 3]; 4]);
    assert_eq!(usual(&g, 24), WHITE);
}

/// A meshlet list's words without per-meshlet words: the header, four a meshlet (its count in
/// the low half of the first word), one a triangle and the 16-bit vertex list, padded to four;
/// a header cut short has none.
#[test]
fn meshlet_lists_are_counted_without_per_meshlet_words() {
    let header =
        |words: [u32; 3]| -> Vec<u8> { words.iter().flat_map(|w| w.to_le_bytes()).collect() };
    assert_eq!(
        without_meshlet_words(&header([0xabcd_0002, 5, 7])),
        Some(20)
    );
    assert_eq!(without_meshlet_words(&header([2, 5, 9])), Some(24));
    assert_eq!(without_meshlet_words(&[0; 8]), None);
}

/// A bone below the reference flag is its own lane 0 value; past it, the chassis's.
#[test]
fn a_bone_past_lane_0_s_field_is_the_chassis() {
    let rig = Rig {
        names: vec!["root".into(), "body".into(), "chassis".into()],
        hashes: vec![1, 2, 3],
    };
    assert_eq!(bone_lane(1, &rig), 1);
    assert_eq!(bone_lane(usize::from(OWNED), &rig), 2);
}

/// A source of three shaders: glass, opaque and glass again, each drawing a part.
fn source() -> Source {
    let glass = string_hash_str("vehicle_vehglass");
    let part = |shader: u16, x: f32| Part {
        bone: "chassis".into(),
        shader,
        positions: vec![[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
        normals: Vec::new(),
        uvs: Vec::new(),
        triangles: vec![[0, 1, 2]],
    };
    Source {
        parts: vec![part(0, 0.0), part(1, 2.0), part(2, 4.0)],
        materials: vec![
            Material {
                effect: glass,
                textures: Vec::new(),
            },
            Material::default(),
            Material {
                effect: glass,
                textures: Vec::new(),
            },
        ],
        ..Source::default()
    }
}

/// Each source shader maps to its family (opaque for a shader it lacks), and parts merge to the
/// first shader of theirs.
#[test]
fn parts_merge_to_the_first_shader_of_their_family() {
    let s = source();
    assert_eq!(family_of(&s, 0), GLASS_FAMILY);
    assert_eq!(family_of(&s, 1), OPAQUE_FAMILY);
    assert_eq!(family_of(&s, 9), OPAQUE_FAMILY);
    let shaders: Vec<u16> = by_family(&s).iter().map(|p| p.shader).collect();
    assert_eq!(shaders, [0, 1, 0]);
}

/// The source cut to the room: a mesh a shader while they fit, a mesh a family when they do
/// not, and simplified on a coarser grid each time while past the vertex budget.
#[test]
fn the_source_is_cut_to_the_room_and_the_budget() {
    let s = source();
    let rig = rig();
    let said = RefCell::new(Vec::new());
    let progress = |l: &str| said.borrow_mut().push(l.to_owned());
    assert_eq!(
        pieces_for(&s, &rig, (3, 100, MAX_VERTICES), &progress).len(),
        3
    );
    let two = pieces_for(&s, &rig, (2, 100, MAX_VERTICES), &progress);
    assert_eq!(two.iter().map(|c| c.shader).collect::<Vec<_>>(), [0, 1]);
    assert_eq!(said.borrow().len(), 0);
    let small = pieces_for(&s, &rig, (2, 3, MAX_VERTICES), &progress);
    assert!(small.len() <= 2);
    let said = said.into_inner();
    assert!(
        said.first().is_some_and(|l| l.starts_with(
            "2 meshes of 9 vertices for 2 geometries and 3 vertices: merging vertices 5 mm apart"
        )),
        "{said:?}"
    );
}

/// A refusal for a mesh's meshlets passing 16 bits is the mesh's size, any other the geometry's;
/// the report says each refusal and what went where.
#[test]
fn refusals_and_placed_meshes_are_reported() {
    let refused = |e: GeometryWriteError| MeshRefused {
        model: 0,
        geometry: 2,
        vertices: 3,
        why: Arc::new(GeometryReplaceError::Write(e)),
    };
    let big = refused(GeometryWriteError::Refused(
        "too many meshlets: past 65,535",
    ));
    let other = refused(GeometryWriteError::Refused("no meshlet list"));
    let channel = refused(GeometryWriteError::Channel {
        channel: JOINTS,
        why: "past the form",
    });
    assert!(past_u16(&big));
    assert!(!past_u16(&other));
    assert!(!past_u16(&channel));
    let g = geometry(0, 3, Vec::new());
    let palette = Palette::Own;
    let t = Target {
        at: at(0, 1),
        geometry: &g,
        palette: &palette,
        reach: u16::MAX,
        family: OPAQUE_FAMILY,
    };
    let chunk = triangle();
    let report = placed(std::slice::from_ref(&other), &[(&chunk, t)]);
    assert_eq!(
        report,
        [
            other.to_string(),
            "geometry 0/1: 3 vertices, 1 triangles from chassis, door".to_owned()
        ]
    );
}

/// With no mesh to write every geometry is left over; a mesh whose bones pass every target's
/// blend indices finds no room.
#[test]
fn a_mesh_past_every_target_s_blend_indices_finds_no_room() {
    let models = donor();
    let shaders = [shader(OPAQUE_FAMILY), shader(GLASS_FAMILY)];
    let mut sections = Rpf9Sections {
        form: Rpf9Form::BlockMapped,
        virtual_section: Vec::new(),
        physical: Vec::new(),
    };
    let rig = rig();
    let want = |_: &Chunk| OPAQUE_FAMILY;
    let quiet = |_: &str| {};
    let (pairs, rest, refused) = assign(
        &[],
        targets(&models, &shaders),
        &mut sections,
        &rig,
        &want,
        &quiet,
    )
    .unwrap();
    assert_eq!((pairs.len(), rest.len(), refused.len()), (0, 6, 0));
    let mut far = triangle();
    far.bones = vec![0, 0, 0x1_0000];
    let e = assign(
        std::slice::from_ref(&far),
        targets(&models, &shaders),
        &mut sections,
        &rig,
        &want,
        &quiet,
    )
    .err();
    assert!(
        matches!(e, Some(Error::NoRoom { meshes: 1, geometries: 2, ref refused }) if refused.is_empty()),
        "{e:?}"
    );
}
