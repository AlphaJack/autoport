//! `patches.txt` (`VIda` LARP, vodka-carpacks): files that replace chunks of the game's resources.
//!
//! Layout: `FORMATS.md`, "Patch list". A resource is rebuilt from the game's own copy with
//! those chunks replaced, and handed to vise-vfs as a loose file.

use std::path::Path;

use crate::files::Files;
use std::{fmt, io};

use super::text;
use crate::model::{DataRef, Range};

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
    /// The stock data is not as long as its chunks.
    StockSize {
        stock: usize,
        chunks: u64,
    },
    /// A piece names a chunk the resource does not have.
    NoChunk(usize),
    /// A piece is not its chunk's size.
    ChunkSize {
        chunk: usize,
        size: u32,
        piece: usize,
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
            Self::StockSize { stock, chunks } => {
                write!(f, "stock data is {stock} bytes, its chunks {chunks}")
            }
            Self::NoChunk(k) => write!(f, "no chunk {k}"),
            Self::ChunkSize { chunk, size, piece } => {
                write!(f, "chunk {chunk} is {size} bytes, the pack's {piece}")
            }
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

/// The decoded `stock` data of a resource whose chunks have `sizes`, with `pieces` (chunk index,
/// decoded bytes) in place of those chunks.
///
/// # Errors
/// The sizes do not add up, or a piece is not its chunk's size.
pub fn put_chunks(
    stock: &[u8],
    sizes: &[u32],
    pieces: &[(usize, &[u8])],
) -> Result<Vec<u8>, Error> {
    let total: u64 = sizes.iter().map(|&s| u64::from(s)).sum();
    if stock.len() as u64 != total {
        return Err(Error::StockSize {
            stock: stock.len(),
            chunks: total,
        });
    }
    let mut out = stock.to_vec();
    for &(k, bytes) in pieces {
        let size = *sizes.get(k).ok_or(Error::NoChunk(k))?;
        if bytes.len() as u64 != u64::from(size) {
            return Err(Error::ChunkSize {
                chunk: k,
                size,
                piece: bytes.len(),
            });
        }
        let at = sizes[..k].iter().map(|&s| s as usize).sum::<usize>();
        out[at..at + bytes.len()].copy_from_slice(bytes);
    }
    Ok(out)
}

/// The name of the resource with key `key`.
///
/// It is a stock model name (`<model>`, `_hi`, `_mid`, `_lo`), else a leading `_`-separated part of
/// one of the pack's file names, with or without those suffixes (`elegy_aerial_histr_01_1139c4ed80`
/// -> `elegy_aerial_histr_01_hi`), whichever hashes to `key`.
#[must_use]
pub fn resource_name<'a>(key: u64, stems: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let hit = |n: &str| crate::hash::name_hash(n) == key;
    for model in crate::read::stock::models() {
        for suffix in ["", "_hi", "_mid", "_lo"] {
            let n = format!("{model}{suffix}");
            if hit(&n) {
                return Some(n);
            }
        }
    }
    for stem in stems {
        let stem = stem.to_ascii_lowercase();
        let mut cut = stem.len();
        loop {
            for suffix in ["", "_hi", "_mid", "_lo"] {
                let n = format!("{}{suffix}", &stem[..cut]);
                if hit(&n) {
                    return Some(n);
                }
            }
            match stem[..cut].rfind('_') {
                Some(i) => cut = i,
                None => break,
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puts_chunks() {
        let stock: Vec<u8> = (0..96u8).collect();
        let piece = [0xAAu8; 32];
        let out = put_chunks(&stock, &[48, 32, 16], &[(1, &piece)]).unwrap();
        assert_eq!(out[..48], stock[..48]);
        assert_eq!(out[48..80], piece);
        assert_eq!(out[80..], stock[80..]);
        assert!(put_chunks(&stock, &[48, 32, 16], &[(1, &piece[..16])]).is_err());
        assert!(put_chunks(&stock[..90], &[48, 32, 16], &[]).is_err());
    }

    #[test]
    fn names_resources() {
        let key = crate::hash::name_hash;
        assert_eq!(
            resource_name(key("elegy_hi"), []).as_deref(),
            Some("elegy_hi")
        );
        assert_eq!(
            resource_name(
                key("elegy_aerial_histr_01"),
                ["elegy_aerial_histr_01_1139c4dd80"]
            )
            .as_deref(),
            Some("elegy_aerial_histr_01")
        );
        assert_eq!(
            resource_name(key("nothing_known"), ["levels_10d51bd010"]),
            None
        );
    }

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
