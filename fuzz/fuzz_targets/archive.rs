//! One pack archive (zip, 7z or rar, told by its first bytes) in the packs folder, unpacked and
//! scanned as `load_packs` does at start.
#![no_main]

use std::path::Path;

use autoport_core::cache::Cache;
use autoport_core::files::Memory;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let host = Memory::new();
    host.put(Path::new("/packs/pack.zip"), data);
    let _ = autoport_core::load_packs(
        &host,
        Path::new("/packs"),
        Cache(Path::new("/packs/.autoport-cache")),
    );
});
