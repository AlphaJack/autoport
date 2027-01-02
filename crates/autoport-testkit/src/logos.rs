//! A made-up `logos.pak` (Real Car Logos, `LOGOPAK1`) of the test game's entries.
//!
//! Of `fixture::game`, in the layout its installer reads (robin00795/gta6-real-car-logos
//! `src/installer/src/main.rs`, `make`): `"LOGOPAK1"`, the head's length, the head
//! (`{"patches": [...]}`), then the diffs (zlib) and the pictures' bytes XOR the game's (zlib).
//!
//! Its patches: `fast_hi`'s model and `fast/vehicleinfo` changed, the name `Cash` of the American
//! text table made [`NAME`], and pictures at two places of a made-up texture pool ([`POOL`]), the
//! game's bytes at the second not the ones it was made for.

use std::io::Write as _;

use autoport_ir::hash::sha256;
use autoport_ir::ir::logos::MAGIC;
use autoport_ir::text::hex_text as hex;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use serde_json::{Value as Json, json};
use vicerpf_cars::newcar::tests::with_body;
use vicerpf_cars::texttable::{apply, tests::table};

use crate::error::Fallible;

/// The label of the test game's text table, and the name the pak gives it.
pub const LABEL: u32 = 0x7C40_7083;
pub const NAME: &str = "Real Cash";
/// The made-up texture pool, by its path in the game folder, and its size.
pub const POOL: &str = "data/ttdb/vehicles/ttdb_vehicles.ttpf";
const POOL_LEN: usize = 256;
/// The pictures' places in it: (at, length).
const PLACES: [(usize, usize); 2] = [(16, 8), (64, 4)];
/// The bytes of a changed entry the pak's diffs keep: its resource header.
const KEPT: usize = 16;

/// The made-up texture pool: each byte its offset.
#[must_use]
pub fn pool() -> Vec<u8> {
    (0..POOL_LEN)
        .map(|i| u8::try_from(i % POOL_LEN).unwrap_or(0))
        .collect()
}

fn zlib(b: &[u8]) -> Fallible<Vec<u8>> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    z.write_all(b)?;
    Ok(z.finish()?)
}

fn leb(out: &mut Vec<u8>, v: usize) -> Fallible<()> {
    let mut v = u64::try_from(v)?;
    while v >= 0x80 {
        out.push(u8::try_from(v & 0x7f)? | 0x80);
        v >>= 7;
    }
    out.push(u8::try_from(v)?);
    Ok(())
}

/// A diff of `old` to `new` as the installer writes it: the first [`KEPT`] bytes copied, the rest
/// its own.
fn diff(old: &[u8], new: &[u8]) -> Fallible<Vec<u8>> {
    let mut ops = Vec::new();
    for v in [0, 0, KEPT.min(old.len()), new.len() - KEPT.min(old.len())] {
        leb(&mut ops, v)?;
    }
    let mut out = Vec::new();
    leb(&mut out, new.len())?;
    leb(&mut out, ops.len())?;
    out.extend(ops);
    out.extend_from_slice(&new[KEPT.min(old.len())..]);
    Ok(out)
}

/// `old` with its bytes past [`KEPT`] turned around.
fn changed(old: &[u8]) -> Vec<u8> {
    let mut new = old.to_vec();
    if let Some(tail) = new.get_mut(KEPT..) {
        tail.reverse();
    }
    new
}

/// The pak's patch of the entries `(name, old, new)` of `archive`'s nested archive `nested`,
/// their diffs appended to `blob`.
fn patch(
    (archive, nested, out): (&str, &str, &str),
    entries: &[(&str, Vec<u8>, Vec<u8>)],
    blob: &mut Vec<u8>,
) -> Fallible<Json> {
    let mut list = Vec::new();
    for (name, old, new) in entries {
        let z = zlib(&diff(old, new)?)?;
        list.push(json!({"name": name, "at": blob.len(), "len": z.len(),
            "old": hex(&sha256(old)), "new": hex(&sha256(new))}));
        blob.extend(z);
    }
    Ok(json!({"archive": archive, "nested": [nested], "out": out, "entries": list}))
}

/// The pictures' patch over [`pool`]: [`PLACES`], the second one's mark another's.
fn pictures(blob: &mut Vec<u8>) -> Fallible<Json> {
    let stock = pool();
    let mut mixed = Vec::new();
    let mut marks = Vec::new();
    for (i, (at, len)) in PLACES.iter().enumerate() {
        let old = &stock[*at..at + len];
        mixed.extend(old.iter().map(|b| b ^ 0xff));
        let mark = if i == 0 {
            hex(&sha256(old))
        } else {
            hex(&sha256(b"other"))
        };
        marks.push(mark[..16].to_owned());
    }
    let z = zlib(&mixed)?;
    let places: Vec<[usize; 2]> = PLACES.iter().map(|(a, l)| [*a, *l]).collect();
    let p = json!({"archive": POOL, "size": POOL_LEN, "out": "logos_planches.carpatch",
        "flag": 0, "places": places, "olds": marks, "entries": [{"at": blob.len(), "len": z.len()}]});
    blob.extend(z);
    Ok(p)
}

/// The pak.
///
/// # Errors
/// The text table does not take the name, or the pak does not compress.
pub fn pak() -> Fallible<Vec<u8>> {
    let d = with_body(&[], false);
    let hi = (d.models.iter())
        .find(|(part, _)| part == "_hi.zft")
        .map(|(_, b)| b.clone())
        .ok_or("the donor has no _hi.zft")?;
    let texts = table();
    let named = apply(&texts, &[(LABEL, NAME.to_owned())])?;
    let mut blob = Vec::new();
    let patches = vec![
        patch(
            (
                "levels.rpf",
                "levels/vehicles/fast.rpf",
                "marques_fast.carpatch",
            ),
            &[("fast_hi.zft", hi.clone(), changed(&hi))],
            &mut blob,
        )?,
        patch(
            (
                "packs.rpf",
                "packs/base/data/vehicles/vehicle_metadata.rpf",
                "marques_fiches.carpatch",
            ),
            &[("fast/vehicleinfo.zmt", d.info.clone(), changed(&d.info))],
            &mut blob,
        )?,
        patch(
            (
                "data.rpf",
                "data/lang/american_final.rpf",
                "noms_american.carpatch",
            ),
            &[("global", texts, named)],
            &mut blob,
        )?,
        pictures(&mut blob)?,
    ];
    let head = serde_json::to_vec(&json!({ "patches": patches }))?;
    let mut out = MAGIC.to_vec();
    out.extend(u64::try_from(head.len())?.to_le_bytes());
    out.extend(head);
    out.extend(blob);
    Ok(out)
}
