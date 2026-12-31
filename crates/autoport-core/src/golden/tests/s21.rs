//! s21carloader's packs and what goes with them, over the s21 test game.

use std::path::{Path, PathBuf};

use super::cars;
use crate::files::{Files as _, Memory};
use crate::fixture;
use crate::hash::name_hash;
use crate::write::s21build::tests::diff;
use crate::write::s21cars::tests::write_car;

/// The car `bcps` of `write_car` in `dir`, without its texture patch (which needs the game's
/// texture pools).
fn write_bcps(host: &Memory, dir: &Path) {
    write_car(host, dir, b"AB");
    let json = dir.join("s21car.json");
    let mut car: serde_json::Value = serde_json::from_slice(&host.get(&json).unwrap()).unwrap();
    car.as_object_mut().unwrap().remove("patches");
    host.put(&json, car.to_string());
}

/// The car `bcps` of `write_car`, in the pack `pack`.
fn bcps(host: &Memory, pack: &str) -> PathBuf {
    let dir = cars().join(pack).join("mods").join("bcps");
    write_bcps(host, &dir);
    dir
}

/// An s21 car in its folder.
pub(super) fn car(host: &Memory, _game: &Path) {
    bcps(host, "s21");
}

/// Image base, section place and size of [`dll_bytes`].
const BASE: u64 = 0x1_8000_0000;
const RVA: u32 = 0x1000;
const RAW: usize = 0x400;
const PE: usize = 0x80;
const OPTIONAL_SIZE: u16 = 0xF0;
/// Bigger than an s21 on/off switch.
const SECTION: usize = 40 << 10;

/// A 64-bit DLL holding `files` as s21 packs it: each name then its bytes in one section, then a
/// record (name VA, name length, data VA, data length) of each, `s21car.json` last.
fn dll_bytes(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut data = Vec::new();
    let mut records = Vec::new();
    let va = |at: usize| BASE + u64::from(RVA) + u64::try_from(at).unwrap();
    for (name, bytes) in files {
        let at = data.len();
        data.extend(name.as_bytes());
        data.extend(bytes);
        let len = |n: usize| u64::try_from(n).unwrap();
        for w in [
            va(at),
            len(name.len()),
            va(at + name.len()),
            len(bytes.len()),
        ] {
            records.extend(w.to_le_bytes());
        }
    }
    data.extend(records);
    assert!(data.len() < SECTION);
    data.resize(SECTION, 0);
    let mut out = vec![0u8; RAW];
    out[..2].copy_from_slice(b"MZ");
    out[0x3C..0x40].copy_from_slice(&u32::try_from(PE).unwrap().to_le_bytes());
    out[PE..PE + 4].copy_from_slice(b"PE\0\0");
    out[PE + 6..PE + 8].copy_from_slice(&1u16.to_le_bytes());
    out[PE + 20..PE + 22].copy_from_slice(&OPTIONAL_SIZE.to_le_bytes());
    out[PE + 24..PE + 26].copy_from_slice(&0x20Bu16.to_le_bytes());
    out[PE + 48..PE + 56].copy_from_slice(&BASE.to_le_bytes());
    let s = PE + 24 + usize::from(OPTIONAL_SIZE);
    out[s..s + 5].copy_from_slice(b".data");
    let size = u32::try_from(SECTION).unwrap();
    let raw = u32::try_from(RAW).unwrap();
    for (at, w) in [(8, size), (12, RVA), (16, size), (20, raw)] {
        out[s + at..s + at + 4].copy_from_slice(&w.to_le_bytes());
    }
    out.extend(data);
    out
}

/// The s21 car packed in its own DLL.
pub(super) fn dll(host: &Memory, _game: &Path) {
    let src = Path::new("dll-source");
    write_bcps(host, src);
    let mut files: Vec<(String, Vec<u8>)> = host
        .list(src)
        .unwrap()
        .into_iter()
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            (name, host.get(&p).unwrap())
        })
        .collect();
    // `s21car.json` last, as s21 packs it
    files.sort_by_key(|(n, _)| n == "s21car.json");
    let dll = cars().join("s21dll").join("mods").join("bcps.dll");
    host.put(&dll, dll_bytes(&files));
}

/// The car, and another pack's shared list for it (`.s21diff` with no `s21car.json`).
pub(super) fn shared_lists(host: &Memory, _game: &Path) {
    bcps(host, "a-car");
    let lists = cars().join("b-lists").join("mods").join("bcps");
    host.put(&lists.join("dials.s21diff"), diff(fixture::DIALS, 0, b"ZZ"));
}

/// s21carloader's shared grafts: a stock model replaced whole, and a new entry with no car.
pub(super) fn grafts(host: &Memory, _game: &Path) {
    let shared = cars()
        .join("wheel")
        .join("mods")
        .join("s21carloader")
        .join("shared");
    let key = |n: &str| format!("{:016x}", name_hash(n));
    let archive = key("levels/vehicles/fast");
    let json = serde_json::json!({ "grafts": [
        { "file": "levels.rpf", "archive": archive, "name": key("fast_hi"),
          "ty": fixture::MODEL, "like": null, "virt": 0, "needs": [key("wheel_badge")],
          "path": "fast_hi.zft" },
        { "file": "levels.rpf", "archive": archive, "name": key("new_hi"),
          "ty": fixture::MODEL, "like": key("fast_hi"), "path": "new_hi.zft" }
    ]});
    host.put(&shared.join("shared.json"), json.to_string());
    host.put(&shared.join("fast_hi.zft"), [7u8; 32]);
    host.put(&shared.join("new_hi.zft"), [7u8; 32]);
}

/// The car with a `valet.ini`: its dials, roofs, sound and what is left out.
pub(super) fn valet(host: &Memory, _game: &Path) {
    let dir = bcps(host, "valet");
    let ini = format!(
        "[car]\ncode={:x}\n[gauges]\non=1\n[roof]\non=1\n[sound]\nlike=fast\n[item]\nid=my_item\n[spoiler]\nparent=3\n[dents]\nprint=0.5\n[keep]\nprint=1\n",
        name_hash("bcps")
    );
    host.put(&dir.join("valet.ini"), ini);
}
