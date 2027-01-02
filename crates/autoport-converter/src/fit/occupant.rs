//! The donor's seats and steering wheel, or a bike's handlebars and seats, moved to the V model's.
//!
//! A car's move as Vehicle Forge moves them (`compiler/occupant_fit.py`, `steering_geometry.py`); a
//! bike's handlebars, rider's seat and passenger's seat the same way.
//!
//! Each is looked for in the donor by its names there; one the V model has and the donor lacks is
//! left out and said, as is a V bike's part on a bone that steers or swings (handlebars, forks,
//! swingarm) when the donor lacks the bone: such parts follow the chassis.
//!
//! A bone's local translation takes the move, its inverse bind and those of the bones under it
//! follow, and each collision child on them is placed again from the bones, so the composite still
//! holds to them (which Vehicle Forge's output does not). The move is kept only where the fragment
//! reads back.

use autoport_ir::ir::Body;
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

/// Each VI bone of a car (by its names in the donors seen) and the V bone it goes to.
const CAR: [(&[&str], &str); 3] = [
    (&["steeringwheel"], "steeringwheel"),
    (&["seat_dside_f", "seat_base_lf"], "seat_dside_f"),
    (&["seat_pside_f", "seat_base_rf"], "seat_pside_f"),
];
/// A bike's: its handlebars, the rider's seat and the passenger's. The double's seats are
/// `seat_dside` and `seat_pside` (`bikes.txt` names the source); its handlebars bone, and any other
/// bike's bones, are looked for by their V names.
const BIKE: [(&[&str], &str); 3] = [
    (&["handlebars"], "handlebars"),
    (&["seat_dside", "seat_f"], "seat_f"),
    (&["seat_pside", "seat_r"], "seat_r"),
];
/// A V bike's bones that steer or swing.
const MOVING: [&str; 4] = ["handlebars", "forks_u", "forks_l", "swingarm"];

/// What the fit moves on a `body`, for the log.
#[must_use]
pub const fn occupied(body: Body) -> &'static str {
    match body {
        Body::Car => "seats and steering wheel",
        Body::Bike => "handlebars and seats",
    }
}

/// The bones moved on a `body`: each VI bone's names and its V bone.
const fn pairs(body: Body) -> &'static [(&'static [&'static str], &'static str)] {
    match body {
        Body::Car => &CAR,
        Body::Bike => &BIKE,
    }
}

/// Lines for a V bike's parts on a bone that steers or swings and that the donor lacks.
fn riding(bones: &[Bone], source: &Source) -> Vec<String> {
    (MOVING.iter().copied())
        .filter(|m| source.parts.iter().any(|p| p.bone.eq_ignore_ascii_case(m)))
        .filter(|m| !bones.iter().any(|b| b.name.eq_ignore_ascii_case(m)))
        .map(|m| {
            format!(
                "{m} left out: the donor has no bone of its name, so its parts follow the chassis and do not move"
            )
        })
        .collect()
}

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

