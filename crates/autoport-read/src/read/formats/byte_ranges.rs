//! A VISE package's byte ranges: `ranges/ranges.json` (`vise.byte_ranges.v1`; VISE
//! `plugins/vise-vfs/README.md`, "Byte ranges"), the format Autoport writes its own in
//! (`write/ranges.rs`).
//!
//! Each range's `data` file, below `ranges/`, replaces the bytes of the game file `file` from
//! `offset` on. vise-vfs rejects a manifest that does not parse, has a key it does not know or a
//! path it does not take, and skips one range whose data file is missing, empty or past 64 MiB, or
//! whose `expect` is not as long as its data.

use std::path::{Path, PathBuf};

use sha2::{Digest as _, Sha256};

use autoport_ir::ir::{Aspects, DataRef, Range};
use autoport_ir::names::{ByteRangesKey as Key, Name as _};
use autoport_ir::text::{HEX, hex_bytes, hex32, len_u64};
use autoport_ir::vise::ranges::{MAX_DATA, SCHEMA, check};

/// The longest `expect`, in bytes.
const MAX_EXPECT: usize = 4096;
/// How a hex `offset` starts.
const HEX_PREFIX: &str = "0x";

/// Why vise-vfs rejects a `ranges.json` whole.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not JSON: {0}")]
    Json(#[source] serde_json::Error),
    #[error("schema is not {SCHEMA}")]
    Schema,
    #[error("unknown key {0}")]
    Key(String),
    #[error("no list of ranges")]
    NoRanges,
    #[error("ranges[{0}]: no {1}")]
    Missing(usize, Key),
    #[error("ranges[{0}]: {1} is not a path vise-vfs takes")]
    Path(usize, String),
    #[error("ranges[{0}]: offset is not a number")]
    Offset(usize),
    #[error("ranges[{0}]: {1} is not hex")]
    Hex(usize, Key),
}

/// Why vise-vfs skips one range.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Skip {
    #[error("ranges[{0}]: its data file {1} is missing, empty or past 64 MiB")]
    Data(usize, String),
    #[error("ranges[{0}]: its expect is past 4096 bytes or not as long as its data")]
    Expect(usize),
}

/// A `ranges.json`'s ranges, and those vise-vfs skips.
#[derive(Debug, Default)]
pub struct Ranges {
    pub ranges: Vec<Range>,
    pub skipped: Vec<Skip>,
}

/// Reads `text`, the `ranges.json` of the folder `dir`; `len_of` gives a data file's size (`None`:
/// not there).
///
/// # Errors
/// What vise-vfs rejects the manifest for ([`Error`]).
pub fn read(
    text: &str,
    dir: &Path,
    len_of: impl Fn(&Path) -> Option<u64>,
) -> Result<Ranges, Error> {
    let json: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(Error::Json)?;
    let top = json.as_object().ok_or(Error::NoRanges)?;
    known(top)?;
    if top
        .get(Key::Schema.as_str())
        .and_then(serde_json::Value::as_str)
        != Some(SCHEMA)
    {
        return Err(Error::Schema);
    }
    let list = (top.get(Key::Ranges.as_str()))
        .and_then(serde_json::Value::as_array)
        .ok_or(Error::NoRanges)?;
    let mut out = Ranges::default();
    for (i, r) in list.iter().enumerate() {
        let r = r.as_object().ok_or(Error::Missing(i, Key::File))?;
        known(r)?;
        let text = |k: Key| {
            r.get(k.as_str())
                .and_then(serde_json::Value::as_str)
                .ok_or(Error::Missing(i, k))
        };
        let file = text(Key::File)?.replace('\\', "/");
        let data = text(Key::Data)?;
        for p in [file.as_str(), data] {
            check(p).map_err(|_| Error::Path(i, p.to_owned()))?;
        }
        let offset = r
            .get(Key::Offset.as_str())
            .ok_or(Error::Missing(i, Key::Offset))
            .and_then(|v| offset_of(v).ok_or(Error::Offset(i)))?;
        let path = in_dir(dir, data);
        let Some(len) = len_of(&path).filter(|&n| n > 0 && n <= len_u64(MAX_DATA)) else {
            out.skipped.push(Skip::Data(i, data.to_owned()));
            continue;
        };
        let expect = match r.get(Key::Expect.as_str()) {
            Some(v) => Some(expected(v).ok_or(Error::Hex(i, Key::Expect))?),
            None => None,
        };
        let old_sha256 = match (expect, r.get(Key::ExpectSha256.as_str())) {
            (Some(e), _) if e.len() > MAX_EXPECT || len_u64(e.len()) != len => {
                out.skipped.push(Skip::Expect(i));
                continue;
            }
            (Some(e), _) => Some(Sha256::digest(&e).into()),
            (None, Some(v)) => Some(
                v.as_str()
                    .and_then(hex32)
                    .ok_or(Error::Hex(i, Key::ExpectSha256))?,
            ),
            (None, None) => None,
        };
        out.ranges.push(Range {
            file,
            offset,
            len,
            raw: true,
            old_sha256,
            new_sha256: None,
            file_stock: None,
            data: DataRef {
                path,
                offset: 0,
                len,
                zlib: false,
                xor: false,
            },
            table: false,
            aspects: Aspects::ALL,
        });
    }
    Ok(out)
}

