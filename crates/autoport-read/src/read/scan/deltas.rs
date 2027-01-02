//! Patches over the game's archives: `patches.txt` lists, XOR deltas, range `.dat` files, and
//! before and after file pairs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::Digest as _;

use super::names::{ext, folder_label, lower_name};
use crate::model::{Component, Pack, PackError, Support};
use crate::read::formats::ranges::Hashes;
use crate::read::formats::{patches_txt, ranges, xor_delta};
use autoport_ir::files::Files;
use autoport_ir::ir;
use autoport_ir::ir::{Aspects, Format, Range};
use autoport_ir::text;

/// JSON files bigger than this beside a delta are not read as its manifest.
const MAX_DELTA_MANIFEST: u64 = 1 << 20;
/// What a component of the `.dat` formats changes besides its byte ranges: nothing, each range
/// tells its own ([`Range::changes`]).
const ONLY_RANGES: Aspects = Aspects::NONE;

pub(super) fn read_patches(fs: &dyn Files, pack: &mut Pack, f: &Path) {
    let dir = f.parent().unwrap_or(f);
    let text = match fs.read_string(f) {
        Ok(t) => t,
        Err(e) => return pack.errors.push(PackError::unread(f, e)),
    };
    match patches_txt::read(fs, dir, &text) {
        Ok(r) => {
            let mut c = Component::new(Format::PatchesTxt, f.to_path_buf(), folder_label(pack, f));
            c.replaces.extend(patches_txt::model_from_files(&r));
            c.support = Support::Planned("rebuilt from the game's archives at start");
            c.ranges = r;
            pack.components.push(c);
        }
        Err(e) => pack.errors.push(PackError::unread(f, e)),
    }
}

/// The game archive a header-less `.dat` patches: the installer script's line naming it says
/// `audio` for `audio.rpf`; anything else is `levels.rpf`. Checked again at launch against the
/// old bytes' hashes.
fn bare_target(f: &Path, scripts: &str) -> &'static str {
    let name = lower_name(f);
    let audio = scripts
        .lines()
        .map(str::to_ascii_lowercase)
        .any(|l| l.contains(&name) && l.contains("audio"));
    if audio { "audio.rpf" } else { "levels.rpf" }
}

/// An XOR delta, described by a JSON manifest in its folder or by the pack's installer script.
pub(super) fn read_xor_delta(fs: &dyn Files, pack: &mut Pack, f: &Path, scripts: &str) {
    if fs.meta(f).map_or(true, |m| m.len > MAX_SNIFF) {
        return;
    }
    let Ok(bytes) = fs.read(f) else { return };
    let Some(archive) = xor_delta::archive_of(scripts) else {
        return pack.errors.push(PackError::NoDeltaArchive(f.to_path_buf()));
    };
    let manifest = f.parent().and_then(|d| {
        fs.list(d).ok()?.into_iter().find_map(|p| {
            if ext(&p) != "json" || fs.meta(&p).map_or(true, |m| m.len > MAX_DELTA_MANIFEST) {
                return None;
            }
            let t = fs.read_string(&p).ok()?;
            t.contains("\"offset\"").then_some(t)
        })
    });
    let read = match &manifest {
        Some(m) => xor_delta::from_manifest(m, f, &bytes, &archive),
        None => xor_delta::from_script(scripts, f, &bytes, &archive),
    };
    match read {
        Ok(d) => {
            let mut c = Component::new(Format::XorDelta, f.to_path_buf(), folder_label(pack, f));
            c.notes.push(format!(
                "{} bytes of {archive} at 0x{:x}, checked against the stock {}",
                d.range.len,
                d.range.offset,
                if d.range.old_sha256.is_some() {
                    "range"
                } else {
                    "archive (read whole once)"
                }
            ));
            c.ranges.push(d.range);
            pack.components.push(c);
        }
        Err(e) => pack.errors.push(PackError::unread(f, e)),
    }
}

pub(super) fn read_dat(
    fs: &dyn Files,
    pack: &mut Pack,
    f: &Path,
    script_model: Option<&str>,
    scripts: &str,
    memo: &mut crate::read::memo::Verified,
) {
    let Some(meta) = fs.meta(f).ok().filter(|m| m.len <= MAX_SNIFF) else {
        return;
    };
    let Ok(bytes) = fs.read(f) else { return };
    let hashes = if memo.check(f, meta) {
        Hashes::Trust
    } else {
        Hashes::Check
    };
    let (errors, found) = (pack.errors.len(), pack.components.len());
    read_dat_bytes(pack, f, &bytes, script_model, scripts, hashes);
    // remembered only when it read as one of the formats, cleanly
    if hashes == Hashes::Check && pack.errors.len() == errors && pack.components.len() > found {
        memo.add(f, meta);
    }
}