/// The moves to make on a `body`: each donor bone's index and its move in the drawable's frame.
fn moves(bones: &[Bone], source: &Source, body: Body) -> (Vec<(usize, [f32; AXES])>, Vec<String>) {
    let (mut out, mut report) = (Vec::new(), Vec::new());
    for &(names, from) in pairs(body) {
        let wanted = (source.bones.iter())
            .position(|b| b.eq_ignore_ascii_case(from))
            .and_then(|s| source.places.get(s).copied().flatten());
        let Some(to) = wanted else {
            continue;
        };
        // the first name of the list the donor has: the V name itself where it has it
        let Some(i) = names
            .iter()
            .find_map(|n| bones.iter().position(|b| b.name.eq_ignore_ascii_case(n)))
        else {
            report.push(format!(
                "{from} left out: the donor has no bone {}",
                names.join(" or ")
            ));
            continue;
        };
        let Some(at) = place(&bones[i]) else {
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
    if body == Body::Bike {
        report.extend(riding(bones, source));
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

/// The seats and steering wheel (a bike's handlebars and seats) of the fragment `sections` holds,
/// a `body`, moved to the V model's; lines saying what was done and what was left out.
///
/// # Errors
/// The fragment or its skeleton does not read.
pub fn seat(
    sections: &mut Rpf9Sections,
    source: &Source,
    body: Body,
) -> Result<Vec<String>, Error> {
    let donor = Error::Donor;
    let v = &sections.virtual_section;
    let mut level = read_drawable_with_bound(v, Some(&sections.physical)).map_err(donor)?;
    let Some(mut skeleton) = read_skeleton_of(v, SkeletonOwner::Fragment).map_err(donor)? else {
        return Ok(Vec::new());
    };
    let (todo, mut report) = moves(&skeleton.bones, source, body);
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
                    "{} moved by {:.3} {:.3} {:.3} m to the V model's",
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
        Err(e) => report.push(format!("{} kept as the donor's: {e}", occupied(body))),
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::{AXES, Body, Source, local, moves};
    use crate::read::source::Part;
    use or_io::gta6::headerless::Bone;

    /// A donor bone at `at`, not turned.
    fn bone(name: &str, at: [f32; AXES]) -> Bone {
        Bone {
            name: name.to_owned(),
            hash: 0,
            parent: None,
            parent_hash: 0,
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation: at,
            scale: [1.0; AXES],
            inverse_bind: [
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
                [-at[0], -at[1], -at[2]],
            ],
        }
    }

    /// A V bike with handlebars, both seats and forks, its forks drawn.
    fn v_bike() -> Source {
        let bones = ["chassis", "handlebars", "seat_f", "seat_r", "forks_u"];
        Source {
            bones: bones.iter().map(|b| (*b).to_owned()).collect(),
            places: vec![
                Some([0.0; AXES]),
                Some([0.0, 0.6, 0.9]),
                Some([0.0, -0.1, 0.7]),
                Some([0.0, -0.5, 0.8]),
                Some([0.0, 0.7, 0.6]),
            ],
            parts: vec![Part {
                bone: "forks_u".into(),
                ..Part::default()
            }],
            ..Source::default()
        }
    }

    #[test]
    fn a_bike_s_handlebars_and_seats_move_and_what_it_lacks_is_said() {
        let donor = [
            bone("chassis", [0.0; AXES]),
            bone("handlebars", [0.0, 0.5, 0.9]),
            bone("seat_dside", [0.0, -0.1, 0.7]),
        ];
        let (todo, report) = moves(&donor, &v_bike(), Body::Bike);
        // the seat is where the V bike has it: only the handlebars move
        assert_eq!(todo.len(), 1, "{todo:?}");
        assert_eq!(todo[0].0, 1);
        assert!((todo[0].1[1] - 0.1).abs() < 1e-6, "{todo:?}");
        assert_eq!(report.len(), 2, "{report:?}");
        assert!(
            report[0].starts_with("seat_r left out: the donor has no bone seat_pside or seat_r")
        );
        assert!(report[1].starts_with("forks_u left out") && report[1].contains("chassis"));
    }

    #[test]
    fn a_car_fit_looks_for_no_handlebars() {
        let donor = [
            bone("chassis", [0.0; AXES]),
            bone("handlebars", [0.0; AXES]),
        ];
        let (todo, report) = moves(&donor, &v_bike(), Body::Car);
        assert!(todo.is_empty() && report.is_empty(), "{todo:?} {report:?}");
    }

    #[test]
    fn a_move_turns_into_its_parents_frame() {
        // a parent turned a quarter about z: its world x is the drawable's y
        let parent = Bone {
            inverse_bind: [
                [0.0, -1.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
                [0.0; AXES],
            ],
            ..bone("", [0.0; AXES])
        };
        let d = local(Some(&parent), [0.0, 1.0, 0.0]);
        assert!((d[0] - 1.0).abs() < 1e-6 && d[1].abs() < 1e-6, "{d:?}");
        assert_eq!(local(None, [1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
    }
}
