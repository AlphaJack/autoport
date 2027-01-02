//! What a Vehicle Workshop package gives its car copy beyond a Vehicle Forge package's.
//!
//! Read by `read/forge/workshop.rs`: files beside its models, and where its handling values go.
//! Vehicle Workshop (joe85/vehicle-workshop, `crates/rageconv/src/package/`) writes its packages in
//! Vehicle Forge's layout (`rvr-package.ini` with `converter = rageconv`, `addon/`) and adds its
//! own files to them. `FORMATS.md`, "Vehicle Workshop".

use std::path::PathBuf;

use crate::names::HandlingName;

/// A Vehicle Workshop package's additions to its car copy.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Workshop {
    /// Files of the package the copy takes beside its own models, by their place in the copy
    /// (`stream/rim_<car>.zdr`): its own wheels, and a model for each level of detail that has
    /// no file of its own.
    pub files: Vec<(String, PathBuf)>,
    /// Texts made for the copy, by their place in it: the `.like` sidecars of its wheels.
    pub texts: Vec<(String, String)>,
    /// The package's files its copy is made from besides its `addon/` folder, whose changes make
    /// the copy again.
    pub inputs: Vec<PathBuf>,
}

/// Where a handling value of Vehicle Workshop goes: the record type, the paths of the field in it
/// (the axles' fields are set on both), and what the package's value is multiplied by.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub record: u32,
    pub paths: &'static [&'static str],
    pub scale: f32,
}

/// The body record (Vehicle Workshop's pool 65).
const BODY: u32 = 0xB4E0_F8B0;
/// The driving record (pool 86).
const DRIVING: u32 = 0xEDF4_8412;
/// The engine record (pool 93).
const ENGINE: u32 = 0x88D3_A1A3;
/// The suspension record (pool 96), whose axles are its list `a7494918`.
const SUSPENSION: u32 = 0xC746_F5ED;
/// The flying record of a plane (pool 3): its flight values are the inline structure `db9dc63a`.
pub const FLYING: u32 = 0xF162_038F;
/// The landing gear record (pool 1), whose door angles are in radians.
const GEAR: u32 = 0x5ED1_63EA;
/// The transmission record (pool 111) and its list of gear ratios, reverse first.
pub const TRANSMISSION: u32 = 0x6FDD_2F18;
pub const GEAR_RATIOS: &str = "15add5ef";

/// A degree, in radians.
const DEGREE: f32 = std::f32::consts::PI / 180.0;
/// The unit as the package gives it.
const AS_IS: f32 = 1.0;

/// `rvr-ground.txt`'s values by name (`handling/tuning.rs` `FIELDS`, `SUSPENSION`): the place of
/// each as Vehicle Workshop writes it (a pool and an offset of 1.0.2.1's `vehiclehandling`),
/// which is the field of the table's schema named here, found on that table. The suspension's
/// are set only for a car with hydraulics, as Vehicle Workshop does.
const GROUND: [(HandlingName, Place); 20] = [
    (
        HandlingName::DriveBiasFront,
        place(DRIVING, &["bd115d49"], AS_IS),
    ),
    (
        HandlingName::EngineTorqueMultiplier,
        place(ENGINE, &["81b322e1"], AS_IS),
    ),
    (
        HandlingName::EngineInertia,
        place(ENGINE, &["4effc576"], AS_IS),
    ),
    (
        HandlingName::InitialDragCoeff,
        place(BODY, &["864aaadd"], 1e-4),
    ),
    (
        HandlingName::SteeringLock,
        place(DRIVING, &["d9cd734b"], DEGREE),
    ),
    (
        HandlingName::TractionBiasFront,
        place(DRIVING, &["26689441"], AS_IS),
    ),
    (
        HandlingName::LowSpeedTractionLossMult,
        place(DRIVING, &["c2d58f77"], AS_IS),
    ),
    (
        HandlingName::BrakeForce,
        place(DRIVING, &["e490391b"], AS_IS),
    ),
    (
        HandlingName::BrakeBiasFront,
        place(DRIVING, &["14552442"], AS_IS),
    ),
    (
        HandlingName::HandBrakeForce,
        place(DRIVING, &["4317f291"], AS_IS),
    ),
    (HandlingName::Mass, place(BODY, &["23762435"], AS_IS)),
    (
        HandlingName::CentreOfMassOffset,
        place(BODY, &["9044a6a6"], AS_IS),
    ),
    (
        HandlingName::InertiaMultiplier,
        place(BODY, &["95d1533a"], AS_IS),
    ),
    (HandlingName::OilVolume, place(ENGINE, &["04bc3189"], AS_IS)),
    (
        HandlingName::SuspensionCompDamp,
        axles(&["a7494918[0].efb55ba5", "a7494918[1].efb55ba5"], 0.1),
    ),
    (
        HandlingName::SuspensionReboundDamp,
        axles(&["a7494918[0].f92ad261", "a7494918[1].f92ad261"], 0.1),
    ),
    (
        HandlingName::SuspensionUpperLimit,
        axles(&["a7494918[0].f1ca7f6c", "a7494918[1].f1ca7f6c"], AS_IS),
    ),
    (
        HandlingName::SuspensionLowerLimit,
        axles(&["a7494918[0].4e8cb375", "a7494918[1].4e8cb375"], AS_IS),
    ),
    (
        HandlingName::SuspensionRaise,
        axles(&["a7494918[0].72d22009", "a7494918[1].72d22009"], AS_IS),
    ),
    (
        HandlingName::AntiRollBarForce,
        axles(&["a7494918[0].71b90263", "a7494918[1].71b90263"], AS_IS),
    ),
];

