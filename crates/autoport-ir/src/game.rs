//! The game's archives, read with vicerpf-core (keys from the game's own executable): which
//! resource a byte of an archive belongs to, and that resource's decoded data. Read-only.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use std::sync::Arc;

use vicerpf_core::exe::Exe;
use vicerpf_core::rpf::{Archive, Entry, Header, Source, needs};

use crate::files::{Files, Shared};

mod errors;
pub mod stock;
pub mod vehicles;
pub use errors::{Error, OpenError};

/// The executable that holds the archives' keys, in the game folder.
pub const EXE: &str = "game_scarlett_master.exe";

/// A data table's entry type (`.zmt`): data many cars share (the handling rows, what hazey's
/// loader calls light dots), not one car's model.
pub const TABLE: u8 = 11;

/// Archive levels looked through at most: archives nest a few, the bound only guards against a
/// malformed file.
const MAX_NESTING: usize = 8;
const U32: usize = size_of::<u32>();
/// Largest type taken as an audio metadata file's (`.dat<n>.rel`).
const MAX_REL_TYPE: u32 = 10_000;
/// A chunk codec: zlib.
#[doc(hidden)]
pub const ZLIB: u8 = 3;
/// The size bits of a resource's two size words.
const SYS_SIZE: u32 = 0x7FFF_FFF0;
const GFX_SIZE: u32 = 0xFFFF_FFF0;
/// A loose resource's header: magic, version, flags, then the two size words.
const LOOSE_MAGIC: &[u8] = b"RSC8";
const LOOSE_FLAGS: [u8; 3] = [0x1f, 0, 0];
const LOOSE_HEADER: usize = LOOSE_MAGIC.len() + 1 + LOOSE_FLAGS.len() + 2 * U32;
/// A version takes the low nibble of each size word.
const NIBBLE: u32 = 0xf;
const NIBBLE_BITS: u32 = 4;
/// Bytes of an entry of unknown type shown in the note that skips it.
#[doc(hidden)]
pub const HEAD_SHOWN: usize = 4;

/// Texture names entries list, by (key, type): [`Archives::lists`].
pub type Lists = BTreeMap<(u64, Option<u8>), Vec<u64>>;

/// The game's archives, opened as they are needed (nested ones too).
pub struct Archives {
    pub exe: Exe,
    files: Shared,
    dir: PathBuf,
    pub opened: Vec<Archive>,
    /// (file, where the archive starts in it) -> index in `opened`
    by_start: BTreeMap<(String, u64), usize>,
}

impl std::fmt::Debug for Archives {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Archives")
            .field("dir", &self.dir)
            .field("opened", &self.opened.len())
            .finish_non_exhaustive()
    }
}

/// What a byte of a game file belongs to.
#[derive(Debug, Clone)]
pub enum Hit {
    /// The stored bytes of `entry`, which start at `start` in the file.
    Entry {
        archive: usize,
        entry: Entry,
        start: u64,
    },
    /// An archive's header and index.
    Index { archive: usize },
}

/// Stored bytes of `e`'s chunks, padding included.
#[doc(hidden)]
#[must_use]
pub fn chunked(e: &Entry) -> u64 {
    e.chunks.iter().map(|c| u64::from(c.stored + c.pad)).sum()
}

/// The chunk of a resource that starts at a given byte of a game file.
#[derive(Debug, Clone)]
pub struct ChunkAt {
    pub archive: usize,
    pub entry: Entry,
    pub chunk: usize,
}

impl ChunkAt {
    /// Decoded sizes of the entry's chunks, in order.
    #[must_use]
    pub fn sizes(&self) -> Vec<u32> {
        self.entry.chunks.iter().map(|c| c.size).collect()
    }
}

impl Archives {
    /// The game in `dir`.
    ///
    /// # Errors
    /// No executable there, or vicerpf cannot read its keys.
    pub fn open(files: &dyn Files, dir: &Path) -> Result<Self, OpenError> {
        let path = find_game_file(files, dir, EXE).ok_or(OpenError::NoExe)?;
        let read = |off: u64, len: usize| -> anyhow::Result<Vec<u8>> {
            Ok(files.read_at(&path, off, len)?.into())
        };
        let exe = Exe::load_with(&read).map_err(|e| {
            OpenError::Exe(Arc::new(e.context(format!("reading {}", path.display()))))
        })?;
        Ok(Self {
            exe,
            files: files.shared(),
            dir: dir.to_path_buf(),
            opened: Vec::new(),
            by_start: BTreeMap::new(),
        })
    }