fn read_dat_bytes(
    pack: &mut Pack,
    f: &Path,
    bytes: &[u8],
    script_model: Option<&str>,
    scripts: &str,
    hashes: Hashes,
) {
    let label = lower_name(f);
    if let Some(r) = ranges::read_autopak(f, bytes, hashes) {
        match r {
            Ok(a) => {
                let mut c = Component::new(Format::AutoPak, f.to_path_buf(), a.name.clone());
                if !a.spawn.is_empty() {
                    c.replaces.push(a.spawn.to_ascii_lowercase());
                }
                if !a.car.is_empty() {
                    c.notes.push(format!("in place of the {}", a.car));
                }
                c.notes.extend(
                    a.files
                        .iter()
                        .map(|(p, s)| format!("needs {p} of {s} bytes")),
                );
                c.changes = ONLY_RANGES;
                c.ranges = a.ranges;
                pack.components.push(c);
            }
            Err(e) => pack.errors.push(PackError::unread(f, e)),
        }
    } else if let Some(r) = ranges::read_range_dat(f, bytes, hashes) {
        match r {
            Ok(d) => {
                let mut c = Component::new(Format::RangeDat, f.to_path_buf(), label);
                let model = ranges::model_from_script(&d.trailer)
                    .or_else(|| script_model.map(str::to_owned));
                c.replaces.extend(model);
                c.notes.push(format!(
                    "{}: {} ranges of levels.rpf",
                    d.magic,
                    d.ranges.len()
                ));
                if let Some(first) = text::filled_lines(&d.trailer).next() {
                    c.notes.push(first.trim().to_owned());
                }
                c.changes = ONLY_RANGES;
                c.ranges = d.ranges;
                pack.components.push(c);
            }
            Err(e) => pack.errors.push(PackError::unread(f, e)),
        }
    } else if let Some(r) = ranges::read_bare_ranges(f, bytes, bare_target(f, scripts), hashes) {
        match r {
            Ok(ranges) => {
                let mut c = Component::new(Format::RangeDat, f.to_path_buf(), label);
                c.replaces.extend(script_model.map(str::to_owned));
                c.notes.push(format!(
                    "{} ranges of {} (file named by the installer script)",
                    ranges.len(),
                    ranges[0].file
                ));
                c.changes = ONLY_RANGES;
                c.ranges = ranges;
                pack.components.push(c);
            }
            Err(e) => pack.errors.push(PackError::unread(f, e)),
        }
    }
}

/// `<decimal offset>.<before>` and `<offset>.<after>` of the same size (RDTK's M1000RR
/// `luzes/75268529648.antes` + `.bmw`): the stock bytes and the pack's. The archive is the one the
/// pack's scripts name most; the before file is told by its name (`antes`, `before`, `orig`, `stock`).
pub(super) fn read_before_after(fs: &dyn Files, pack: &mut Pack, files: &[PathBuf], scripts: &str) {
    const BEFORE: [&str; 6] = ["antes", "before", "orig", "original", "stock", "vanilla"];
    let mut by_block: BTreeMap<(PathBuf, u64), Vec<&PathBuf>> = BTreeMap::new();
    for f in files {
        let Some(stem) = f.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if let (Ok(off), Some(dir)) = (stem.parse::<u64>(), f.parent()) {
            by_block
                .entry((dir.to_path_buf(), off))
                .or_default()
                .push(f);
        }
    }
    let mut groups: BTreeMap<PathBuf, Vec<Range>> = BTreeMap::new();
    for ((dir, offset), fs_) in by_block {
        let [a, b] = fs_[..] else { continue };
        let (before, after) = if BEFORE.contains(&ext(a).as_str()) {
            (a, b)
        } else if BEFORE.contains(&ext(b).as_str()) {
            (b, a)
        } else {
            continue;
        };
        let (Ok(old), Ok(len)) = (fs.read(before), fs.meta(after).map(|m| m.len)) else {
            continue;
        };
        if old.len() as u64 != len || len == 0 || len > MAX_SNIFF {
            continue;
        }
        groups.entry(dir).or_default().push(Range {
            file: String::new(),
            offset,
            len,
            raw: true,
            old_sha256: Some(sha2::Sha256::digest(&old).into()),
            new_sha256: None,
            file_stock: None,
            table: false,
            aspects: Aspects::ALL,
            data: ir::DataRef {
                path: after.clone(),
                offset: 0,
                len,
                zlib: false,
                xor: false,
            },
        });
    }
    if groups.is_empty() {
        return;
    }
    let Some(archive) = xor_delta::archive_of(scripts) else {
        return pack.errors.push(PackError::NoBlockArchive);
    };
    for (dir, mut ranges) in groups {
        for r in &mut ranges {
            r.file.clone_from(&archive);
        }
        let mut c = Component::new(
            Format::BeforeAfter,
            dir.clone(),
            folder_label(pack, &dir.join("x")),
        );
        c.notes.push(format!(
            "{} blocks of {archive}, each checked against the stock bytes it ships",
            ranges.len()
        ));
        c.ranges = ranges;
        pack.components.push(c);
    }
}

/// Files bigger than this are never read whole to sniff them.
const MAX_SNIFF: u64 = 512 << 20;
