//! The loose VI resource vise-vfs takes (`autoport_core::read::title::loose`).
//!
//! `RSC8`, a version byte, `1f 00 00`, the two size words as the archive's index stores them, then
//! the virtual and the physical section.

/// The head's bytes.
const HEAD: usize = 16;
const MAGIC: &[u8; 4] = b"RSC8";
/// Where the head holds the version, the bytes after it, and the two size words.
const VERSION_AT: usize = 4;
const TAIL_AT: usize = 5;
const SYSTEM_AT: usize = 8;
const GRAPHICS_AT: usize = 12;
/// The bytes after the version.
const TAIL: [u8; 3] = [0x1f, 0, 0];
/// The size bits of the system word; its top bit and low nibble are flags and the version.
const SYSTEM_SIZE: u32 = 0x7FFF_FFF0;
/// The size bits of the graphics word.
const GRAPHICS_SIZE: u32 = 0xFFFF_FFF0;
/// A section's length is a multiple of this.
const ALIGN: usize = 16;

/// A loose resource's two sections, and the head's words they came with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loose {
    pub version: u8,
    pub system: u32,
    pub graphics: u32,
    pub virtual_section: Vec<u8>,
    pub physical: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rsc8Error {
    /// The file does not start with an `RSC8` head.
    NoHead,
    /// The sizes the head states are not the file's.
    Size { stated: u64, actual: u64 },
    /// A section too large for its size word.
    TooLarge(usize),
}

impl std::fmt::Display for Rsc8Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoHead => write!(f, "no RSC8 head: not a loose VI resource"),
            Self::Size { stated, actual } => write!(
                f,
                "the RSC8 head states {stated} bytes of sections, the file holds {actual}"
            ),
            Self::TooLarge(n) => write!(f, "a section of {n} bytes is past what RSC8 states"),
        }
    }
}

impl std::error::Error for Rsc8Error {}

impl Loose {
    /// The sections of a loose resource.
    ///
    /// # Errors
    /// No `RSC8` head, or sizes that are not the file's.
    pub fn read(bytes: &[u8]) -> Result<Self, Rsc8Error> {
        let head = bytes.get(..HEAD).ok_or(Rsc8Error::NoHead)?;
        if !head.starts_with(MAGIC) || head[TAIL_AT..SYSTEM_AT] != TAIL {
            return Err(Rsc8Error::NoHead);
        }
        let word = |at: usize| {
            let mut w = [0u8; size_of::<u32>()];
            w.copy_from_slice(&head[at..at + size_of::<u32>()]);
            u32::from_le_bytes(w)
        };
        let (system, graphics) = (word(SYSTEM_AT), word(GRAPHICS_AT));
        let (v, p) = (
            (system & SYSTEM_SIZE) as usize,
            (graphics & GRAPHICS_SIZE) as usize,
        );
        let body = &bytes[HEAD..];
        if v + p != body.len() {
            return Err(Rsc8Error::Size {
                stated: (v + p) as u64,
                actual: body.len() as u64,
            });
        }
        Ok(Self {
            version: head[VERSION_AT],
            system,
            graphics,
            virtual_section: body[..v].to_vec(),
            physical: body[v..].to_vec(),
        })
    }

    /// The file, its size words stating the sections' lengths (padded to 16) with the flags and
    /// version nibbles it was read with.
    ///
    /// # Errors
    /// A section too large for its word.
    pub fn write(&self) -> Result<Vec<u8>, Rsc8Error> {
        let padded = |s: &[u8]| s.len().div_ceil(ALIGN) * ALIGN;
        let (v, p) = (padded(&self.virtual_section), padded(&self.physical));
        let size = |n: usize, mask: u32| {
            u32::try_from(n)
                .ok()
                .filter(|&w| w & !mask == 0)
                .ok_or(Rsc8Error::TooLarge(n))
        };
        let system = (self.system & !SYSTEM_SIZE) | size(v, SYSTEM_SIZE)?;
        let graphics = (self.graphics & !GRAPHICS_SIZE) | size(p, GRAPHICS_SIZE)?;
        let mut out = Vec::with_capacity(HEAD + v + p);
        out.extend_from_slice(MAGIC);
        out.push(self.version);
        out.extend_from_slice(&TAIL);
        out.extend_from_slice(&system.to_le_bytes());
        out.extend_from_slice(&graphics.to_le_bytes());
        for (section, len) in [(&self.virtual_section, v), (&self.physical, p)] {
            out.extend_from_slice(section);
            out.resize(out.len() + len - section.len(), 0);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_the_head() {
        let mut file = b"RSC8\x26\x1f\0\0".to_vec();
        file.extend_from_slice(&0x22u32.to_le_bytes());
        file.extend_from_slice(&0x16u32.to_le_bytes());
        file.extend_from_slice(&[7u8; 0x30]);
        let l = Loose::read(&file).unwrap();
        assert_eq!((l.virtual_section.len(), l.physical.len()), (0x20, 0x10));
        assert_eq!(l.write().unwrap(), file);
        let mut grown = l;
        grown.physical.push(1);
        let out = grown.write().unwrap();
        assert_eq!(&out[12..16], &0x26u32.to_le_bytes());
        assert_eq!(Loose::read(&out).unwrap().physical.len(), 0x20);
        assert_eq!(
            Loose::read(&file[..20]).unwrap_err(),
            Rsc8Error::Size {
                stated: 0x30,
                actual: 4
            }
        );
        assert_eq!(Loose::read(b"RSC7....").unwrap_err(), Rsc8Error::NoHead);
    }
}
