//! Installer `.dat` files that already hold raw archive ranges: Kagasaki's range `.dat`
//! (`M4CYMOD1`, `REVUMOD1`, `GT3MOD01`, ...) and hazey's `AUTOPAK1` `car.dat`.
//!
//! Byte layouts: `FORMATS.md`, "Kagasaki byte ranges" and "AUTOPAK1".

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::ir::{DataRef, Range};
use crate::text::{self, SHA_LEN};

/// Largest record the installers accept.
const MAX_RECORD: u64 = 8_000_000;
/// Longest string read, in bytes.
const MAX_STRING: usize = 4096;
const MAX_COUNT: usize = 1_000_000;
/// Bytes of the magic both layouts start with (`M4CYMOD1`, `AUTOPAK1`).
const MAGIC_LEN: usize = 8;

/// Why a range `.dat` or an `AUTOPAK1` file does not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("cut short")]
    CutShort,
    /// A string's length is negative or too long.
    #[error("bad string length")]
    StringLength,
    /// A count is negative or too large.
    #[error("bad count")]
    Count,
    #[error("negative offset")]
    NegativeOffset,
    #[error("negative size")]
    NegativeSize,
    /// A record is empty or larger than the installers accept.
    #[error("record of {0} bytes")]
    RecordSize(u64),
    /// A record's size does not fit in memory.
    #[error("record too large")]
    RecordTooLarge,
    /// A record's data does not match its hash.
    #[error("record at 0x{offset:x} does not match its hash (damaged file)")]
    RecordHash { offset: u64 },
    /// The whole file does not match its hash.
    #[error("damaged file (hash does not match)")]
    FileHash,
    /// A record names a game file the list does not have.
    #[error("bad file index")]
    FileIndex,
    /// Bytes follow the last record.
    #[error("bytes after the last record")]
    TrailingBytes,
}

/// Whether a reader checks the hashes a file carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hashes {
    /// Each is checked.
    Check,
    /// None is: the file passed before (`crate::read::memo`), or a hash over the whole file passed.
    Trust,
}

struct Cursor<'a> {
    d: &'a [u8],
    at: usize,
    hashes: Hashes,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&e| e <= self.d.len())
            .ok_or(Error::CutShort)?;
        let s = &self.d[self.at..end];
        self.at = end;
        Ok(s)
    }
    fn i32(&mut self) -> Result<i32, Error> {
        let bytes = self
            .take(size_of::<i32>())?
            .try_into()
            .map_err(|_| Error::CutShort)?;
        Ok(i32::from_le_bytes(bytes))
    }
    fn i64(&mut self) -> Result<i64, Error> {
        let bytes = self
            .take(size_of::<i64>())?
            .try_into()
            .map_err(|_| Error::CutShort)?;
        Ok(i64::from_le_bytes(bytes))
    }
    fn sha(&mut self) -> Result<[u8; 32], Error> {
        self.take(SHA_LEN)?.try_into().map_err(|_| Error::CutShort)
    }
    fn string(&mut self) -> Result<String, Error> {
        let n = usize::try_from(self.i32()?).map_err(|_| Error::StringLength)?;
        if n > MAX_STRING {
            return Err(Error::StringLength);
        }
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    fn count(&mut self) -> Result<usize, Error> {
        let n = usize::try_from(self.i32()?).map_err(|_| Error::Count)?;
        if n > MAX_COUNT {
            return Err(Error::Count);
        }
        Ok(n)
    }
}

