//! Seeds no literal holds, built as the tests build them: RPF9 archives written by vicerpf-core
//! and vicerpf-cars' test data files (PSIN tables, a text table). Not a fuzz target.
//!
//! Usage: `seeds <out dir>`; writes `<out>/all/<selector>-<name>`, each behind its
//! family's selector byte (`FAMILIES` in `fuzz_targets/all.rs`).

use std::path::Path;
use std::sync::Arc;

use vicerpf_cars::newcar::tests::{content, donor, with_body};
use vicerpf_cars::texttable::tests::table;
use vicerpf_core::exe::Exe;
use vicerpf_core::rpf::{Archive, COL_CHUNKS, COL_HASH32, COL_LOC, COL_NAME, Source};
use vicerpf_core::write::{Change, empty_archive_bytes, rebuild};

const COLUMNS: &[(u64, u16)] = &[
    (COL_LOC, 24),
    (COL_NAME, 8),
    (COL_HASH32, 4),
    (COL_CHUNKS, 8),
];

/// The selector bytes of the `pso` and `rpf` families in `fuzz_targets/all.rs`.
const PSO: u8 = 6;
const RPF: u8 = 7;

struct Bytes(Vec<u8>);

impl Source for Bytes {
    fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        let at = usize::try_from(off)?;
        self.0
            .get(at..at + len)
            .map(<[u8]>::to_vec)
            .ok_or_else(|| anyhow::anyhow!("past the end"))
    }
}

fn archive(exe: &Exe, entries: Vec<Change>) -> Vec<u8> {
    let empty = empty_archive_bytes(COLUMNS);
    let len = empty.len() as u64;
    let a = Archive::open_source(
        exe,
        Arc::new(Bytes(empty)),
        Path::new(""),
        0,
        len,
        "e".into(),
    )
    .expect("the empty archive opens");
    let mut out = Vec::new();
    rebuild(exe, &a, entries, &mut out).expect("the archive builds");
    out
}

fn change(name: u64, ty: u8, bytes: Vec<u8>, raw: bool) -> Change {
    Change {
        name,
        hash32: None,
        ty: Some(ty),
        bytes,
        raw,
    }
}

fn main() {
    let out = std::env::args().nth(1).expect("an out dir");
    let out = Path::new(&out);
    let dir = out.join("all");
    std::fs::create_dir_all(&dir).expect("a seed dir");
    // the family's selector byte, then its input
    let put = |pick: u8, name: &str, b: &[u8]| {
        let mut seed = vec![pick];
        seed.extend_from_slice(b);
        std::fs::write(dir.join(format!("{pick}-{name}")), seed).expect("a seed");
    };
    let exe = Exe::empty_with_exts(&[(11, "zmt"), (6, "zft")]);
    put(RPF, "empty", &empty_archive_bytes(COLUMNS));
    let one = archive(&exe, vec![change(1, 11, b"a table".to_vec(), false)]);
    put(RPF, "one", &one);
    let big = archive(&exe, vec![change(2, 11, vec![7; 0x12000], false)]);
    put(RPF, "chunked", &big);
    put(
        RPF,
        "nested",
        &archive(&exe, vec![change(3, 0, one.clone(), true)]),
    );
    let d = donor();
    let b = with_body(&[], false);
    let files = [
        ("content", content()),
        ("info", d.info),
        ("class", d.class),
        ("handling", d.handling),
        ("body_info", b.info),
        ("table", table()),
    ];
    for (name, f) in files {
        for pick in 0u8..8 {
            let mut s = vec![pick];
            s.extend(&f);
            put(PSO, &format!("{name}-{pick}"), &s);
        }
    }
}
