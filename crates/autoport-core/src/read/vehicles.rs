//! The stock vehicle list, the one copy in this workspace.
//!
//! Vendored from the PengVIn mod SDK (`pengvin-mod` `src/vehicles.rs`, MIT, see THIRD-PARTY.txt). The
//! vendored `crates/pengvin-mod` leaves it out: the core and the Windows build do not depend on PengVIn
//! (it needs `std::os::fd`).
//!
//! Every vehicle model of title 1.0.2.1 in the title's own categories (the archive each model's body
//! sits in); names from ragetools/vi-data and VISE (MIT). The list is upstream's `VEHICLES`, split in two
//! files in its own order (`road.rs`, `other.rs`) to stay under the size limit.

use std::collections::BTreeMap;
use std::sync::OnceLock;

mod other;
mod road;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VehicleCategory {
    Super,
    Sports,
    SportsClassics,
    Muscle,
    CoupesSedans,
    SuvsPickups,
    OffRoad,
    VansBuses,
    Motorcycles,
    Bicycles,
    Boats,
    Helicopters,
    Planes,
    EmergencyMilitary,
    IndustrialUtility,
    TrailersTrains,
}

pub const VEHICLE_CATEGORIES: [VehicleCategory; 16] = [
    VehicleCategory::Super,
    VehicleCategory::Sports,
    VehicleCategory::SportsClassics,
    VehicleCategory::Muscle,
    VehicleCategory::CoupesSedans,
    VehicleCategory::SuvsPickups,
    VehicleCategory::OffRoad,
    VehicleCategory::VansBuses,
    VehicleCategory::Motorcycles,
    VehicleCategory::Bicycles,
    VehicleCategory::Boats,
    VehicleCategory::Helicopters,
    VehicleCategory::Planes,
    VehicleCategory::EmergencyMilitary,
    VehicleCategory::IndustrialUtility,
    VehicleCategory::TrailersTrains,
];

impl VehicleCategory {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Super => "Super",
            Self::Sports => "Sports",
            Self::SportsClassics => "Sports Classics",
            Self::Muscle => "Muscle",
            Self::CoupesSedans => "Coupes & Sedans",
            Self::SuvsPickups => "SUVs & Pickups",
            Self::OffRoad => "Off-Road",
            Self::VansBuses => "Vans & Buses",
            Self::Motorcycles => "Motorcycles",
            Self::Bicycles => "Bicycles",
            Self::Boats => "Boats",
            Self::Helicopters => "Helicopters",
            Self::Planes => "Planes",
            Self::EmergencyMilitary => "Emergency & Military",
            Self::IndustrialUtility => "Industrial & Utility",
            Self::TrailersTrains => "Trailers & Trains",
        }
    }
}

/// Aircraft and boats the title files under Emergency & Military.
const SERVICE_AIRCRAFT: [&str; 5] = ["cargobob", "crake", "lazer", "polmav", "valkyrie"];
const SERVICE_BOATS: [&str; 1] = ["coastguard"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Vehicle {
    pub model: &'static str,
    pub name: &'static str,
    pub key: u64,
    pub category: VehicleCategory,
}

impl Vehicle {
    #[must_use]
    pub fn is_aircraft(&self) -> bool {
        matches!(
            self.category,
            VehicleCategory::Helicopters | VehicleCategory::Planes
        ) || SERVICE_AIRCRAFT.contains(&self.model)
    }

    #[must_use]
    pub fn is_boat(&self) -> bool {
        self.category == VehicleCategory::Boats || SERVICE_BOATS.contains(&self.model)
    }
}

/// Every vehicle, in the upstream list's order: two files, each under the size limit, joined at compile time.
pub const VEHICLES: &[Vehicle] =
    &joined::<{ road::ROAD.len() + other::OTHER.len() }>([road::ROAD, other::OTHER]);

/// The first list then the second as one array of `N` (their lengths' sum) vehicles.
const fn joined<const N: usize>(lists: [&[Vehicle]; 2]) -> [Vehicle; N] {
    let [a, b] = lists;
    let mut out = [a[0]; N];
    let mut i = 0;
    while i < a.len() {
        out[i] = a[i];
        i += 1;
    }
    let mut j = 0;
    while j < b.len() {
        out[a.len() + j] = b[j];
        j += 1;
    }
    out
}

pub fn vehicles_in(category: VehicleCategory) -> impl Iterator<Item = &'static Vehicle> {
    VEHICLES.iter().filter(move |v| v.category == category)
}

#[must_use]
pub fn vehicle_by_model(name: &str) -> Option<&'static Vehicle> {
    static BY_MODEL: OnceLock<BTreeMap<&'static str, &'static Vehicle>> = OnceLock::new();
    let target = match name {
        "blista" => "blista2",
        other => other,
    };
    let by_model = BY_MODEL.get_or_init(|| VEHICLES.iter().map(|v| (v.model, v)).collect());
    if target.bytes().any(|b| b.is_ascii_uppercase()) {
        by_model.get(target.to_ascii_lowercase().as_str()).copied()
    } else {
        by_model.get(target).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_files_join_in_order() {
        assert_eq!(VEHICLES.len(), 327);
        assert_eq!(VEHICLES[0].model, "zorrusso");
        assert_eq!(VEHICLES[167].category, VehicleCategory::VansBuses);
        assert_ne!(VEHICLES[168].category, VehicleCategory::VansBuses);
        assert_eq!(VEHICLES[326].model, "trailerwyman");
    }
}