fn record(
    c: &mut Cursor<'_>,
    path: &Path,
    file: String,
    offset: i64,
    size: i32,
) -> Result<Range, Error> {
    let offset = u64::try_from(offset).map_err(|_| Error::NegativeOffset)?;
    let size = u64::try_from(size).map_err(|_| Error::NegativeSize)?;
    if size == 0 || size > MAX_RECORD {
        return Err(Error::RecordSize(size));
    }
    let old = c.sha()?;
    let new = c.sha()?;
    let at = c.at as u64;
    let data_len = usize::try_from(size).map_err(|_| Error::RecordTooLarge)?;
    let data = c.take(data_len)?;
    if c.hashes == Hashes::Check && Sha256::digest(data).as_slice() != new {
        return Err(Error::RecordHash { offset });
    }
    Ok(Range {
        file,
        offset,
        len: size,
        raw: true,
        old_sha256: Some(old),
        new_sha256: None,
        file_stock: None,
        table: false,
        data: DataRef {
            path: path.to_path_buf(),
            offset: at,
            len: size,
            zlib: false,
            xor: false,
        },
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeDat {
    pub magic: String,
    pub ranges: Vec<Range>,
    /// Text after the last record (the installers ignore it; Kagasaki puts the credits there).
    pub trailer: String,
}

/// A range `.dat`, or `None` when the file is not one.
#[must_use]
pub fn read_range_dat(
    path: &Path,
    bytes: &[u8],
    hashes: Hashes,
) -> Option<Result<RangeDat, Error>> {
    let magic = bytes.get(..MAGIC_LEN)?;
    if !magic.iter().all(u8::is_ascii_alphanumeric) || magic == b"AUTOPAK1" {
        return None;
    }
    let magic = String::from_utf8_lossy(magic).into_owned();
    let mut c = Cursor {
        d: bytes,
        at: MAGIC_LEN,
        hashes,
    };
    let count = c.count().ok()?;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let parsed = c.i64().and_then(|o| Ok((o, c.i32()?)));
        let r = parsed.and_then(|(o, s)| record(&mut c, path, "levels.rpf".into(), o, s));
        match r {
            Ok(r) => out.push(r),
            // A first record that does not parse: some other `.dat`, not ours.
            Err(_) if i == 0 => return None,
            Err(e) => return Some(Err(e)),
        }
    }
    let trailer = String::from_utf8_lossy(&bytes[c.at..]).trim().to_owned();
    Some(Ok(RangeDat {
        magic,
        ranges: out,
        trailer,
    }))
}

/// Records with no header, to the end of the file (Kagasaki's Ducati `.dat`).
///
/// The same records as [`read_range_dat`], for one game `file` the caller names. `None` when the
/// first record does not parse or match its hash: some other `.dat`.
#[must_use]
pub fn read_bare_ranges(
    path: &Path,
    bytes: &[u8],
    file: &str,
    hashes: Hashes,
) -> Option<Result<Vec<Range>, Error>> {
    let mut c = Cursor {
        d: bytes,
        at: 0,
        hashes,
    };
    let mut out = Vec::new();
    while c.at < bytes.len() {
        let parsed = c.i64().and_then(|o| Ok((o, c.i32()?)));
        match parsed.and_then(|(o, s)| record(&mut c, path, file.to_owned(), o, s)) {
            Ok(r) => out.push(r),
            Err(_) if out.is_empty() => return None,
            Err(e) => return Some(Err(e)),
        }
    }
    (!out.is_empty()).then_some(Ok(out))
}

/// What an `AUTOPAK1` file says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AutoPak {
    pub name: String,
    pub car: String,
    pub spawn: String,
    /// Game files and the sizes they must have.
    pub files: Vec<(String, u64)>,
    pub ranges: Vec<Range>,
}

#[must_use]
pub fn read_autopak(path: &Path, bytes: &[u8], hashes: Hashes) -> Option<Result<AutoPak, Error>> {
    if !bytes.starts_with(b"AUTOPAK1") {
        return None;
    }
    Some(autopak(path, bytes, hashes))
}

fn autopak(path: &Path, bytes: &[u8], hashes: Hashes) -> Result<AutoPak, Error> {
    let body = bytes.len().checked_sub(SHA_LEN).ok_or(Error::CutShort)?;
    // the whole file's hash covers every record: theirs need no second pass
    if hashes == Hashes::Check && Sha256::digest(&bytes[..body]).as_slice() != &bytes[body..] {
        return Err(Error::FileHash);
    }
    let mut c = Cursor {
        d: &bytes[..body],
        at: MAGIC_LEN,
        hashes: Hashes::Trust,
    };
    let name = c.string()?;
    let car = c.string()?;
    let spawn = c.string()?;
    let mut files = Vec::new();
    for _ in 0..c.count()? {
        let p = c.string()?.replace('\\', "/");
        let size = u64::try_from(c.i64()?).map_err(|_| Error::NegativeSize)?;
        files.push((p, size));
    }
    let mut ranges = Vec::new();
    for _ in 0..c.count()? {
        let fi = usize::try_from(c.i32()?).map_err(|_| Error::FileIndex)?;
        let file = files.get(fi).ok_or(Error::FileIndex)?.0.clone();
        let o = c.i64()?;
        let s = c.i32()?;
        ranges.push(record(&mut c, path, file, o, s)?);
    }
    if c.at != body {
        return Err(Error::TrailingBytes);
    }
    Ok(AutoPak {
        name,
        car,
        spawn,
        files,
        ranges,
    })
}

/// The stock model an installer script says it replaces: Kagasaki's scripts carry
/// `in place of the Cypher (cypher)` or `(spawn name: comet7)`.
#[must_use]
pub fn model_from_script(text: &str) -> Option<String> {
    for key in [
        "(spawn name: ",
        "(replaces ",
        "in place of the ",
        "game and spawn ",
    ] {
        if let Some(at) = text.find(key) {
            let rest = &text[at + key.len()..];
            let inner = if key.starts_with('(') {
                rest.split(')').next()?
            } else if key == "game and spawn " {
                rest.split(text::ends_name).next()?
            } else {
                rest.split('(').nth(1)?.split(')').next()?
            };
            let name = inner.trim();
            if text::is_name(name) {
                return Some(name.to_ascii_lowercase());
            }
        }
    }
    None
}

// Fixture builders for other modules' tests; other crates' tests take it too (`test-support`).
#[cfg(any(test, feature = "test-support"))]
#[doc(hidden)]
pub mod tests {
    #![cfg_attr(
        not(test),
        allow(
            dead_code,
            unused_imports,
            reason = "built without its tests for other crates' tests (`test-support`)"
        )
    )]
    #![allow(
        missing_debug_implementations,
        clippy::expect_used,
        clippy::missing_errors_doc,
        clippy::missing_panics_doc,
        clippy::must_use_candidate,
        clippy::panic,
        clippy::too_long_first_doc_paragraph,
        clippy::unwrap_used,
        clippy::wildcard_imports,
        reason = "test helpers: built for other crates' tests too (`test-support`), where clippy does not take them for tests"
    )]

    use super::*;

    pub fn range_dat(magic: [u8; 8], records: &[(i64, &[u8], [u8; 32])]) -> Vec<u8> {
        let mut v = magic.to_vec();
        v.extend(i32::try_from(records.len()).unwrap().to_le_bytes());
        for (off, data, old) in records {
            v.extend(off.to_le_bytes());
            v.extend(i32::try_from(data.len()).unwrap().to_le_bytes());
            v.extend(old);
            v.extend(Sha256::digest(data));
            v.extend(*data);
        }
        v
    }

    #[test]
    fn range_dat_parses_and_checks() {
        let d = range_dat(
            *b"M4CYMOD1",
            &[(0x10, b"abcd", [1; 32]), (0x40, b"xy", [2; 32])],
        );
        let mut with_credits = d.clone();
        with_credits.extend(b"\r\nBMW M4 (replaces cypher) v1.0\r\n");
        let RangeDat {
            magic,
            ranges: r,
            trailer,
        } = read_range_dat(Path::new("m4.dat"), &with_credits, Hashes::Check)
            .unwrap()
            .unwrap();
        assert_eq!(magic, "M4CYMOD1");
        assert_eq!(model_from_script(&trailer).as_deref(), Some("cypher"));
        assert_eq!(r.len(), 2);
        assert_eq!(
            (r[1].offset, r[1].len, r[1].old_sha256),
            (0x40, 2, Some([2; 32]))
        );
        assert_eq!(r[0].data.offset, 8 + 4 + 8 + 4 + 64);
        let mut flipped = d;
        let last = flipped.len() - 1;
        // The last byte of the last record's data.
        flipped[last] ^= 1;
        assert!(
            read_range_dat(Path::new("m4.dat"), &flipped, Hashes::Check)
                .unwrap()
                .is_err()
        );
        assert!(
            read_range_dat(Path::new("x.dat"), b"not a dat file at all", Hashes::Check).is_none()
        );
    }

    pub fn autopak_bytes() -> Vec<u8> {
        let s = |v: &mut Vec<u8>, t: &str| {
            v.extend(i32::try_from(t.len()).unwrap().to_le_bytes());
            v.extend(t.as_bytes());
        };
        let mut v = b"AUTOPAK1".to_vec();
        s(&mut v, "Porsche 911 GT3 RS");
        s(&mut v, "comet7");
        s(&mut v, "comet7");
        v.extend(1i32.to_le_bytes());
        s(&mut v, "levels.rpf");
        v.extend(1000i64.to_le_bytes());
        v.extend(1i32.to_le_bytes());
        v.extend(0i32.to_le_bytes());
        v.extend(16i64.to_le_bytes());
        v.extend(3i32.to_le_bytes());
        v.extend([7; 32]);
        v.extend(Sha256::digest(b"new"));
        v.extend(b"new");
        let h = Sha256::digest(&v);
        v.extend(h);
        v
    }

    #[test]
    fn autopak_parses() {
        let a = read_autopak(Path::new("car.dat"), &autopak_bytes(), Hashes::Check)
            .unwrap()
            .unwrap();
        assert_eq!(a.car, "comet7");
        assert_eq!(a.files, vec![("levels.rpf".into(), 1000)]);
        assert_eq!((a.ranges[0].offset, a.ranges[0].len), (16, 3));
    }

    #[test]
    fn script_model() {
        let m4 = "# BMW M4 Competition in place of the Cypher (cypher), game version 1.0.2.1";
        assert_eq!(model_from_script(m4).as_deref(), Some("cypher"));
        let gt3 = "# Porsche 911 GT3 for VI - replaces the Comet S2 (spawn name: comet7)";
        assert_eq!(model_from_script(gt3).as_deref(), Some("comet7"));
        assert_eq!(model_from_script("nothing here"), None);
    }

    #[test]
    fn bare_ranges_to_the_end() {
        let d = range_dat(
            *b"XXXXXXXX",
            &[(0x10, b"abcd", [1; 32]), (0x40, b"xy", [2; 32])],
        );
        let bare = &d[12..];
        let r = read_bare_ranges(Path::new("x.dat"), bare, "audio.rpf", Hashes::Check)
            .unwrap()
            .unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(
            (r[1].file.as_str(), r[1].offset, r[1].len),
            ("audio.rpf", 0x40, 2)
        );
        assert!(
            read_bare_ranges(
                Path::new("x.dat"),
                b"not ours at all, really",
                "levels.rpf",
                Hashes::Check
            )
            .is_none()
        );
        let mut broken = bare.to_vec();
        let last = broken.len() - 1;
        broken[last] ^= 1;
        assert!(
            read_bare_ranges(Path::new("x.dat"), &broken, "levels.rpf", Hashes::Check)
                .unwrap()
                .is_err()
        );
        assert_eq!(
            model_from_script("start the game and spawn lectro.").as_deref(),
            Some("lectro")
        );
    }
}