    /// The game in `dir`, read with `exe` (tests: a keyless one, for plaintext archives).
    #[doc(hidden)]
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn with_exe(files: &dyn Files, dir: &Path, exe: Exe) -> Self {
        Self {
            exe,
            files: files.shared(),
            dir: dir.to_path_buf(),
            opened: Vec::new(),
            by_start: BTreeMap::new(),
        }
    }

    /// The extension of entry type `ty` (`zft`, ...), from the executable's table.
    #[must_use]
    pub fn ext(&self, ty: u8) -> Option<&str> {
        self.exe.ext(ty)
    }

    fn archive(
        &mut self,
        file: &str,
        start: u64,
        parent: Option<(usize, &Entry)>,
    ) -> Result<usize, Error> {
        if let Some(&i) = self.by_start.get(&(file.to_owned(), start)) {
            return Ok(i);
        }
        let ar = match parent {
            None => {
                let path = find_game_file(&*self.files, &self.dir, file)
                    .ok_or_else(|| Error::NotFound(file.to_owned()))?;
                open_archive(&self.files, &self.exe, &path)
            }
            Some((p, e)) => self.opened[p].nested(&self.exe, e, &format!("{:016x}", e.name)),
        }
        .map_err(Error::Archive)?;
        self.opened.push(ar);
        let i = self.opened.len() - 1;
        self.by_start.insert((file.to_owned(), start), i);
        Ok(i)
    }

    /// What byte `offset` of `file` belongs to, looking inside nested archives: an entry's stored
    /// bytes, or the header and index of an archive.
    ///
    /// # Errors
    /// The file is no archive, or nothing is there.
    pub fn hit(&mut self, file: &str, offset: u64) -> Result<Hit, Error> {
        let mut at = self.archive(file, 0, None)?;
        for _ in 0..MAX_NESTING {
            let ar = &self.opened[at];
            let Some(e) = ar
                .entries
                .iter()
                .find(|e| (ar.base + e.offset..ar.base + e.offset + e.stored).contains(&offset))
                .cloned()
            else {
                if (ar.base..ar.base + u64::from(ar.header.toc_size())).contains(&offset) {
                    return Ok(Hit::Index { archive: at });
                }
                return Err(Error::Nothing {
                    file: file.to_owned(),
                    offset,
                });
            };
            let start = ar.base + e.offset;
            if e.ty == Some(0) && ar.is_archive(&e) {
                at = self.archive(file, start, Some((at, &e)))?;
                continue;
            }
            return Ok(Hit::Entry {
                archive: at,
                entry: e,
                start,
            });
        }
        Err(Error::TooDeep {
            file: file.to_owned(),
            offset,
        })
    }

    /// Where an untyped entry of `archive` is opened by path, when it is an audio metadata file:
    /// `<mount>/config/<name>.dat<n>.rel`, the form whose name hash is the entry's key. `<n>` is the
    /// file's first `u32` (its type, as in a `.dat151.rel`), `<name>` one of the names in the
    /// archive's manifest (an untyped text entry of `<group>:<name>:<kind>` lines), `<mount>` the
    /// game file's stem (`audio.rpf` -> `audio`). FORMATS.md -> "Sound banks".
    #[must_use]
    pub fn rel_path(&self, archive: usize, entry: &Entry, data: &[u8]) -> Option<String> {
        let n = u32::from_le_bytes(data.get(..U32)?.try_into().ok()?);
        let len = u32::from_le_bytes(data.get(U32..2 * U32)?.try_into().ok()?);
        if n == 0 || n >= MAX_REL_TYPE || len as usize > data.len() {
            return None;
        }
        let ar = &self.opened[archive];
        let mount = ar.label.split(['/', '.']).next()?;
        self.manifest_names(archive).into_iter().find_map(|name| {
            let rel = format!("config/{name}.dat{n}.rel");
            (crate::hash::name_hash(&rel) == entry.name).then(|| format!("{mount}/{rel}"))
        })
    }

