//! Vehicle Forge's own checks of an installed package.
//!
//! Repeated so that a `package.json` edited by hand gives no car Vehicle Forge would refuse:
//! `compiler/donor_profiles.py` `package_profile`,
//! `vehicle_runtime/library.py` `check_build`, `compiler/handling_catalog.py` `validate` and
//! `research/startup_family.py` `apply_class`.
//!
//! Not repeated: its pins of the game (the donors' stock year and make, the layout models' class
//! and layout, the donor files' SHA-256). Autoport reads those values from the game instead.

use serde_json::Value;
use vicerpf_core::hash::joaat;

use super::json::field;
use super::{DONOR_WHEELS, Manifest, ROLLING, WHEEL_FAMILIES};
use crate::model::ForgeCheck;
use autoport_ir::hash;
use autoport_ir::names::{ForgeKey, HandlingName, Name as _};

/// The donors Vehicle Forge builds from, and the seat layouts each takes (`LAYOUT_OPTIONS`).
const DONORS: [(&str, &[&str]); 4] = [
    ("phoenix", &["super_low", "schafter3"]),
    ("deviant", &[]),
    ("schafter3", &["schafter3"]),
    ("italirsx", &["super_low"]),
];
/// Donors whose body Vehicle Forge keeps as it is (`FIXED_PROFILES`).
const FIXED: [&str; 2] = ["schafter3", "italirsx"];
/// The one with retained windows and no fit edits.
const DEVIANT: &str = "deviant";
/// The build Vehicle Forge writes in every package.
const BUILD: &str = "1.0.2.1";
/// `componentCatalog`'s `binding` and `variants`; its `profile` is the donor.
const CATALOG: (&str, u64) = ("startup", 1);
/// The classes Vehicle Forge offers (`VEHICLE_CLASSES`).
const CLASSES: [&str; 9] = [
    "COMPACT",
    "SEDAN",
    "SUV",
    "COUPE",
    "MUSCLE",
    "SPORT_CLASSIC",
    "SPORT",
    "SUPER",
    "EMERGENCY",
];
/// The donor attachments a package may take off (`ATTACHMENTS`), and the one only phoenix has
/// (`PHOENIX_INDUCTION`).
const ATTACHMENTS: [&str; 10] = [
    "bonnet_mu_01b",
    "bonnet_mu_01c",
    "intakes_filter_01",
    "intakes_manifold_01",
    "aerial_lr_mnt_02",
    "aerial_lr_mnt_04",
    "aerial_lr_mnt_05",
    "aerial_lr_mnt_06_x2",
    "lights_roof_offr_bar_med_mnt_x1",
    "lights_roof_offr_bar_xsml_mnt_x2",
];
const INDUCTION: (&str, &str) = ("phoenix", "induction_hrmu_base_a");
/// What the deviant takes no edit of.
const DEVIANT_NO: [ForgeKey; 4] = [
    ForgeKey::HandlingOverrides,
    ForgeKey::OmitVisuals,
    ForgeKey::OccupantLayout,
    ForgeKey::PaintRgb,
];
/// With retained windows: the panels of each of the three models.
const PANELS: [&str; 4] = ["hood", "trunk", "door_left", "door_right"];
const TIERS: usize = 3;
/// The handling profile revision of a private handling clone.
const REVISION: u64 = 2;
/// `handlingOverrides`' limits (`FIELDS`: low, high).
const LIMITS: [(HandlingName, f64, f64); 5] = [
    (HandlingName::SuspensionRaise, 0.0, 0.05),
    (HandlingName::EngineInertia, 0.165, 1.0),
    (HandlingName::Mass, 1200.0, 2100.0),
    (HandlingName::BrakeForce, 0.1875, 0.75),
    (HandlingName::SteeringLock, 0.35, 0.725),
];
/// The overrides each fixed profile takes (`DONOR_DEFAULTS`' fields).
const DONOR_FIELDS: [(&str, &[HandlingName]); 2] = [
    (
        "schafter3",
        &[
            HandlingName::Mass,
            HandlingName::SteeringLock,
            HandlingName::BrakeForce,
        ],
    ),
    (
        "italirsx",
        &[
            HandlingName::Mass,
            HandlingName::SteeringLock,
            HandlingName::BrakeForce,
            HandlingName::EngineInertia,
        ],
    ),
];
/// A model id: a lowercase letter, then 1 to 47 of lowercase letters, digits and `_`.
const ID_MORE: std::ops::RangeInclusive<usize> = 1..=47;
/// The set's files: the three models and the vehicle info, and the handling info with a private
/// handling clone.
const FILES: [&str; 4] = [".zft", "_hi.zft", "_mid.zft", "_vehicleinfostr.zmt"];
const HANDLING_FILE: &str = "_handlinginfo.zmt";

