//! One pack folder of many files, scanned as `load_packs` does at start: every format the scan
//! tells by name or magic (s21, valet, lncar, Czft, OpenSix, vicerpf-mod, Vehicle Forge, VRV1,
//! MVP1, car recipes, ranges, nested VISE packages, ...).
//!
//! The input is files separated by `\x1e`, each `name\ncontent`; names are kept to `[A-Za-z0-9._/ -]`.
#![no_main]

use std::path::{Path, PathBuf};

use autoport_core::cache::Cache;
use autoport_core::files::Memory;
use libfuzzer_sys::fuzz_target;

const MAX_FILES: usize = 64;

fn name(raw: &[u8]) -> Option<PathBuf> {
    let s: String = raw
        .iter()
        .map(|&b| char::from(b))
        .filter(|c| c.is_ascii_alphanumeric() || "._/ -".contains(*c))
        .collect();
    let rel: PathBuf = s
        .split('/')
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .collect();
    (!rel.as_os_str().is_empty()).then_some(rel)
}

fuzz_target!(|data: &[u8]| {
    let host = Memory::new();
    let root = Path::new("/packs/pack");
    host.put_dir(root);
    for file in data.split(|&b| b == 0x1e).take(MAX_FILES) {
        let (raw, content) = match file.iter().position(|&b| b == b'\n') {
            Some(i) => (&file[..i], &file[i + 1..]),
            None => (file, &[][..]),
        };
        if let Some(rel) = name(raw) {
            host.put(&root.join(rel), content);
        }
    }
    let _ = autoport_core::load_packs(
        &host,
        Path::new("/packs"),
        Cache(Path::new("/packs/.autoport-cache")),
    );
});
