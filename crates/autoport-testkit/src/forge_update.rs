//! A made-up Vehicle Forge package and an update of it.

use std::io::Write as _;
use std::path::PathBuf;

use autoport_ir::hash::sha256;
use autoport_ir::names::UpdateKey as Key;
use autoport_ir::text::hex_text as hex;
use autoport_read::read::forge::update::FILE;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use serde_json::{Map, Value as Json, json};

use crate::error::Fallible;

/// The variant of the prepared install the samples have.
pub const VARIANT: &str = "only";
/// The lamp the sample update adds to the car's catalogue record.
pub const NEW_LAMP: &str = "drlight_lf";
/// The sample base's audio metadata.
pub const AUDIO: &[u8] = b"base audio";
/// The base's own file the sample update keeps.
pub const KEPT: &str = "rvr-source.txt";

/// A package and an update of it, each as files by path below its own folder.
///
/// The package is the Revuelto's C41 (a Vehicle Forge package with its prepared install), the update its C69.
#[derive(Debug)]
pub struct Sample {
    pub base: Vec<(PathBuf, Vec<u8>)>,
    pub update: Vec<(PathBuf, Vec<u8>)>,
}

/// The path `parts`, its components separated by `/`.
#[must_use]
pub fn rel(parts: &str) -> PathBuf {
    parts.split('/').collect()
}

/// A package listing: the car and its build.
struct Listing<'a> {
    car: &'a str,
    build: &'a str,
}

fn ini(listing: &Listing<'_>) -> Vec<u8> {
    let Listing { car, build } = listing;
    format!("[package]\nname = {car}\ntemplate = fast\nbuild = {build}\n").into_bytes()
}

/// A file's bytes before and after an update.
struct Change<'a> {
    old: &'a [u8],
    new: &'a [u8],
}

/// `change`'s old and new bytes XOR'd (the shorter as zeros past its end), zlib'd.
fn xor_patch(change: &Change<'_>) -> Fallible<(Vec<u8>, usize)> {
    let &Change { old, new } = change;
    let len = old.len().max(new.len());
    let at = |b: &[u8], i: usize| b.get(i).copied().unwrap_or(0);
    let x: Vec<u8> = (0..len).map(|i| at(old, i) ^ at(new, i)).collect();
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(&x)?;
    Ok((z.finish()?, len))
}

/// A report of the car's catalogue record with `lamps`.
fn report(car: &str, lamps: &[&str]) -> Json {
    let positions: Map<String, Json> = (lamps.iter())
        .map(|l| ((*l).to_owned(), json!([0.0, 0.0, 0.0])))
        .collect();
    json!({"records": {car: {"lamp_positions": positions}}})
}

/// The sample for the car `car`, its models' bytes made by `model` from a name.
///
/// # Errors
/// The encoder fails.
pub fn sample(car: &str, model: fn(&str) -> Vec<u8>) -> Fallible<Sample> {
    let mut base = Vec::new();
    let mut update = Vec::new();
    let mut assets = Map::new();
    let prefix = format!("mods/stream/vehicles/{car}");
    let mut asset = |at: &str, old: Vec<u8>, new: Option<Vec<u8>>| {
        let mut a =
            json!({"old": hex(&sha256(&old)), "new": hex(&sha256(new.as_deref().unwrap_or(&old)))});
        if let Some(n) = new {
            let payload = format!("payload/{at}");
            a[Key::Payload.as_str()] = json!(payload);
            update.push((rel(&payload), n));
        }
        assets.insert(format!("{prefix}/{at}"), a);
        base.push((rel(&format!("package/{at}")), old));
    };
    // the base lists its low model: that one is matched by its listed SHA-256
    let mut listing = ini(&Listing { car, build: "c41" });
    listing.extend(format!("[files]\n{car}.zft = {}\n", hex(&sha256(&model(car)))).bytes());
    asset(
        "rvr-package.ini",
        listing,
        Some(ini(&Listing { car, build: "c69" })),
    );
    asset(KEPT, b"kept".to_vec(), None);
    for s in ["", "_hi", "_mid"] {
        let name = format!("{car}{s}");
        asset(
            &format!("addon/{name}.zft"),
            model(&name),
            Some(model(&format!("{name} c69"))),
        );
    }
    let mut files = Map::new();
    let registry = |at: &str| rel(&format!("registry/{VARIANT}/{at}"));
    let tables = [
        (
            "mods/stream/gen/lights_and_vehicleinfo.zmt",
            b"catalogue, C41".to_vec(),
            b"catalogue, C69".to_vec(),
        ),
        (
            "mods/platform/data/vehiclehandling.zmt",
            b"handling".to_vec(),
            b"handling, longer".to_vec(),
        ),
    ];
    for (i, (at_table, old, new)) in tables.into_iter().enumerate() {
        let (delta, len) = xor_patch(&Change {
            old: &old,
            new: &new,
        })?;
        let at = format!("patch/{VARIANT}-{i}.xor.z");
        files.insert(
            at_table.to_owned(),
            json!({"old": hex(&sha256(&old)), "new": hex(&sha256(&new)),
                "old_length": old.len(), "new_length": new.len(), "length": len,
                "delta": at, "delta_sha": hex(&sha256(&delta))}),
        );
        update.push((rel(&at), delta));
        base.push((registry(at_table), old));
    }
    base.push((
        registry("mods/audio/config/game_common.dat581.rel"),
        AUDIO.to_vec(),
    ));
    let old_lamps = ["headlight_l", "headlight_r"];
    let manifest = json!({
        "model": car,
        "package_prefix": prefix,
        "assets": assets,
        "audio": hex(&sha256(AUDIO)),
        "variants": {VARIANT: {
            "files": files,
            "old_report": report(car, &old_lamps),
            "new_report": report(car, &[old_lamps[0], old_lamps[1], NEW_LAMP]),
        }},
    });
    update.push((PathBuf::from(FILE), manifest.to_string().into_bytes()));
    Ok(Sample { base, update })
}
