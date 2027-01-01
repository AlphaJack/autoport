//! A resource's pack pieces put back into its stock data, chunk by chunk (a `patches.txt` pack's
//! decoded chunks, `read/formats/patches_txt.rs`).

use std::fmt;

/// Why a resource's pieces don't go back into it.
#[derive(Debug)]
pub enum PiecesError {
    /// The stock data is not as long as its chunks.
    StockSize { stock: usize, chunks: u64 },
    /// A piece names a chunk the resource does not have.
    NoChunk(usize),
    /// A piece is not its chunk's size.
    ChunkSize {
        chunk: usize,
        size: u32,
        piece: usize,
    },
}

impl fmt::Display for PiecesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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

impl std::error::Error for PiecesError {}

/// The decoded `stock` data of a resource whose chunks have `sizes`, with `pieces` (chunk index,
/// decoded bytes) in place of those chunks.
///
/// # Errors
/// The sizes do not add up, or a piece is not its chunk's size.
pub(super) fn put_chunks(
    stock: &[u8],
    sizes: &[u32],
    pieces: &[(usize, &[u8])],
) -> Result<Vec<u8>, PiecesError> {
    let total: u64 = sizes.iter().map(|&s| u64::from(s)).sum();
    if stock.len() as u64 != total {
        return Err(PiecesError::StockSize {
            stock: stock.len(),
            chunks: total,
        });
    }
    let mut out = stock.to_vec();
    for &(k, bytes) in pieces {
        let size = *sizes.get(k).ok_or(PiecesError::NoChunk(k))?;
        if bytes.len() as u64 != u64::from(size) {
            return Err(PiecesError::ChunkSize {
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
}