    /// The middle field of every `<group>:<name>:<kind>` line in `archive`'s small untyped text
    /// entries.
    fn manifest_names(&self, archive: usize) -> Vec<String> {
        const MAX_MANIFEST: u64 = 64 << 10;
        let ar = &self.opened[archive];
        ar.entries
            .iter()
            .filter(|e| e.ty.is_none() && e.size <= MAX_MANIFEST)
            .filter_map(|e| String::from_utf8(ar.read(&self.exe, e).ok()?).ok())
            .flat_map(|text| {
                text.lines()
                    .filter_map(|l| manifest_name(l).map(str::to_owned))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The one entry of `file` named `key` (not an archive), in it or any archive nested in it:
    /// (archive, entry). Nested archives are told by their first bytes (`9FPR`).
    ///
    /// # Errors
    /// An archive does not open, or there is not exactly one such entry.
    pub fn find(&mut self, file: &str, key: u64) -> Result<(usize, Entry), Error> {
        let mut todo = vec![self.archive(file, 0, None)?];
        let mut found = Vec::new();
        while let Some(at) = todo.pop() {
            let entries = self.opened[at].entries.clone();
            for e in entries {
                if e.name == key && e.ty != Some(0) {
                    found.push((at, e.clone()));
                }
                if e.ty == Some(0) && self.opened[at].is_archive(&e) {
                    let start = self.opened[at].base + e.offset;
                    todo.push(self.archive(file, start, Some((at, &e)))?);
                }
            }
        }
        match found.len() {
            1 => Ok(found.remove(0)),
            count => Err(Error::Entries {
                file: file.to_owned(),
                count,
                key,
            }),
        }
    }

    /// The archive of `file`, or nested in it, whose header id is `id`.
    ///
    /// # Errors
    /// An archive does not open.
    pub fn archive_with_id(&mut self, file: &str, id: u64) -> Result<Option<usize>, Error> {
        let mut todo = vec![self.archive(file, 0, None)?];
        while let Some(at) = todo.pop() {
            if self.opened[at].header.id() == id {
                return Ok(Some(at));
            }
            for e in self.opened[at].entries.clone() {
                if e.ty == Some(0) && self.opened[at].is_archive(&e) {
                    let start = self.opened[at].base + e.offset;
                    todo.push(self.archive(file, start, Some((at, &e)))?);
                }
            }
        }
        Ok(None)
    }

    /// Every entry of `file` and of the archives nested in it, but the nested archives themselves:
    /// (archive, entry).
    ///
    /// # Errors
    /// An archive does not open.
    pub fn entries(&mut self, file: &str) -> Result<Vec<(usize, Entry)>, Error> {
        let mut todo = vec![self.archive(file, 0, None)?];
        let mut out = Vec::new();
        while let Some(at) = todo.pop() {
            for e in self.opened[at].entries.clone() {
                if e.ty == Some(0) && self.opened[at].is_archive(&e) {
                    let start = self.opened[at].base + e.offset;
                    todo.push(self.archive(file, start, Some((at, &e)))?);
                } else {
                    out.push((at, e));
                }
            }
        }
        Ok(out)
    }

    /// The decoded data of `entry` of `archive` (from [`Archives::find`]).
    ///
    /// # Errors
    /// The game's bytes do not decode.
    pub fn read_entry(&self, archive: usize, entry: &Entry) -> Result<Vec<u8>, Error> {
        self.opened[archive]
            .read(&self.exe, entry)
            .map_err(Error::Archive)
    }

    /// The texture names each entry of `archive` lists in its index (the game loads those with
    /// it), by (key, type); entries without a list are left out.
    ///
    /// # Errors
    /// The archive's index does not read again.
    pub fn lists(&self, archive: usize) -> Result<Lists, Error> {
        let ar = &self.opened[archive];
        let (toc, raws) = ar.raw_toc(&self.exe).map_err(Error::Archive)?;
        let lists = needs(&toc, &ar.header, &raws).map_err(Error::Archive)?;
        Ok(ar
            .entries
            .iter()
            .zip(lists)
            .filter_map(|(e, l)| Some(((e.name, e.ty), l?)))
            .collect())
    }

    /// The files the game is read from.
    #[must_use]
    pub fn files(&self) -> &dyn Files {
        &*self.files
    }

    /// The archive's name for messages (`levels.rpf/0123456789abcdef`).
    #[must_use]
    pub fn label(&self, archive: usize) -> &str {
        &self.opened[archive].label
    }

    /// The resource chunk whose stored bytes start at `offset` of `file`, looking inside nested
    /// archives.
    ///
    /// # Errors
    /// The file is no archive, or no chunk starts there (another game version).
    pub fn chunk_at(&mut self, file: &str, offset: u64) -> Result<ChunkAt, Error> {
        let Hit::Entry {
            archive,
            entry: e,
            start,
        } = self.hit(file, offset)?
        else {
            return Err(Error::Index {
                file: file.to_owned(),
                offset,
            });
        };
        let chunked = chunked(&e);
        let mut pos = start + e.stored.saturating_sub(chunked);
        for (k, c) in e.chunks.iter().enumerate() {
            if pos == offset {
                return Ok(ChunkAt {
                    archive,
                    entry: e,
                    chunk: k,
                });
            }
            pos += u64::from(c.stored + c.pad);
        }
        Err(Error::NotAChunk {
            file: file.to_owned(),
            offset,
            resource: e.name,
        })
    }

    /// The decoded data of the resource `at` belongs to.
    ///
    /// # Errors
    /// The game's bytes do not decode.
    pub fn read(&self, at: &ChunkAt) -> Result<Vec<u8>, Error> {
        self.opened[at.archive]
            .read(&self.exe, &at.entry)
            .map_err(Error::Archive)
    }

    /// The decoded data of `entry` of `archive` with `patches` (file offset, raw bytes) laid over
    /// its stored bytes, as the game would read them with the pack applied.
    ///
    /// # Errors
    /// The patched bytes do not decode with the entry's own chunk table.
    pub fn read_patched(
        &self,
        archive: usize,
        entry: &Entry,
        patches: Patches,
    ) -> Result<Vec<u8>, Error> {
        let ar = &self.opened[archive];
        let overlaid = Archive {
            path: ar.path.clone(),
            src: Arc::new(Overlay {
                inner: ar.src.clone(),
                patches,
            }),
            base: ar.base,
            label: ar.label.clone(),
            header: Header { raw: ar.header.raw },
            entries: Vec::new(),
            columns: Vec::new(),
            len: ar.len,
            toc_chunks: Vec::new(),
        };
        overlaid.read(&self.exe, entry).map_err(Error::Archive)
    }
}

/// The archive that is the whole file `path`, read through `files`.
///
/// # Errors
/// The file can't be read, or is no archive.
pub fn open_archive(files: &Shared, exe: &Exe, path: &Path) -> anyhow::Result<Archive> {
    let len = files.meta(path)?.len;
    let label = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let src = Arc::new(crate::files::Source {
        files: Arc::clone(files),
        path: path.to_path_buf(),
    });
    Archive::open_source(exe, src, path, 0, len, label)
}

/// `name` under `dir`, matching each part without case, as the game's files on Linux may be
/// named in any case.
#[must_use]
pub fn find_game_file(files: &dyn Files, dir: &Path, name: &str) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    for part in name.split('/').filter(|p| !p.is_empty()) {
        let direct = at.join(part);
        at = if files.exists(&direct) {
            direct
        } else {
            files.list(&at).ok()?.into_iter().find(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(part))
            })?
        };
    }
    Some(at)
}

