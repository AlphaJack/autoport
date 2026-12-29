//! The donor's seats and steering wheel moved to where the V car has them, as Vehicle Forge moves
//! them (`compiler/occupant_fit.py`, `steering_geometry.py`).
//!
//! A bone's local translation takes the move, its inverse bind and those of the bones under it
//! follow, and each collision child on them is placed again from the bones, so the composite still
//! holds to them (which Vehicle Forge's output does not). The move is kept only where the fragment
//! reads back.

use or_io::container::rpf::Rpf9Sections;
use or_io::gta6::headerless::{
    Bone, DrawableWithBound, HeaderlessError, Skeleton, SkeletonOwner, place_fragment_child,
    read_drawable_with_bound, read_skeleton_of, rebind_under, write_fragment_level, write_skeleton,
};

use crate::Error;
use crate::read::layout::pointee;
use crate::read::source::Source;

const AXES: usize = 3;
/// A rotation's quaternion lanes.
const LANES: usize = 4;
/// The root's pointer to the children's records, a record's bytes, and its own translation's
/// offset after the rotation at 0.
const CHILDREN: usize = 0x28;
const CHILD: usize = 0x50;
const TRANSLATION: usize = 0x10;
const FLOAT: usize = 4;
/// A move under a millimetre is none; one over this many metres is taken as a mismatch.
const STILL: f32 = 1e-3;
const FAR: f32 = 1.0;

/// Each VI bone (by its names in the donors seen) and the V bone it goes to.
const PAIRS: [(&[&str], &str); 3] = [
    (&["steeringwheel"], "steeringwheel"),
    (&["seat_dside_f", "seat_base_lf"], "seat_dside_f"),
    (&["seat_pside_f", "seat_base_rf"], "seat_pside_f"),
];

/// Where a bone lies in the drawable's frame, from its inverse bind.
fn place(b: &Bone) -> Option<[f32; AXES]> {
    crate::vector::origin(b.inverse_bind)
}

/// `d`, a move in the drawable's frame, in the frame of `parent`: its inverse bind's rotation.
fn local(parent: Option<&Bone>, d: [f32; AXES]) -> [f32; AXES] {
    let Some(p) = parent else { return d };
    let c = p.inverse_bind;
    std::array::from_fn(|k| c[0][k].mul_add(d[0], c[1][k].mul_add(d[1], c[2][k] * d[2])))
}

/// The moves to make: each donor bone's index and its move in the drawable's frame.
fn moves(bones: &[Bone], source: &Source) -> (Vec<(usize, [f32; AXES])>, Vec<String>) {
    let (mut out, mut report) = (Vec::new(), Vec::new());
    for (names, from) in PAIRS {
        // the first name of the list the donor has: the V name itself where it has it
        let Some(i) = names
            .iter()
            .find_map(|n| bones.iter().position(|b| b.name.eq_ignore_ascii_case(n)))
        else {
            continue;
        };
        let wanted = (source.bones.iter())
            .position(|b| b.eq_ignore_ascii_case(from))
            .and_then(|s| source.places.get(s).copied().flatten());
        let (Some(to), Some(at)) = (wanted, place(&bones[i])) else {
            continue;
        };
        let d: [f32; AXES] = std::array::from_fn(|k| to[k] - at[k]);
        let length = d.iter().map(|x| x * x).sum::<f32>().sqrt();
        if length < STILL {
            continue;
        }
        if length > FAR {
            report.push(format!(
                "{} kept: the V {from} lies {length:.2} m from it",
                bones[i].name
            ));
            continue;
        }
        out.push((i, d));
    }
    (out, report)
}

/// A collision child on a moved bone: its own rotation and translation, and the translation that
/// places it under the old bones where the new bones place it with its own.
struct Carried {
    child: usize,
    rotation: [f32; LANES],
    own: [f32; AXES],
    shifted: [f32; AXES],
}