/// An error for the first key of `object` that is not one of the manifest's.
fn known(object: &serde_json::Map<String, serde_json::Value>) -> Result<(), Error> {
    match object.keys().find(|k| Key::of(k).is_none()) {
        Some(k) => Err(Error::Key(k.clone())),
        None => Ok(()),
    }
}

/// An `offset`: a non-negative integer, or a string of a decimal or `0x` hex number.
fn offset_of(v: &serde_json::Value) -> Option<u64> {
    if let Some(n) = v.as_u64() {
        return Some(n);
    }
    let s = v.as_str()?.trim();
    match s.strip_prefix(HEX_PREFIX) {
        Some(hex) => u64::from_str_radix(hex, HEX).ok(),
        None => s.parse().ok(),
    }
}

/// The bytes of an `expect`: hex, spaces between bytes allowed.
fn expected(v: &serde_json::Value) -> Option<Vec<u8>> {
    let digits: String = v.as_str()?.split_whitespace().collect();
    hex_bytes(&digits)
}

/// The file `rel` (`/` or `\` between its parts) below `dir`.
fn in_dir(dir: &Path, rel: &str) -> PathBuf {
    rel.split(['/', '\\'])
        .fold(dir.to_path_buf(), |p, part| p.join(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both forms of a range, and what vise-vfs skips or rejects.
    #[test]
    fn reads_ranges_as_vise_vfs_takes_them() {
        let dir = Path::new("ranges");
        let text = r#"{"schema":"vise.byte_ranges.v1","description":"x","ranges":[
            {"file":"x64\\audio\\sfx\\RESIDENT.rpf","offset":"0x1F400","data":"a.bin","expect":"52 50 46 39"},
            {"file":"levels.rpf","offset":4096,"data":"entries/0001.bin","note":"n",
             "expect_sha256":"0000000000000000000000000000000000000000000000000000000000000000"},
            {"file":"levels.rpf","offset":"12","data":"gone.bin"},
            {"file":"levels.rpf","offset":"12","data":"a.bin","expect":"00"}]}"#;
        let len_of = |p: &Path| {
            (p == dir.join("a.bin") || p == dir.join("entries").join("0001.bin")).then_some(4)
        };
        let got = read(text, dir, len_of).unwrap();
        let r = &got.ranges;
        assert_eq!(r.len(), 2);
        assert_eq!(
            (r[0].file.as_str(), r[0].offset, r[0].len),
            ("x64/audio/sfx/RESIDENT.rpf", 0x1f400, 4)
        );
        assert_eq!(r[0].old_sha256, Some(Sha256::digest(b"RPF9").into()));
        assert_eq!(r[1].data.path, dir.join("entries").join("0001.bin"));
        assert_eq!((r[1].offset, r[1].old_sha256), (4096, Some([0; 32])));
        assert_eq!(
            got.skipped,
            [Skip::Data(2, "gone.bin".into()), Skip::Expect(3)]
        );

        let rejected = |t: &str| read(t, dir, len_of).unwrap_err().to_string();
        assert!(
            rejected(r#"{"schema":"vise.byte_ranges.v1","ranges":[],"x":1}"#).contains("key x")
        );
        assert!(rejected(r#"{"schema":"v2","ranges":[]}"#).contains("schema"));
        let pool = r#"{"schema":"vise.byte_ranges.v1","ranges":[
            {"file":"data/ttdb/a.ttpf","offset":0,"data":"a.bin"}]}"#;
        assert!(rejected(pool).contains("a.ttpf"));
        let up = r#"{"schema":"vise.byte_ranges.v1","ranges":[
            {"file":"levels.rpf","offset":0,"data":"../a.bin"}]}"#;
        assert!(rejected(up).contains("../a.bin"));
    }
}