fn id_ok(id: &str) -> bool {
    let mut b = id.bytes();
    b.next().is_some_and(|c| c.is_ascii_lowercase())
        && ID_MORE.contains(&(id.len() - 1))
        && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// One package's checks, and what failed.
struct Check<'a> {
    m: &'a Manifest,
    id: &'a str,
    donor: &'a str,
    why: Vec<ForgeCheck>,
}

impl Check<'_> {
    fn no(&mut self, what: ForgeCheck) {
        self.why.push(what);
    }
    fn flag(&self, k: ForgeKey) -> bool {
        self.m.get(k).as_bool() == Some(true)
    }
    fn set(&self, k: ForgeKey) -> bool {
        !self.m.get(k).is_null()
    }
    /// Set to something other than nothing, false or empty.
    fn filled(&self, k: ForgeKey) -> bool {
        match self.m.get(k) {
            Value::Null | Value::Bool(false) => false,
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            Value::String(s) => !s.is_empty(),
            _ => true,
        }
    }
    fn private(&self) -> bool {
        self.flag(ForgeKey::PrivateHandlingInfo)
    }
    /// A private handling clone of the current revision.
    fn current(&self) -> bool {
        self.private() && self.m.get(ForgeKey::HandlingRevision).as_u64() == Some(REVISION)
    }

    /// Build, profile, model id and hashes, and the set's files.
    fn identity(&mut self) {
        let (m, id, donor) = (self.m, self.id, self.donor);
        if m.get(ForgeKey::Build).as_str() != Some(BUILD) {
            self.no(ForgeCheck::Build);
        }
        let cat = m.get(ForgeKey::ComponentCatalog);
        if field(cat, ForgeKey::Binding).as_str() != Some(CATALOG.0)
            || field(cat, ForgeKey::Profile).as_str() != Some(donor)
            || field(cat, ForgeKey::Variants).as_u64() != Some(CATALOG.1)
        {
            self.no(ForgeCheck::Catalogue);
        }
        if !id_ok(id) {
            self.no(ForgeCheck::ModelId);
        }
        if m.get(ForgeKey::ModelHash).as_str() != Some(&format!("{:016x}", hash::name_hash(id))) {
            self.no(ForgeCheck::ModelHash);
        }
        let info = format!("{:08x}", joaat(&format!("{id}_vehicleinfostr")));
        if m.get(ForgeKey::InfoKey).as_str() != Some(&info) {
            self.no(ForgeCheck::InfoKey);
        }
        let mut want: Vec<String> = FILES.iter().map(|f| format!("{id}{f}")).collect();
        if self.private() {
            want.push(format!("{id}{HANDLING_FILE}"));
        }
        want.sort();
        let mut have: Vec<&str> = m
            .get(ForgeKey::Files)
            .as_object()
            .into_iter()
            .flatten()
            .map(|f| f.0.as_str())
            .collect();
        have.sort_unstable();
        if have.iter().copied().ne(want.iter().map(String::as_str)) {
            self.no(ForgeCheck::Files);
        }
    }

    /// The handling revision and overrides.
    fn handling(&mut self) {
        let (m, donor) = (self.m, self.donor);
        if self.set(ForgeKey::HandlingRevision) && !self.current() {
            self.no(ForgeCheck::RevisionWithoutClone);
        }
        let overrides = m.get(ForgeKey::HandlingOverrides).as_object();
        if overrides.is_some_and(|o| !o.is_empty()) && !self.current() {
            self.no(ForgeCheck::OverridesWithoutClone);
        }
        for (k, v) in overrides.into_iter().flatten() {
            let name = HandlingName::of(k);
            let inside = LIMITS
                .iter()
                .find(|(f, ..)| Some(*f) == name)
                .zip(v.as_f64())
                .is_some_and(|((_, lo, hi), v)| (*lo..=*hi).contains(&v));
            if !inside {
                self.no(ForgeCheck::OverrideValue(k.clone()));
            }
            if let Some((_, fields)) = DONOR_FIELDS.iter().find(|(d, _)| *d == donor)
                && !name.is_some_and(|n| fields.contains(&n))
            {
                self.no(ForgeCheck::OverrideField {
                    field: k.clone(),
                    donor: donor.to_owned(),
                });
            }
        }
    }

    /// Layout, class and the attachments taken off, as the donor allows them.
    fn edits(&mut self, layouts: &[&str]) {
        let (m, donor) = (self.m, self.donor);
        if let Some(layout) = m.get(ForgeKey::OccupantLayout).as_str()
            && !layouts.contains(&layout)
        {
            self.no(ForgeCheck::Layout {
                layout: layout.to_owned(),
                donor: donor.to_owned(),
            });
        }
        if let Some(class) = m.get(ForgeKey::VehicleClass).as_str()
            && !CLASSES.contains(&class)
        {
            self.no(ForgeCheck::Class(class.to_owned()));
        }
        if self.set(ForgeKey::OmitVisuals) {
            let names: Option<Vec<&str>> = m
                .get(ForgeKey::OmitVisuals)
                .as_array()
                .and_then(|a| a.iter().map(Value::as_str).collect());
            let known =
                |n: &&str| ATTACHMENTS.contains(n) || (donor == INDUCTION.0 && *n == INDUCTION.1);
            let ok = names.is_some_and(|n| {
                n.iter().all(known)
                    && n.iter().collect::<std::collections::BTreeSet<_>>().len() == n.len()
            });
            if !ok {
                self.no(ForgeCheck::OmitVisuals);
            }
        }
    }

    /// What the fixed profiles and the deviant take, and retained windows' panels.
    fn profile(&mut self) {
        let (m, donor) = (self.m, self.donor);
        if self.set(ForgeKey::RetainDonorWindows)
            && m.get(ForgeKey::RetainDonorWindows).as_bool().is_none()
        {
            self.no(ForgeCheck::RetainWindows);
        }
        let retain = self.flag(ForgeKey::RetainDonorWindows);
        let native_material = m
            .get(ForgeKey::Materials)
            .as_array()
            .into_iter()
            .flatten()
            .any(|r| !field(r, ForgeKey::NativePart).is_null());
        if FIXED.contains(&donor) {
            if self.filled(ForgeKey::OmitVisuals)
                || self.set(ForgeKey::ImportedWheelAssembly)
                || self.set(ForgeKey::PaintRgb)
                || native_material
            {
                self.no(ForgeCheck::FixedEdit(donor.to_owned()));
            }
            if retain || self.filled(ForgeKey::PanelSections) || !self.current() {
                self.no(ForgeCheck::FixedHandling(donor.to_owned()));
            }
        }
        if donor == DEVIANT {
            if !retain || !self.current() {
                self.no(ForgeCheck::DeviantHandling);
            }
            if DEVIANT_NO.iter().any(|k| self.filled(*k)) {
                self.no(ForgeCheck::DeviantEdit);
            }
        }
        let wheels = m.get(ForgeKey::DonorWheelCatalog);
        if !wheels.is_null() {
            let own: Vec<&str> = m
                .get(ForgeKey::ImportedWheelAssembly)
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            // Vehicle Forge's `uses_donor_rolling_parts`: not both rims and tyres of its own
            let rolling = WHEEL_FAMILIES[..ROLLING].iter().all(|r| own.contains(r));
            if wheels.as_u64() != Some(DONOR_WHEELS) || rolling {
                self.no(ForgeCheck::DonorWheels);
            }
        }
        if retain {
            let whole = m.get(ForgeKey::PanelSections).as_object().is_some_and(|g| {
                g.len() == TIERS
                    && g.values().all(|t| {
                        t.as_object().is_some_and(|t| {
                            t.len() == PANELS.len() && PANELS.iter().all(|p| t.contains_key(*p))
                        })
                    })
            });
            if !whole {
                self.no(ForgeCheck::Panels);
            }
        }
    }
}