/// `rvr-vtol.txt`'s values of a flight mode by name (`package/handling.rs` `AIR`): the fields of
/// the inline flight structure `db9dc63a` (`6d59c63d`) at the offsets Vehicle Workshop writes.
const AIR: [(HandlingName, &str); 20] = [
    (HandlingName::Thrust, "db9dc63a.fada0c06"),
    (HandlingName::ThrustFallOff, "db9dc63a.171bb8da"),
    (HandlingName::ThrustVectoring, "db9dc63a.b168be56"),
    (HandlingName::YawMult, "db9dc63a.3c242a84"),
    (HandlingName::YawStabilise, "db9dc63a.ef60980d"),
    (HandlingName::SideSlipMult, "db9dc63a.5e51e778"),
    (HandlingName::RollMult, "db9dc63a.ccc2d0cb"),
    (HandlingName::RollStabilise, "db9dc63a.0a493abd"),
    (HandlingName::PitchMult, "db9dc63a.9c2809cd"),
    (HandlingName::PitchStabilise, "db9dc63a.8a771501"),
    (HandlingName::FormLiftMult, "db9dc63a.4083ccf1"),
    (HandlingName::AttackLiftMult, "db9dc63a.75f852ee"),
    (HandlingName::AttackDiveMult, "db9dc63a.1dcc598e"),
    (HandlingName::GearDownDragV, "db9dc63a.17f5fd16"),
    (HandlingName::GearDownLiftMult, "db9dc63a.a5e64e6e"),
    (HandlingName::WindMult, "db9dc63a.d95566b6"),
    (HandlingName::MoveRes, "db9dc63a.a59eb6d9"),
    (
        HandlingName::BodyDamageControlEffectMult,
        "db9dc63a.2ef9ac48",
    ),
    (HandlingName::TurnRes, "db9dc63a.8c62960a"),
    (HandlingName::SpeedRes, "db9dc63a.7fd5e37a"),
];

/// `rvr-vtol.txt`'s landing gear door angles (`package/handling.rs` `GEAR_DOORS`), in degrees,
/// which the gear record keeps in radians.
static GEAR_DOORS: [(HandlingName, &str); 4] = [
    (HandlingName::GearDoorFrontOpen, "7e7e0b25"),
    (HandlingName::GearDoorRearOpen, "4a3a57fa"),
    (HandlingName::GearDoorRearOpen2, "dbcd0480"),
    (HandlingName::GearDoorRearMOpen, "46ab3abd"),
];

const fn place(record: u32, paths: &'static [&'static str], scale: f32) -> Place {
    Place {
        record,
        paths,
        scale,
    }
}

const fn axles(paths: &'static [&'static str], scale: f32) -> Place {
    place(SUSPENSION, paths, scale)
}

/// Whether `name` is one of the suspension's values, which only a car with hydraulics takes.
#[must_use]
pub fn suspension(name: HandlingName) -> bool {
    ground(name).is_some_and(|p| p.record == SUSPENSION)
}

/// Where `rvr-ground.txt`'s value `name` goes; `None` for a name it does not set.
#[must_use]
pub fn ground(name: HandlingName) -> Option<Place> {
    GROUND.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
}

/// Where the flight value `name` of a plane's forward flight goes: its path in [`FLYING`].
#[must_use]
pub fn air(name: HandlingName) -> Option<&'static str> {
    AIR.iter().find(|(n, _)| *n == name).map(|(_, p)| *p)
}

/// Where the landing gear door angle `name` goes, in radians: (record, path, scale).
#[must_use]
pub fn gear_door(name: HandlingName) -> Option<Place> {
    GEAR_DOORS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, p)| Place {
            record: GEAR,
            paths: std::slice::from_ref(p),
            scale: DEGREE,
        })
}
