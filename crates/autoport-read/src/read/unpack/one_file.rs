//! VI Car Studio's one-file mod (VICS `app/VICarStudio/Services/ModExport.cs`, `Pack`): a loader
//! binary (a `.dll` for the Windows launchers, then vicerpf's `vicerpf.exe`; a `.so` for `PengVIn`),
//! then a gzip stream, then a trailer at the file's end. The stream is `vcs1`, then entries, each
//! an i32 name length, the name, a u64 time, a u64 size and the bytes, ending with a name length
//! of 0. The trailer is `VCSDLL01` and five u64s (version, the builder's place and size, the
//! stream's place and length) or `VCSCAR01` and two (the stream's place and length); the stream
//! ends where the trailer starts (`PengVIn` `loader/src/carried.rs`).
//!
//! Only the file's end and the stream are read: the binaries are never loaded. Of the entries, only
//! those below `mod/` are written, the mod's `vicerpf-mod.json` and its files; the rest (vicerpf's
//! own binary on a `.so`, the licences, a readme) are read past.

use std::io::{self, BufReader, Read, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};

use super::entry_name::checked;
use super::{Error, MAX_ENTRIES, Total};
use autoport_ir::files::{Files, Sink};

/// The trailer of a `.dll`: its mark, then five u64s.
const DLL: Trailer = Trailer {
    mark: b"VCSDLL01",
    words: 5,
};
/// The trailer of a `.so`: its mark, then two u64s.
const CAR: Trailer = Trailer {
    mark: b"VCSCAR01",
    words: 2,
};
/// Bytes of a u64 of the trailer and the entries.
const WORD: usize = size_of::<u64>();
/// What the stream starts with.
const MAGIC: &[u8; 4] = b"vcs1";
/// The folder of the stream that holds the mod.
const MOD: &str = "mod/";
/// The longest entry name the loader takes (`carried.rs`).
const MAX_NAME: usize = 4096;

/// A trailer's form: its mark and how many u64s follow it, the last two the stream's place and
/// length.
struct Trailer {
    mark: &'static [u8],
    words: usize,
}

impl Trailer {
    /// Its length in bytes.
    const fn len(&self) -> usize {
        self.mark.len() + self.words * WORD
    }
}

/// Where the gzip stream lies in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stream {
    at: u64,
    len: u64,
}

/// The stream of the file `path` of `len` bytes, when it ends with a trailer that places the
/// stream right before itself.
pub(super) fn stream(files: &dyn Files, path: &Path, len: u64) -> Option<Stream> {
    [DLL, CAR].into_iter().find_map(|t| {
        let trailer = u64::try_from(t.len()).ok()?;
        let start = len.checked_sub(trailer)?;
        let b = files.read_at(path, start, t.len()).ok()?;
        let word = |i: usize| {
            let at = t.mark.len() + i * WORD;
            Some(u64::from_le_bytes(b.get(at..at + WORD)?.try_into().ok()?))
        };
        let s = Stream {
            at: word(t.words - 2)?,
            len: word(t.words - 1)?,
        };
        (b.starts_with(t.mark) && s.at.checked_add(s.len) == Some(start)).then_some(s)
    })
}

/// The `mod/` entries of the one-file mod `path`, each into `sink` at its name.
///
/// # Errors
/// No trailer, a stream that is not the loader's, an unsafe, damaged or cut entry, too many
/// entries or bytes, or `sink`'s error.
pub(super) fn unpack(files: &dyn Files, path: &Path, sink: &mut dyn Sink) -> Result<(), Error> {
    let len = files.meta(path)?.len;
    let s = stream(files, path, len).ok_or(Error::NotArchive)?;
    let mut file = files.open(path)?;
    file.seek(SeekFrom::Start(s.at))?;
    let mut z = flate2::read::GzDecoder::new(BufReader::new(file.take(s.len)));
    let mut magic = [0u8; MAGIC.len()];
    z.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(Error::OneFileMagic);
    }
    let mut total = Total::default();
    for _ in 0..MAX_ENTRIES {
        let Some((name, size)) = head(&mut z)? else {
            return Ok(());
        };
        let mut body = Read::take(&mut z, size.min(total.room() + 1));
        if name.strip_prefix(MOD).is_some_and(|rest| !rest.is_empty()) {
            let rel = checked(&name, PathBuf::from(&name))?;
            total.file(sink, &rel, &name, &mut body)?;
        } else {
            let n = io::copy(&mut body, &mut io::sink())?;
            total.add(n)?;
        }
        if body.limit() > 0 {
            return Err(Error::OneFileShort(name));
        }
    }
    Err(Error::Entries)
}

/// An entry's name and size; `None` at the name length of 0 that ends them.
fn head(z: &mut impl Read) -> Result<Option<(String, u64)>, Error> {
    let mut n = [0u8; size_of::<u32>()];
    z.read_exact(&mut n)?;
    let n = usize::try_from(u32::from_le_bytes(n)).map_err(|_| Error::OneFileName)?;
    if n == 0 {
        return Ok(None);
    }
    if n > MAX_NAME {
        return Err(Error::OneFileName);
    }
    let mut name = vec![0u8; n];
    z.read_exact(&mut name)?;
    let name = String::from_utf8(name).map_err(|_| Error::OneFileName)?;
    if name.contains('\\') {
        return Err(Error::UnsafeName(name));
    }
    let mut words = [0u8; 2 * WORD];
    z.read_exact(&mut words)?;
    let (_time, size) = words.split_at(WORD);
    let size = u64::from_le_bytes(size.try_into().map_err(|_| Error::OneFileName)?);
    Ok(Some((name, size)))
}