/// What Vehicle Forge would refuse in `m`, a `package.json`; empty when nothing.
#[must_use]
pub fn package(m: &Manifest) -> Vec<ForgeCheck> {
    let mut c = Check {
        m,
        id: m.get(ForgeKey::ModelId).as_str().unwrap_or_default(),
        donor: m.get(ForgeKey::Donor).as_str().unwrap_or_default(),
        why: Vec::new(),
    };
    let Some((_, layouts)) = DONORS.iter().find(|(d, _)| *d == c.donor) else {
        c.no(ForgeCheck::Donor(c.donor.to_owned()));
        return c.why;
    };
    c.identity();
    c.handling();
    c.edits(layouts);
    c.profile();
    c.why
}

#[cfg(test)]
mod tests {
    use super::*;
    use autoport_ir::hash;

    fn check(m: &Value) -> Vec<ForgeCheck> {
        package(&Manifest::from(m.clone()))
    }

    /// A package as Vehicle Forge writes one for `donor`.
    fn valid(donor: &str) -> Value {
        let id = "mycar";
        let mut files = serde_json::Map::new();
        for f in FILES.iter().chain([&HANDLING_FILE]) {
            files.insert(format!("{id}{f}"), "00".into());
        }
        let panels =
            serde_json::json!({"hood": [], "trunk": [], "door_left": [], "door_right": []});
        let mut m = serde_json::json!({
            "version": 1, "build": "1.0.2.1", "modelId": id, "donor": donor,
            "modelHash": format!("{:016x}", hash::name_hash(id)),
            "infoKey": format!("{:08x}", joaat("mycar_vehicleinfostr")),
            "files": files, "privateHandlingInfo": true, "handlingRevision": 2,
            "componentCatalog": {"binding": "startup", "profile": donor, "variants": 1},
        });
        if donor == DEVIANT {
            m["retainDonorWindows"] = true.into();
            m["panelSections"] = serde_json::json!({"a": panels, "b": panels, "c": panels});
        }
        m
    }

