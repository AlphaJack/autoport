//! Which donor geometries the source's parts go into: by bone name, at every level of detail.
//!
//! A bone both models have gets the source's parts; a donor bone the source lacks keeps the
//! donor's geometry (a part the V car does not model, such as a VI-only light); a source
//! bone the donor lacks has nowhere to go and is reported.

use crate::read::donor::Donor;
use crate::read::source::Source;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    /// (bone, source part indices, donor slot indices).
    pub pairs: Vec<(String, Vec<usize>, Vec<usize>)>,
    /// Source bones with parts and no donor geometry.
    pub source_only: Vec<String>,
    /// Donor bones with geometry the source does not replace.
    pub donor_only: Vec<String>,
}

/// Pairs `source`'s parts with `donor`'s geometries by bone name (ASCII case ignored).
#[must_use]
pub fn plan(source: &Source, donor: &Donor) -> Plan {
    let key = |b: &str| b.to_ascii_lowercase();
    let mut out = Plan::default();
    let mut bones: Vec<String> = source.parts.iter().map(|p| key(&p.bone)).collect();
    bones.sort();
    bones.dedup();
    for bone in bones {
        let parts: Vec<usize> = (0..source.parts.len())
            .filter(|&i| key(&source.parts[i].bone) == bone)
            .collect();
        let slots: Vec<usize> = (0..donor.slots.len())
            .filter(|&i| key(&donor.slots[i].bone) == bone)
            .collect();
        if slots.is_empty() {
            out.source_only.push(bone);
        } else {
            out.pairs.push((bone, parts, slots));
        }
    }
    let mut left: Vec<String> = donor
        .slots
        .iter()
        .map(|s| key(&s.bone))
        .filter(|b| !b.is_empty() && !out.pairs.iter().any(|(p, _, _)| p == b))
        .collect();
    left.sort();
    left.dedup();
    out.donor_only = left;
    out
}

/// The plan as lines for a person.
#[must_use]
pub fn render(source: &Source, donor: &Donor, plan: &Plan) -> String {
    let mut lines = vec![
        format!(
            "donor {}: {} bones, {} geometries over {} levels",
            donor.name,
            donor.bones.len(),
            donor.slots.len(),
            donor.slots.iter().map(|s| s.level + 1).max().unwrap_or(0)
        ),
        format!(
            "source: {} bones, {} parts",
            source.bones.len(),
            source.parts.len()
        ),
    ];
    for (bone, parts, slots) in &plan.pairs {
        let tris: usize = parts.iter().map(|&p| source.parts[p].triangles.len()).sum();
        lines.push(format!(
            "  {bone}: {} part(s), {tris} triangles -> {} donor geometries",
            parts.len(),
            slots.len()
        ));
    }
    if !plan.source_only.is_empty() {
        lines.push(format!(
            "  no donor bone, left out: {}",
            plan.source_only.join(", ")
        ));
    }
    if !plan.donor_only.is_empty() {
        lines.push(format!(
            "  donor's own geometry kept: {}",
            plan.donor_only.join(", ")
        ));
    }
    lines.push(String::new());
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::donor::Slot;
    use crate::read::source::Part;

    fn slot(bone: &str, level: usize) -> Slot {
        Slot {
            level,
            model: 0,
            geometry: 0,
            bone: bone.into(),
            shader: 0,
            vertices: 3,
            triangles: 1,
        }
    }

    #[test]
    fn pairs_by_bone() {
        let part = |bone: &str| Part {
            bone: bone.into(),
            triangles: vec![[0, 1, 2]],
            ..Part::default()
        };
        let source = Source {
            detail: 0,
            bones: vec!["chassis".into(), "wheel_lf".into(), "spoiler".into()],
            places: Vec::new(),
            materials: Vec::new(),
            parts: vec![
                part("chassis"),
                part("Wheel_LF"),
                part("spoiler"),
                part("chassis"),
            ],
        };
        let donor = Donor {
            name: "akane".into(),
            bones: vec!["chassis".into(), "wheel_lf".into(), "misc_a".into()],
            places: Vec::new(),
            bound: None,
            slots: vec![
                slot("chassis", 0),
                slot("chassis", 1),
                slot("wheel_lf", 0),
                slot("misc_a", 0),
            ],
            shaders: 1,
        };
        let p = plan(&source, &donor);
        assert_eq!(
            p.pairs,
            vec![
                ("chassis".into(), vec![0, 3], vec![0, 1]),
                ("wheel_lf".into(), vec![1], vec![2])
            ]
        );
        assert_eq!(p.source_only, ["spoiler"]);
        assert_eq!(p.donor_only, ["misc_a"]);
        assert!(
            render(&source, &donor, &p)
                .contains("chassis: 2 part(s), 2 triangles -> 2 donor geometries")
        );
    }
}
