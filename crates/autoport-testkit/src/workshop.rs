//! A made-up Vehicle Workshop package, as Vehicle Workshop installs it in a VISE runner's `mods/`.
//!
//! After joe85/vehicle-workshop `c893f72` (`crates/rageconv/src/package/install.rs`, `wheels.rs`,
//! `handling.rs`, `livery.rs`, `native_audio.rs`). `stream/vehicles/<car>/`: `rvr-package.ini`
//! (`converter = rageconv`, `[files]` with the SHA-256 of the models), `addon/` with the car's
//! models (its base level drawing the `_mid` model, `body_lods`) and its own wheels,
//! `rvr-wheels.txt` listing them, `rvr-ground.txt`, the wrap's pixels and the engine recording;
//! `stream/rvr_generated/` with the wrap's texture.

use std::path::{Path, PathBuf};

use autoport_ir::hash::sha256;
use autoport_ir::text::hex_text as hex;
use serde_json::json;

/// The stock car the sample is a copy of (the test game's).
pub const TEMPLATE: &str = "fast";
/// The stock wheel its rims are made like.
pub const RIM_LIKE: &str = "rim_sport_001";
/// Its mass, as `rvr-ground.txt` gives it.
pub const MASS: f32 = 1500.0;
/// A value of `rvr-ground.txt` no field of Vehicle Workshop's is named.
pub const UNKNOWN: &str = "fCamberStiffnesss";
/// Its suspension raise, which only a car with hydraulics takes.
const RAISE: f32 = 0.05;
/// The `RSC8` version of a model.
const MODEL_VERSION: u8 = 0x62;

/// An `RSC8` resource holding `body` (as the golden packs' models).
fn resource(body: &[u8]) -> Vec<u8> {
    let mut b = b"RSC8".to_vec();
    b.extend([MODEL_VERSION, 0, 0, 0]);
    b.extend(0u64.to_le_bytes());
    b.extend(body);
    b
}

/// The package of car `car`, each file by its path below `mods/`.
#[must_use]
pub fn package(car: &str) -> Vec<(PathBuf, Vec<u8>)> {
    let models = [
        (
            format!("{car}_hi.zft"),
            resource(format!("{car}_hi").as_bytes()),
        ),
        (
            format!("{car}_mid.zft"),
            resource(format!("{car}_mid").as_bytes()),
        ),
        (format!("{car}_vehicleinfostr.zmt"), resource(b"info")),
        (format!("{car}_handlinginfo.zmt"), resource(b"ai")),
    ];
    let wheels = [
        format!("rim_{car}.zdr"),
        format!("rim_{car}_hi.zdr"),
        format!("rim_{car}_mid.zdr"),
        format!("tyre_{car}_hi.zdr"),
    ];
    let wrap = b"wrap pixels".to_vec();
    let mut lines = Vec::new();
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (name, bytes) in &models {
        lines.push(format!("{name} = {}\n", hex(&sha256(bytes))));
        files.push((format!("addon/{name}"), bytes.clone()));
    }
    let listed = lines.concat();
    let mut hashes = serde_json::Map::new();
    for name in &wheels {
        let bytes = resource(name.as_bytes());
        hashes.insert(name.clone(), hex(&sha256(&bytes)).into());
        files.push((format!("addon/{name}"), bytes));
    }
    let ini = format!(
        "[package]\nname = {car}\ntitle_build = 1.0.2.1\nconverter = rageconv\ntemplate = {TEMPLATE}\nclass = cars_sport\nworkshop_version = 0.1.9\nhandling = private\nbody_lods = [\"hi\",\"mid\",\"mid\"]\nroof = fixed\ncustom_wrap_layout = 1\nselectable_wrap = race_01 {}\n[files]\n{listed}",
        hex(&sha256(&wrap))
    );
    files.push(("rvr-package.ini".into(), ini.into_bytes()));
    let ground = json!({"fMass": MASS, "fSuspensionRaise": RAISE, UNKNOWN: 0.0});
    files.push(("rvr-ground.txt".into(), ground.to_string().into_bytes()));
    let manifest = json!({"resources": {
            format!("rim_{car}"): {"reference": RIM_LIKE},
            format!("tyre_{car}"): {"reference": "tyre_sport_001", "lods": ["hi", "hi", "hi"]}},
        "hashes": hashes});
    files.push(("rvr-wheels.txt".into(), manifest.to_string().into_bytes()));
    files.push(("rvr-wrap.bin".into(), wrap));
    files.push(("rvr-engine-source.bin".into(), b"ADAT engine".to_vec()));
    let dir = Path::new("stream").join("vehicles").join(car);
    // `addon/<name>` a component at a time
    let mut out: Vec<(PathBuf, Vec<u8>)> = files
        .into_iter()
        .map(|(at, b)| (at.split('/').fold(dir.clone(), |p, c| p.join(c)), b))
        .collect();
    let wrap = Path::new("stream").join("rvr_generated");
    out.push((
        wrap.join(format!("rvr-{car}-wrap.dgtex")),
        b"DGTX wrap".to_vec(),
    ));
    out
}
