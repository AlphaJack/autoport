//! Changed tables as byte ranges of the title's archives, for hosts without vise-vfs.
//!
//! Each changed chunk is recompressed into its stock stored + pad bytes, so the archive's index
//! stays as it is. FORMATS.md -> "Whole tables as byte ranges".

use std::fmt;
use std::io::{self, Write as _};
use std::num::NonZeroU64;

type R<T> = Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    /// The stream is longer than its room.
    TooLong { len: usize, size: usize },
    /// No mix of empty blocks fills the gap.
    Gap(usize),
    /// The compressor failed.
    Compress(io::Error),
    /// Not even zopfli's stream fits.
    NoRoom {
        len: usize,
        zopfli: usize,
        stored: usize,
        pad: usize,
        error: Box<Self>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong { len, size } => write!(f, "{len} bytes do not fit in {size}"),
            Self::Gap(gap) => write!(f, "a gap of {gap} bytes can't be filled with empty blocks"),
            Self::Compress(e) => write!(f, "{e}"),
            Self::NoRoom {
                len,
                zopfli,
                stored,
                pad,
                error,
            } => write!(
                f,
                "{len} bytes recompress to {zopfli} (zopfli), room is {stored} + {pad}: {error}"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// Zopfli passes for a chunk that zlib's best level does not fit.
const ZOPFLI_PASSES: u64 = 15;

/// An empty non-final stored deflate block.
const STORED_BLOCK: &[u8] = b"\x00\x00\x00\xff\xff";
/// An empty non-final fixed deflate block, then an empty stored one.
const FIXED_BLOCKS: &[u8] = b"\x02\x00\x00\x00\xff\xff";

/// `stream` (zlib) made exactly `size` bytes.
///
/// Empty non-final deflate blocks go after its 2-byte header (stored ones of 5 bytes, a fixed one with a stored one of 6), so the header and Adler-32 stay
/// valid. Vehicle Forge `research/metadata_append.py` `pad_deflate`.
///
/// # Errors
/// The stream is longer than `size`, or the gap is one no mix of 5 and 6 makes (1-4, 7-9, 13, 14,
/// 19).
pub fn pad_zlib(stream: &[u8], size: usize) -> R<Vec<u8>> {
    let gap = size.checked_sub(stream.len()).ok_or(Error::TooLong {
        len: stream.len(),
        size,
    })?;
    let (stored, fixed) = (STORED_BLOCK.len(), FIXED_BLOCKS.len());
    // `stored` fixed pairs fill what `fixed` stored blocks do, so fewer pairs are always enough
    let six = (0..stored)
        .find(|six| gap >= fixed * six && (gap - fixed * six) % stored == 0)
        .ok_or(Error::Gap(gap))?;
    let (head, rest) = stream.split_at(2.min(stream.len()));
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(head);
    for _ in 0..(gap - fixed * six) / stored {
        out.extend_from_slice(STORED_BLOCK);
    }
    for _ in 0..six {
        out.extend_from_slice(FIXED_BLOCKS);
    }
    out.extend_from_slice(rest);
    Ok(out)
}

/// The room for an entry's stream: the bytes it stores, and the padding after them that the
/// title's reader inflates into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub stored: usize,
    pub pad: usize,
}

/// `data` as a zlib stream of exactly the stored bytes of `room`, else of them and the padding:
/// zlib's best level first, zopfli when that does not fit.
///
/// # Errors
/// Neither fits.
pub fn zlib_into(data: &[u8], room: Room) -> R<Vec<u8>> {
    let Room { stored, pad } = room;
    let fit = |z: &[u8]| pad_zlib(z, stored).or_else(|_| pad_zlib(z, stored + pad));
    let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    e.write_all(data).map_err(Error::Compress)?;
    let best = e.finish().map_err(Error::Compress)?;
    if let Ok(z) = fit(&best) {
        return Ok(z);
    }
    let mut z = Vec::new();
    let options = zopfli::Options {
        iteration_count: NonZeroU64::new(ZOPFLI_PASSES).unwrap_or(NonZeroU64::MIN),
        ..zopfli::Options::default()
    };
    zopfli::compress(options, zopfli::Format::Zlib, data, &mut z).map_err(Error::Compress)?;
    fit(&z).map_err(|e| Error::NoRoom {
        len: data.len(),
        zopfli: z.len(),
        stored,
        pad,
        error: Box::new(e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Room = Room {
        stored: 100,
        pad: 16,
    };
    use std::io::Read as _;

    fn inflate(z: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(z)
            .read_to_end(&mut out)
            .unwrap();
        out
    }

    #[test]
    fn padded_streams_inflate_the_same() {
        let data: Vec<u8> = (0..5000u32)
            .map(|i| (i * 7 % 251).to_le_bytes()[0])
            .collect();
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
        e.write_all(&data).unwrap();
        let z = e.finish().unwrap();
        for gap in [0, 5, 6, 10, 11, 12, 15, 20, 21, 22, 23, 24, 25, 99] {
            let p = pad_zlib(&z, z.len() + gap).unwrap();
            assert_eq!(p.len(), z.len() + gap);
            assert_eq!(inflate(&p), data, "gap {gap}");
        }
        for gap in [1, 2, 3, 4, 7, 8, 9, 13, 14, 19] {
            assert!(pad_zlib(&z, z.len() + gap).is_err(), "gap {gap}");
        }
        assert!(pad_zlib(&z, z.len() - 1).is_err());
    }

    #[test]
    fn fits_stored_then_padding() {
        let data = vec![7u8; 4000];
        let z = zlib_into(&data, ROOM).unwrap();
        assert_eq!((z.len(), inflate(&z)), (100, data));
        // incompressible: no room (small, as zopfli is slow in a debug build)
        let noise: Vec<u8> = (0..300u32)
            .map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes()[2])
            .collect();
        assert!(zlib_into(&noise, ROOM).is_err());
    }
}
