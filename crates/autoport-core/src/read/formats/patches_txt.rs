//! `patches.txt` (`VIda` LARP, vodka-carpacks): files that replace chunks of the game's resources.
//!
//! Layout: `FORMATS.md`, "Patch list". A resource is rebuilt from the game's own copy with
//! those chunks replaced, and handed to vise-vfs as a loose file.

use std::path::Path;

use crate::files::Files;
use std::{fmt, io};

use crate::ir::{DataRef, Range};
use crate::text;

/// Why a `patches.txt` does not read, or its chunks do not go back into a resource. `line` counts
/// from 1.
/// The list's file name.
pub const LIST: &str = "patches.txt";

#[derive(Debug)]
pub enum Error {
    /// A line has not 4 tab-separated columns.
    Columns {
        line: usize,
    },
    Offset {
        line: usize,
    },
    Size {
        line: usize,
    },
    /// A listed file leaves the pack's folder.
    UnsafeName {
        line: usize,
        file: String,
    },
    File {
        line: usize,
        rel: String,
        source: io::Error,
    },
    /// A listed file has another size.
    FileSize {
        line: usize,
        rel: String,
        have: u64,
        size: u64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Columns { line } => write!(f, "line {line}: expected 4 tab-separated columns"),
            Self::Offset { line } => write!(f, "line {line}: bad offset"),
            Self::Size { line } => write!(f, "line {line}: bad size"),
            Self::UnsafeName { line, file } => write!(f, "line {line}: unsafe file name {file}"),
            Self::File { line, rel, source } => write!(f, "line {line}: {rel}: {source}"),
            Self::FileSize {
                line,
                rel,
                have,
                size,
            } => write!(f, "line {line}: {rel} is {have} bytes, listed as {size}"),
        }
    }
}

impl std::error::Error for Error {}

/// Ranges of a `patches.txt` in `dir`; each listed file must exist with the listed size.
///
/// # Errors
/// A line that does not parse, an unsafe file name, or a file of another size.
pub fn read(files: &dyn Files, dir: &Path, text: &str) -> Result<Vec<Range>, Error> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let number = n + 1;
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let [archive, offset, size, file] = cols[..] else {
            return Err(Error::Columns { line: number });
        };
        let offset = parse_num(offset).ok_or(Error::Offset { line: number })?;
        let size = parse_num(size).ok_or(Error::Size { line: number })?;
        let rel = file.trim().replace('\\', "/");
        if rel.split('/').any(|p| p == ".." || p.is_empty()) {
            return Err(Error::UnsafeName {
                line: number,
                file: file.to_owned(),
            });
        }
        let path = dir.join(&rel);
        let have = match files.meta(&path) {
            Ok(m) => m.len,
            Err(source) => {
                return Err(Error::File {
                    line: number,
                    rel,
                    source,
                });
            }
        };
        if have != size {
            return Err(Error::FileSize {
                line: number,
                rel,
                have,
                size,
            });
        }
        out.push(Range {
            file: archive.trim().replace('\\', "/").to_ascii_lowercase(),
            offset,
            len: size,
            raw: false,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: false,
            data: DataRef {
                path,
                offset: 0,
                len: size,
                zlib: false,
                xor: false,
            },
        });
    }
    Ok(out)
}

fn parse_num(s: &str) -> Option<u64> {
    let s = s.trim();
    match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(hex) => u64::from_str_radix(hex, text::HEX).ok(),
        None => s.parse().ok(),
    }
}

/// The stock model of `VIda` resource files: `elegy_hi_cpu0_r34.bin` -> `elegy`.
#[must_use]
pub fn model_from_files(ranges: &[Range]) -> Option<String> {
    ranges.iter().find_map(|r| {
        let name = r.data.path.file_name()?.to_str()?;
        let at = name
            .find("_hi_")
            .or_else(|| name.find("_mid_"))
            .or_else(|| name.find("_lo_"))?;
        Some(name[..at].to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lines() {
        let files = crate::files::Memory::new();
        let dir = Path::new("p");
        files.put(&dir.join("car").join("elegy_hi_cpu0_r34.bin"), [0u8; 4]);
        let text = "# comment\r\nlevels.rpf\t0x1139f54010\t4\tcar\\elegy_hi_cpu0_r34.bin\r\n";
        let r = read(&files, dir, text).unwrap();
        assert_eq!(
            (r[0].file.as_str(), r[0].offset, r[0].len, r[0].raw),
            ("levels.rpf", 0x11_39f5_4010, 4, false)
        );
        assert_eq!(model_from_files(&r).as_deref(), Some("elegy"));
        assert!(read(&files, dir, "levels.rpf\t1\t5\tcar\\elegy_hi_cpu0_r34.bin").is_err());
        assert!(read(&files, dir, "levels.rpf\t1\t4\t..\\x").is_err());
    }
}