/// The extension of an entry without a type column, from its first bytes: `audio.rpf`'s sound banks.
#[doc(hidden)]
#[must_use]
pub fn untyped_ext(data: &[u8]) -> Option<&'static str> {
    data.starts_with(b"ADAT").then_some("awc")
}

/// Bytes laid over a file: (file offset, bytes).
pub type Patches = Vec<(u64, Vec<u8>)>;

/// Bytes of `inner` with `patches` laid over them.
struct Overlay {
    inner: Arc<dyn Source>,
    patches: Patches,
}

impl Source for Overlay {
    fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        let mut b = self.inner.read_at(off, len)?;
        let end = off + len as u64;
        for (at, bytes) in &self.patches {
            let (from, to) = ((*at).max(off), (at + bytes.len() as u64).min(end));
            if from < to {
                #[expect(
                    clippy::expect_used,
                    reason = "all within `len` / `bytes.len()`, so they fit usize"
                )]
                let fit = |v: u64| usize::try_from(v).expect("within a buffer");
                let (dst, src, n) = (fit(from - off), fit(from - at), fit(to - from));
                b[dst..dst + n].copy_from_slice(&bytes[src..src + n]);
            }
        }
        Ok(b)
    }
}

/// `data` in place of `inner`'s bytes from `at` on: a game file with `OpenSix` Lite's data appended.
#[doc(hidden)]
pub struct Appended {
    pub inner: Arc<dyn Source>,
    pub at: u64,
    pub data: Arc<dyn Source>,
}

