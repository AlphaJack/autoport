//! The source placed on the donor.
//!
//! The body is moved (and optionally scaled) so its wheels sit on the donor's wheel bones, each
//! wheel's own geometry is moved onto its donor bone, and the donor's collision is kept, its
//! difference from the body reported (as Vehicle Forge does: "Inherited collision").

use crate::read::source::Source;
use crate::vector::Products;

/// Bones whose names start so are wheels.
const WHEEL: &str = "wheel_";
/// Axes of a position, and the forward one (Y in both titles).
const AXES: usize = 3;
const FORWARD: usize = 1;
const CENTIMETRES: f32 = 100.0;
/// Below this a determinant counts as none.
const TINY: f32 = 1e-12;

/// How the body is placed over the donor.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "clap", derive(clap::ValueEnum))]
pub enum Mode {
    /// As the source has it.
    Keep,
    /// Moved so the centre of its wheels is the donor's.
    #[default]
    Wheels,
    /// Moved and scaled so its wheelbase is the donor's too.
    Wheelbase,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fit {
    pub scale: f32,
    pub offset: [f32; 3],
    pub report: Vec<String>,
}

/// The wheels of a skeleton: (name, position) for each bone named `wheel_*` with a place.
#[must_use]
pub fn wheels(names: &[String], places: &[Option<[f32; 3]>]) -> Vec<(String, [f32; 3])> {
    names
        .iter()
        .zip(places)
        .filter(|(n, _)| n.to_ascii_lowercase().starts_with(WHEEL))
        .filter_map(|(n, p)| Some((n.to_ascii_lowercase(), (*p)?)))
        .collect()
}

/// The wheels of the source and of the donor, as [`wheels`] reads them, that a fit pairs by name.
#[derive(Debug, Clone, Copy)]
pub struct Pairing<'a> {
    pub source: &'a [(String, [f32; 3])],
    pub donor: &'a [(String, [f32; 3])],
}

/// `source` placed on a donor by the `wheels` they pair, with the donor's collision box `bound`
/// (min, max).
#[must_use]
pub fn fit(
    source: &mut Source,
    wheels: Pairing<'_>,
    bound: Option<([f32; 3], [f32; 3])>,
    mode: Mode,
) -> Fit {
    let mut out = Fit {
        scale: 1.0,
        ..Fit::default()
    };
    let paired: Vec<([f32; 3], [f32; 3])> = wheels
        .source
        .iter()
        .filter_map(|(n, s)| Some((*s, wheels.donor.iter().find(|(d, _)| d == n)?.1)))
        .collect();
    if mode != Mode::Keep && paired.is_empty() {
        out.report
            .push("no wheel bone in both skeletons: the body is kept where it is".into());
    } else if mode != Mode::Keep {
        if mode == Mode::Wheelbase {
            let (s, d) = (
                spread(paired.iter().map(|p| p.0)),
                spread(paired.iter().map(|p| p.1)),
            );
            if s > TINY && d > TINY {
                out.scale = d / s;
            }
        }
        let (s, d) = (
            mean(paired.iter().map(|p| p.0)),
            mean(paired.iter().map(|p| p.1)),
        );
        out.offset = std::array::from_fn(|k| (-s[k]).mul_add(out.scale, d[k]));
        out.report.push(format!(
            "body moved by {:.3} {:.3} {:.3} m, scaled by {:.3}, onto {} wheels",
            out.offset[0],
            out.offset[1],
            out.offset[2],
            out.scale,
            paired.len()
        ));
    }
    let moved =
        |p: &mut [f32; AXES]| *p = std::array::from_fn(|k| p[k].mul_add(out.scale, out.offset[k]));
    for part in &mut source.parts {
        part.positions.iter_mut().for_each(moved);
    }
    // bind positions follow the body, so the seats and the steering wheel can be placed by them
    source.places.iter_mut().flatten().for_each(moved);
    place_wheels(source, wheels, &out);
    let report = wheel_report(source, wheels, &out);
    out.report.extend(report);
    if let Some(b) = bound {
        out.report.push(collision(source, b));
    }
    out
}

/// Each wheel part moved by its donor bone's distance from where its source bone landed.
fn place_wheels(source: &mut Source, wheels: Pairing<'_>, fit: &Fit) {
    for part in &mut source.parts {
        let name = part.bone.to_ascii_lowercase();
        let Some(delta) = wheel_delta(&name, wheels, fit) else {
            continue;
        };
        for p in &mut part.positions {
            *p = std::array::from_fn(|k| p[k] + delta[k]);
        }
    }
}

/// How far wheel `name`'s donor bone lies from its source bone once the body is fitted.
fn wheel_delta(name: &str, wheels: Pairing<'_>, fit: &Fit) -> Option<[f32; 3]> {
    let s = wheels.source.iter().find(|(n, _)| n == name)?.1;
    let d = wheels.donor.iter().find(|(n, _)| n == name)?.1;
    Some(std::array::from_fn(|k| {
        d[k] - s[k].mul_add(fit.scale, fit.offset[k])
    }))
}