/// The collision `children` carried with their bones to `new`, and the skeleton written, over `v`.
///
/// `or-io` moves a child only by its own transform, and reads each body before writing it, so the
/// composite moves first under the old bones by the shifted own transforms; then the bones move
/// and the own transforms are set back in the children's records.
fn carry(
    v: &mut [u8],
    physical: &[u8],
    level: &mut DrawableWithBound,
    new: &Skeleton,
    children: &[Carried],
) -> Result<(), HeaderlessError> {
    let old = read_skeleton_of(v, SkeletonOwner::Fragment)?
        .ok_or(HeaderlessError::NotInPlace("the skeleton"))?;
    for c in children {
        place_fragment_child(level, &old.bones, c.child, c.rotation, c.shifted)?;
    }
    write_fragment_level(v, physical, level)?;
    write_skeleton(v, SkeletonOwner::Fragment, new)?;
    let records =
        pointee(v, CHILDREN).ok_or(HeaderlessError::NotInPlace("the children's records"))?;
    for c in children {
        let at = records + CHILD * c.child;
        for (k, x) in c.own.iter().enumerate() {
            put(v, at + TRANSLATION + FLOAT * k, *x)?;
        }
    }
    read_drawable_with_bound(v, Some(physical)).map(|_| ())
}

fn put(v: &mut [u8], at: usize, x: f32) -> Result<(), HeaderlessError> {
    v.get_mut(at..at + FLOAT)
        .ok_or(HeaderlessError::NotInPlace("a child's record"))?
        .copy_from_slice(&x.to_le_bytes());
    Ok(())
}

/// The seats and steering wheel of the fragment `sections` holds moved to the V car's; lines
/// saying what was done.
///
/// # Errors
/// The fragment or its skeleton does not read.
pub fn seat(sections: &mut Rpf9Sections, source: &Source) -> Result<Vec<String>, Error> {
    let donor = Error::Donor;
    let v = &sections.virtual_section;
    let mut level = read_drawable_with_bound(v, Some(&sections.physical)).map_err(donor)?;
    let Some(mut skeleton) = read_skeleton_of(v, SkeletonOwner::Fragment).map_err(donor)? else {
        return Ok(Vec::new());
    };
    let (todo, mut report) = moves(&skeleton.bones, source);
    if todo.is_empty() {
        return Ok(report);
    }
    let old = skeleton.bones.clone();
    // each bone's shift in the drawable's frame, the moved bones' passed down to the bones under them
    let mut shift: Vec<Option<[f32; AXES]>> = vec![None; skeleton.bones.len()];
    for &(i, d) in &todo {
        let parent = skeleton.bones[i].parent.map(usize::from);
        let step = local(parent.and_then(|p| skeleton.bones.get(p)), d);
        let b = &mut skeleton.bones[i];
        b.translation = std::array::from_fn(|k| b.translation[k] + step[k]);
        rebind_under(&mut skeleton, i).map_err(donor)?;
        shift[i] = Some(d);
    }
    for i in 0..shift.len() {
        if shift[i].is_none() {
            shift[i] = skeleton.bones[i].parent.and_then(|p| shift[usize::from(p)]);
        }
    }
    // a child keeps its own transform on its moved bone; under the old bones it takes the shift
    let children: Vec<Carried> = (level.fragment.children.iter())
        .enumerate()
        .filter_map(|(n, c)| {
            let bone = usize::from(level.fragment.groups.get(usize::from(c.group))?.bone);
            let d = (*shift.get(bone)?)?;
            let step = local(old.get(bone), d);
            Some(Carried {
                child: n,
                rotation: c.rotation,
                own: c.translation,
                shifted: std::array::from_fn(|k| c.translation[k] + step[k]),
            })
        })
        .collect();
    let mut trial = sections.virtual_section.clone();
    let written = carry(
        &mut trial,
        &sections.physical,
        &mut level,
        &skeleton,
        &children,
    );
    match written {
        Ok(()) => {
            sections.virtual_section = trial;
            for &(i, d) in &todo {
                report.push(format!(
                    "{} moved by {:.3} {:.3} {:.3} m to the V car's",
                    skeleton.bones[i].name, d[0], d[1], d[2]
                ));
            }
            if !children.is_empty() {
                report.push(format!(
                    "{} collision children placed again on them",
                    children.len()
                ));
            }
        }
        Err(e) => report.push(format!("seats and steering wheel kept as the donor's: {e}")),
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::{AXES, local};
    use or_io::gta6::headerless::Bone;

    #[test]
    fn a_move_turns_into_its_parents_frame() {
        // a parent turned a quarter about z: its world x is the drawable's y
        let parent = Bone {
            name: String::new(),
            hash: 0,
            parent: None,
            parent_hash: 0,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: [0.0; AXES],
            scale: [1.0; AXES],
            inverse_bind: [
                [0.0, -1.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0; AXES],
            ],
        };
        let d = local(Some(&parent), [0.0, 1.0, 0.0]);
        assert!((d[0] - 1.0).abs() < 1e-6 && d[1].abs() < 1e-6, "{d:?}");
        assert_eq!(local(None, [1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    }
}