impl std::fmt::Debug for Appended {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Appended")
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

impl Source for Appended {
    fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        let end = off + len as u64;
        if end <= self.at {
            self.inner.read_at(off, len)
        } else if off >= self.at {
            self.data.read_at(off - self.at, len)
        } else {
            anyhow::bail!("0x{off:x}+0x{len:x} spans the start of the appended data")
        }
    }
}

/// Files read as one, one after the other.
#[doc(hidden)]
#[derive(Debug)]
pub struct Parts(pub(crate) Vec<(u64, crate::files::Source)>);

impl Parts {
    /// The files `paths` of `files`, one after the other.
    ///
    /// # Errors
    /// A file can't be read.
    #[doc(hidden)]
    pub fn new(files: &Shared, paths: &[PathBuf]) -> std::io::Result<Self> {
        let mut start = 0;
        let mut parts = Vec::new();
        for f in paths {
            parts.push((
                start,
                crate::files::Source {
                    files: Arc::clone(files),
                    path: f.clone(),
                },
            ));
            start += files.meta(f)?.len;
        }
        Ok(Self(parts))
    }
}

impl Source for Parts {
    fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        let mut at = off;
        let end = off + len as u64;
        for (i, (start, f)) in self.0.iter().enumerate() {
            let next = self.0.get(i + 1).map_or(u64::MAX, |p| p.0);
            if at >= next || at >= end {
                continue;
            }
            let n = usize::try_from(end.min(next) - at)?;
            out.extend(f.read_at(at - start, n)?);
            at += n as u64;
        }
        anyhow::ensure!(at == end, "0x{off:x}+0x{len:x} is past the appended data");
        Ok(out)
    }
}

/// The loose file vise-vfs takes for `entry` with decoded `data`.
///
/// A resource gets the header of the game's loose files: `RSC8`, the version (`(system & 15) << 4
/// | (graphics & 15)`, the low nibbles of its two size words), `1f 00 00`, then the two words as
/// the archive's index stores them. Other entries are their decoded bytes.
///
/// # Errors
/// The data is not the size the index gives the resource.
pub fn loose(entry: &Entry, data: &[u8]) -> Result<Vec<u8>, Error> {
    let Some(words) = entry.rsc else {
        return Ok(data.to_vec());
    };
    let size = resource_size(words);
    if size != data.len() as u64 {
        return Err(Error::LooseSize {
            key: entry.name,
            len: data.len(),
            size,
        });
    }
    Ok(with_loose_head(words, data))
}

/// The decoded size of a resource whose two size words (system, then graphics, as the archive's
/// index stores them) are `words`.
#[must_use]
pub fn resource_size(words: [u32; 2]) -> u64 {
    let [sys, gfx] = words;
    u64::from(sys & SYS_SIZE) + u64::from(gfx & GFX_SIZE)
}

