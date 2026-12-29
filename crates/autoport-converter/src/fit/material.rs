//! V shaders as the role their meshes take in a VI car: glass, light or opaque, and the
//! VI shader family Vehicle Forge gives each role (`compiler/automotive.py`, `classify`).

use or_io::string_hash_str;

/// What a material does on the car.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Glass,
    Light,
    Opaque,
}

/// V effects by role. A name not listed is opaque.
const GLASS: &[&str] = &["vehicle_vehglass", "vehicle_vehglass_inner"];
const LIGHT: &[&str] = &[
    "vehicle_lightsemissive",
    "vehicle_lightsemissive_siren",
    "vehicle_emissive_opaque",
    "vehicle_emissive_alpha",
    "vehicle_dash_emissive",
    "vehicle_dash_emissive_opaque",
];
/// Effects whose role is known to be opaque, so the report can name them.
const OPAQUE: &[&str] = &[
    "vehicle_paint1",
    "vehicle_paint1_enveff",
    "vehicle_paint2",
    "vehicle_paint2_enveff",
    "vehicle_paint3",
    "vehicle_paint3_enveff",
    "vehicle_paint3_lvr",
    "vehicle_paint4",
    "vehicle_paint4_enveff",
    "vehicle_paint4_emissive",
    "vehicle_paint5_enveff",
    "vehicle_paint6",
    "vehicle_paint6_enveff",
    "vehicle_paint7",
    "vehicle_paint7_enveff",
    "vehicle_paint8",
    "vehicle_paint9",
    "vehicle_basic",
    "vehicle_generic",
    "vehicle_mesh",
    "vehicle_mesh_enveff",
    "vehicle_mesh2_enveff",
    "vehicle_interior",
    "vehicle_interior2",
    "vehicle_badges",
    "vehicle_decal",
    "vehicle_decal2",
    "vehicle_detail",
    "vehicle_detail2",
    "vehicle_shuts",
    "vehicle_tire",
    "vehicle_tire_emissive",
    "vehicle_track",
    "vehicle_track_ammo",
    "vehicle_blurredrotor",
    "vehicle_cloth",
    "vehicle_cutout",
    "vehicle_licenseplate",
    "vehicle_nosplash",
    "vehicle_nowater",
];

/// VI shader families (name hashes) by role, as Vehicle Forge picks them: glass, lamps, and
/// the standard opaque family; the last is the distant family it falls back to.
pub const GLASS_FAMILY: u32 = 0xfa9c_c069;
pub const LIGHT_FAMILY: u32 = 0x5a69_3bbe;
pub const OPAQUE_FAMILY: u32 = 0x412d_a645;
pub const DISTANT_FAMILY: u32 = 0x476a_c73a;

/// The role of the V effect hashed `effect`, and its name where known.
#[must_use]
pub fn role(effect: u32) -> (Role, Option<&'static str>) {
    let find =
        |names: &[&'static str]| names.iter().copied().find(|n| string_hash_str(n) == effect);
    if let Some(n) = find(GLASS) {
        return (Role::Glass, Some(n));
    }
    if let Some(n) = find(LIGHT) {
        return (Role::Light, Some(n));
    }
    (Role::Opaque, find(OPAQUE))
}

/// The VI family a role prefers.
#[must_use]
pub const fn family(role: Role) -> u32 {
    match role {
        Role::Glass => GLASS_FAMILY,
        Role::Light => LIGHT_FAMILY,
        Role::Opaque => OPAQUE_FAMILY,
    }
}

/// Whether a texture name is a normal or specular map rather than a colour (V's `_n`, `_s`
/// suffixes).
#[must_use]
pub fn is_colour(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !(n.ends_with("_n") || n.ends_with("_s") || n.ends_with("_nrm") || n.ends_with("_spec"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_by_name() {
        assert_eq!(role(string_hash_str("vehicle_vehglass")).0, Role::Glass);
        assert_eq!(
            role(string_hash_str("VEHICLE_LIGHTSEMISSIVE")).0,
            Role::Light
        );
        assert_eq!(
            role(string_hash_str("vehicle_paint1")),
            (Role::Opaque, Some("vehicle_paint1"))
        );
        assert_eq!(role(1), (Role::Opaque, None));
        assert!(is_colour("elegy2_badges") && !is_colour("elegy2_badges_n"));
    }
}