fn wheel_report(source: &Source, wheels: Pairing<'_>, fit: &Fit) -> Vec<String> {
    let mut names: Vec<String> = source
        .parts
        .iter()
        .map(|p| p.bone.to_ascii_lowercase())
        .filter(|n| n.starts_with(WHEEL))
        .collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|n| match wheel_delta(&n, wheels, fit) {
            Some(d) => format!(
                "{n}: moved {:.1} cm onto the donor's bone",
                d.dot(d).sqrt() * CENTIMETRES
            ),
            None => format!("{n}: no donor bone, left with the body"),
        })
        .collect()
}

/// The body's box against the donor's collision box, as the largest difference per side.
fn collision(source: &Source, (low, high): ([f32; 3], [f32; 3])) -> String {
    let points = source
        .parts
        .iter()
        .flat_map(|p| p.positions.iter().copied());
    let Some((min, max)) = extremes(points) else {
        return "the source has no vertices".into();
    };
    let sides = [
        ("front", max[FORWARD] - high[FORWARD]),
        ("rear", low[FORWARD] - min[FORWARD]),
        ("right", max[0] - high[0]),
        ("left", low[0] - min[0]),
        ("top", max[2] - high[2]),
        ("bottom", low[2] - min[2]),
    ];
    let (side, by) = sides
        .iter()
        .copied()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap_or(("front", 0.0));
    let how = if by > 0.0 { "past" } else { "short of" };
    format!(
        "the body ends {:.1} cm {how} the donor's collision at the {side}",
        by.abs() * CENTIMETRES
    )
}

fn extremes(points: impl Iterator<Item = [f32; 3]>) -> Option<([f32; 3], [f32; 3])> {
    let mut out: Option<([f32; 3], [f32; 3])> = None;
    for p in points {
        let (lo, hi) = out.get_or_insert((p, p));
        for k in 0..AXES {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    out
}

fn mean(points: impl Iterator<Item = [f32; 3]>) -> [f32; 3] {
    let (mut sum, mut count) = ([0.0f32; AXES], 0.0f32);
    for p in points {
        for k in 0..AXES {
            sum[k] += p[k];
        }
        count += 1.0;
    }
    sum.map(|s| s / count.max(1.0))
}

/// The extent of `points` along the forward axis: the wheelbase of wheels.
fn spread(points: impl Iterator<Item = [f32; 3]>) -> f32 {
    extremes(points).map_or(0.0, |(lo, hi)| hi[FORWARD] - lo[FORWARD])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::source::Part;

    fn wheel_set(front: f32, rear: f32, z: f32) -> Vec<(String, [f32; 3])> {
        vec![
            ("wheel_lf".into(), [-0.8, front, z]),
            ("wheel_rf".into(), [0.8, front, z]),
            ("wheel_lr".into(), [-0.8, rear, z]),
            ("wheel_rr".into(), [0.8, rear, z]),
        ]
    }

    fn source() -> Source {
        Source {
            detail: 0,
            bones: Vec::new(),
            places: Vec::new(),
            materials: Vec::new(),
            parts: vec![
                Part {
                    bone: "chassis".into(),
                    positions: vec![[0.0, 2.0, 0.5], [0.0, -2.0, 0.5]],
                    ..Part::default()
                },
                Part {
                    bone: "wheel_lf".into(),
                    positions: vec![[-0.8, 1.5, 0.3]],
                    ..Part::default()
                },
            ],
        }
    }

    #[test]
    fn the_body_follows_the_wheels_and_each_wheel_its_bone() {
        let mut s = source();
        let donor = wheel_set(1.4, -1.6, 0.35);
        let source_wheels = wheel_set(1.5, -1.5, 0.3);
        let wheels = Pairing {
            source: &source_wheels,
            donor: &donor,
        };
        let f = fit(&mut s, wheels, None, Mode::Wheels);
        assert_eq!(f.scale, 1.0);
        assert!((f.offset[1] + 0.1).abs() < 1e-6 && (f.offset[2] - 0.05).abs() < 1e-6);
        assert_eq!(s.parts[1].positions[0], [-0.8, 1.4, 0.35]);
    }

    #[test]
    fn wheelbase_scales() {
        let mut s = source();
        let (source_wheels, donor) = (wheel_set(1.5, -1.5, 0.3), wheel_set(1.2, -1.2, 0.3));
        let wheels = Pairing {
            source: &source_wheels,
            donor: &donor,
        };
        let f = fit(
            &mut s,
            wheels,
            Some(([-1.0, -2.0, 0.0], [1.0, 2.0, 1.5])),
            Mode::Wheelbase,
        );
        assert!((f.scale - 0.8).abs() < 1e-6);
        assert!(
            f.report.iter().any(|l| l.contains("the donor's collision")),
            "{:?}",
            f.report
        );
    }
}
