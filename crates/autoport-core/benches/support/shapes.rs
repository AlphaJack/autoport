//! The inputs of `benches/scaling.rs`, built in memory from invented names and bytes: no game file.
//! Each function builds one of `n` items: packs, archive entries or changed table bytes.

use std::io::Write as _;
use std::path::Path;

use autoport_core::files::Memory;
use autoport_core::model::{Component, DataRef, Format, Pack, Range};
use autoport_core::plan::Order;
use autoport_core::read::stock;

/// The packs folder the inputs are in.
pub(crate) const PACKS: &str = "packs";
/// Where archives are unpacked.
pub(crate) const CACHE: &str = "cache";
/// VISE's packages folder, where the package is written.
pub(crate) const PACKAGES: &str = "packages";
/// The archive of [`zip`] in [`PACKS`].
pub(crate) const ARCHIVE: &str = "cars.zip";
/// Every this many packs, one changes what the pack before changes: a clash the plan finds.
const CLASH_EVERY: usize = 8;
/// The bytes of each file in a pack or an archive.
const FILE_BYTES: usize = 64;
/// The title file each ranged component changes a range of.
const TITLE_FILE: &str = "levels.rpf";
/// The bytes of each ranged component's range: the ranges follow one another.
const RANGE_LEN: u64 = 4096;
/// The cars that change the shared table.
const TABLE_WRITERS: usize = 3;
/// The bytes between two bytes one car changes in the shared table: each car has its own.
const TABLE_STRIDE: usize = 16;

/// The name of pack `i`, and of its folder.
fn pack_name(i: usize) -> String {
    format!("pack{i}")
}

/// What pack `i` takes: its own, or every [`CLASH_EVERY`] the one of the pack before.
const fn claimed(i: usize) -> usize {
    if i % CLASH_EVERY == CLASH_EVERY - 1 {
        i - 1
    } else {
        i
    }
}

/// `n` pack folders in `host` under [`PACKS`], each a vise-vfs `stream` folder that replaces one
/// stock car, as a pack of replacement models is.
pub(crate) fn pack_folders(host: &Memory, n: usize) {
    let models: Vec<&str> = stock::models().collect();
    for i in 0..n {
        let Some(model) = models.get(claimed(i) % models.len().max(1)) else {
            continue;
        };
        let stream = Path::new(PACKS).join(pack_name(i)).join("stream");
        host.put(&stream.join(format!("{model}.zft")), vec![0u8; FILE_BYTES]);
    }
}

/// `n` packs of one range component each, as a range pack is read: it adds a car and changes its
/// own range of the title, or the car of the pack before every [`CLASH_EVERY`].
pub(crate) fn ranged_packs(n: usize) -> Vec<Pack> {
    (0..n)
        .map(|i| {
            let path = Path::new(PACKS).join(pack_name(i)).join("car.dat");
            let mut c = Component::new(Format::RangeDat, path.clone(), format!("car{i}"));
            c.adds.push(format!("addon{}", claimed(i)));
            c.ranges.push(Range {
                file: TITLE_FILE.to_owned(),
                offset: u64::try_from(i).unwrap_or(u64::MAX) * RANGE_LEN,
                len: RANGE_LEN,
                raw: true,
                old_sha256: None,
                new_sha256: None,
                file_stock: None,
                data: DataRef {
                    path,
                    offset: 0,
                    len: RANGE_LEN,
                    zlib: false,
                    xor: false,
                },
                table: false,
            });
            Pack {
                id: pack_name(i),
                root: Path::new(PACKS).join(pack_name(i)),
                components: vec![c],
                skipped: Vec::new(),
                errors: Vec::new(),
            }
        })
        .collect()
}

/// Every pack of `packs` on, as a host's settings list them: each named, so the order ranks them
/// all.
pub(crate) fn order(packs: &[Pack]) -> Order {
    let settings: Vec<(String, bool, i64)> =
        packs.iter().map(|p| (p.id.clone(), true, 0)).collect();
    Order::from_settings(&settings)
}

/// A zip of `n` stored files of [`FILE_BYTES`] each, each in a folder of its own as packs are.
/// `None` when the zip writer fails.
pub(crate) fn zip(n: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut zip = rawzip::ZipArchiveWriter::new(&mut out);
    for i in 0..n {
        let name = format!("{}/car{i}.zft", pack_name(i));
        let (mut entry, config) = zip
            .new_file(rawzip::path::EntryPath::verbatim(name.as_bytes()))
            .start()
            .ok()?;
        let mut w = config.wrap(&mut entry);
        w.write_all(&[0; FILE_BYTES]).ok()?;
        let (_, descriptor) = w.finish().ok()?;
        entry.finish(descriptor).ok()?;
    }
    zip.finish().ok()?;
    Some(out)
}

/// A stock table of `n` times [`TABLE_STRIDE`] bytes, and [`TABLE_WRITERS`] cars' tables, highest
/// priority first, that each change `n` bytes of it: one every stride, each car at its own place.
pub(crate) fn table(n: usize) -> (Vec<u8>, Vec<(String, Vec<u8>)>) {
    let base = vec![0u8; n * TABLE_STRIDE];
    let writers = (0..TABLE_WRITERS)
        .map(|w| {
            let mut table = base.clone();
            for at in (w..table.len()).step_by(TABLE_STRIDE) {
                table[at] = 1;
            }
            (format!("car{w}"), table)
        })
        .collect();
    (base, writers)
}
