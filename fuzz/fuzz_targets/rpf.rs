//! RPF9 archives in the clear (vendored `vicerpf-core`): the header and TOC, then each entry read
//! and, when it is one, a nested archive opened.
#![no_main]

use std::path::Path;
use std::sync::Arc;

use libfuzzer_sys::fuzz_target;
use vicerpf_core::exe::Exe;
use vicerpf_core::rpf::{Archive, Source};

struct Bytes(Vec<u8>);

impl Source for Bytes {
    fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        let at = usize::try_from(off)?;
        let end = at
            .checked_add(len)
            .ok_or_else(|| anyhow::anyhow!("past the end"))?;
        self.0
            .get(at..end)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| anyhow::anyhow!("past the end"))
    }
}

fuzz_target!(|data: &[u8]| {
    let exe = Exe::empty();
    let len = data.len() as u64;
    let src = Arc::new(Bytes(data.to_vec()));
    let Ok(ar) = Archive::open_source(&exe, src, Path::new(""), 0, len, "a.rpf".into()) else {
        return;
    };
    let _ = ar.raw_toc(&exe);
    for e in ar.entries.iter().take(64) {
        let _ = ar.read(&exe, e);
        if ar.is_archive(e) {
            if let Ok(inner) = ar.nested(&exe, e, "inner.rpf") {
                for f in inner.entries.iter().take(16) {
                    let _ = inner.read(&exe, f);
                }
            }
        }
    }
});