    #[test]
    fn vehicle_forge_s_packages_pass() {
        for (donor, _) in DONORS {
            assert_eq!(check(&valid(donor)), Vec::<ForgeCheck>::new(), "{donor}");
        }
        let mut m = valid("phoenix");
        m["occupantLayout"] = "super_low".into();
        m["vehicleClass"] = "SPORT".into();
        m["paintRGB"] = serde_json::json!([1, 2, 3]);
        m["handlingOverrides"] = serde_json::json!({"fMass": 1500});
        assert_eq!(check(&m), Vec::<ForgeCheck>::new());
    }

    #[test]
    fn hand_edits_it_would_not_make_are_refused() {
        let edits: [(&str, &str, Value); 10] = [
            ("phoenix", "omitVisuals", serde_json::json!(["roof"])),
            ("phoenix", "donor", "sanchez".into()),
            ("phoenix", "build", "1.0.3".into()),
            ("phoenix", "modelHash", "00".into()),
            ("deviant", "occupantLayout", "super_low".into()),
            ("italirsx", "occupantLayout", "schafter3".into()),
            ("phoenix", "vehicleClass", "BOAT".into()),
            ("schafter3", "paintRGB", serde_json::json!([1, 2, 3])),
            (
                "phoenix",
                "handlingOverrides",
                serde_json::json!({"fMass": 5000}),
            ),
            (
                "schafter3",
                "handlingOverrides",
                serde_json::json!({"fSuspensionRaise": 0.01}),
            ),
        ];
        for (donor, k, v) in edits {
            let mut m = valid(donor);
            m[k] = v;
            assert_ne!(check(&m), Vec::<ForgeCheck>::new(), "{donor} {k}");
        }
        let mut m = valid("deviant");
        m["retainDonorWindows"] = false.into();
        assert_ne!(check(&m), Vec::<ForgeCheck>::new());
        let mut m = valid("phoenix");
        m["privateHandlingInfo"] = false.into();
        assert_ne!(check(&m), Vec::<ForgeCheck>::new());
    }
}