/// `data`, a decoded resource of size words `words`, under the head of the game's loose files
/// ([`loose`]); its size is not checked.
#[must_use]
pub fn with_loose_head(words: [u32; 2], data: &[u8]) -> Vec<u8> {
    let [sys, gfx] = words;
    let version = u8::try_from(((sys & NIBBLE) << NIBBLE_BITS) | (gfx & NIBBLE)).unwrap_or(0);
    let mut out = Vec::with_capacity(LOOSE_HEADER + data.len());
    out.extend_from_slice(LOOSE_MAGIC);
    out.push(version);
    out.extend_from_slice(&LOOSE_FLAGS);
    out.extend_from_slice(&sys.to_le_bytes());
    out.extend_from_slice(&gfx.to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// `name` of a `<group>:<name>:<kind>` manifest line.
fn manifest_name(line: &str) -> Option<&str> {
    let mut f = line.trim().split(':');
    let _group = f.next()?;
    let name = f.next()?;
    let _kind = f.next()?;
    (f.next().is_none() && !name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use vicerpf_core::write::empty_archive_bytes;

    struct Bytes(Vec<u8>);
    impl Source for Bytes {
        fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
            let at = usize::try_from(off)?;
            let got = self.0.get(at..at.saturating_add(len));
            got.map(<[u8]>::to_vec)
                .ok_or_else(|| anyhow::anyhow!("past the end"))
        }
    }

    /// Found by fuzzing: an archive of no columns whose entry count is damaged reserved room for
    /// every entry it claims, terabytes, before reading one (fixed in the vendored vicerpf-core).
    #[test]
    fn an_archive_claiming_more_entries_than_bytes_is_refused() {
        let mut b = empty_archive_bytes(&[]);
        b[0x24..0x28].copy_from_slice(&u32::MAX.to_le_bytes());
        let len = b.len() as u64;
        let opened = Archive::open_source(
            &Exe::empty(),
            Arc::new(Bytes(b)),
            Path::new(""),
            0,
            len,
            String::new(),
        );
        assert!(opened.is_err());
    }

    /// Archives that panicked or reserved terabytes in the fuzz campaign (`fuzz/`, target `rpf`),
    /// minimized: narrow columns read past the table, chunk paddings past their size, sizes
    /// reserved whole (fixed in the vendored vicerpf-core). Each opens and reads to an error at worst.
    #[test]
    fn fuzzed_archives_read_without_a_panic() {
        let files: [&[u8]; 11] = [
            include_bytes!("game/fuzzed/crash-1.rpf"),
            include_bytes!("game/fuzzed/crash-2.rpf"),
            include_bytes!("game/fuzzed/crash-3.rpf"),
            include_bytes!("game/fuzzed/crash-4.rpf"),
            include_bytes!("game/fuzzed/crash-5.rpf"),
            include_bytes!("game/fuzzed/crash-6.rpf"),
            include_bytes!("game/fuzzed/crash-7.rpf"),
            include_bytes!("game/fuzzed/crash-8.rpf"),
            include_bytes!("game/fuzzed/crash-9.rpf"),
            include_bytes!("game/fuzzed/oom-10.rpf"),
            include_bytes!("game/fuzzed/oom-11.rpf"),
        ];
        let exe = Exe::empty();
        for b in files {
            let len = b.len() as u64;
            let src = Arc::new(Bytes(b.to_vec()));
            let Ok(ar) = Archive::open_source(&exe, src, Path::new(""), 0, len, String::new())
            else {
                continue;
            };
            ar.raw_toc(&exe).ok();
            for e in &ar.entries {
                ar.read(&exe, e).ok();
            }
        }
    }

    fn entry(rsc: Option<[u32; 2]>) -> Entry {
        Entry {
            name: 0xb589_1244_65b7_3d4e,
            hash32: None,
            ty: Some(3),
            offset: 0,
            stored: 0,
            size: 0,
            cipher: None,
            chunks: Vec::new(),
            chunk_fmt: 0,
            digest: None,
            virt: 0,
            rsc,
        }
    }

    #[test]
    fn writes_loose_resources() {
        // block sizes 0x20 + 0x10 with version nibbles 2 and 6, as the index stores them
        let data = vec![7u8; 0x30];
        let out = loose(&entry(Some([0x22, 0x16])), &data).unwrap();
        assert_eq!(&out[..16], b"RSC8\x26\x1f\0\0\x22\0\0\0\x16\0\0\0");
        assert_eq!(&out[16..], &data[..]);
        assert!(loose(&entry(Some([0x22, 0x16])), &data[1..]).is_err());
        // no resource column: a plain file, as is
        assert_eq!(loose(&entry(None), b"PSIN").unwrap(), b"PSIN");
    }

    #[test]
    fn names_untyped_entries() {
        assert_eq!(untyped_ext(b"ADAT\x01\0"), Some("awc"));
        assert_eq!(
            manifest_name("BaseCommon:game_common:GameObjects"),
            Some("game_common")
        );
        assert_eq!(manifest_name("a:b"), None);
        assert_eq!(manifest_name("a::c"), None);
        // the key of 1.0.2.1's `audio.rpf` entry the Ducati and R32 sound packs change
        assert_eq!(
            crate::hash::name_hash("config/game_common.dat581.rel"),
            0x1f59_393d_72ae_05bb
        );
        assert_eq!(untyped_ext(b"RSC8"), None);
    }

    #[test]
    fn overlays_patches() {
        let o = Overlay {
            inner: Arc::new(Bytes((0..16).collect())),
            patches: vec![(2, vec![0xAA; 3]), (7, vec![0xBB; 4]), (14, vec![0xCC; 4])],
        };
        // straddles the first patch's end, the second whole, the third's start
        assert_eq!(
            o.read_at(3, 12).unwrap(),
            [0xAA, 0xAA, 5, 6, 0xBB, 0xBB, 0xBB, 0xBB, 11, 12, 13, 0xCC]
        );
        assert_eq!(o.read_at(0, 2).unwrap(), [0, 1]);
    }
}
