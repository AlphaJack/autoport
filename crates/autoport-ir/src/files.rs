//! The host's files as the core sees them.
//!
//! Read through [`Files`], written as [`Changes`] that the host applies (on disk: the IO edge crate). The
//! core itself never opens a file, so it runs the same over a folder, an in-memory one ([`Memory`])
//! or a host's own file system.

use std::collections::BTreeMap;
use std::io::{self, Read, Seek, Write};
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use vicerpf_core::rpf::Source as RpfSource;

use crate::error::FileError;

/// A file's or folder's kind, size and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meta {
    pub dir: bool,
    pub len: u64,
    /// Since the epoch, when the host says.
    pub modified: Option<Duration>,
}

impl Meta {
    /// When the file last changed, in nanoseconds since the epoch; 0 when the host does not say.
    #[must_use]
    pub fn modified_nanos(&self) -> u128 {
        self.modified.map_or(0, |d| d.as_nanos())
    }
}

/// A file opened for reading at any place: archives are read a piece at a time.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

/// The host's files, read-only. Paths are the host's; links are followed.
pub trait Files: Send + Sync + std::fmt::Debug {
    /// # Errors
    /// Nothing at `path`, or the host can't say.
    fn meta(&self, path: &Path) -> io::Result<Meta>;

    /// The paths in folder `dir`, in no set order.
    ///
    /// # Errors
    /// `dir` is no folder or can't be read.
    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>>;

    /// The whole file: for files known to be small.
    ///
    /// # Errors
    /// The file can't be read.
    fn read(&self, path: &Path) -> io::Result<Bytes>;

    /// `len` bytes at `off`: for large files read a piece at a time.
    ///
    /// # Errors
    /// The file can't be read, or is shorter.
    fn read_at(&self, path: &Path, off: u64, len: usize) -> io::Result<Bytes> {
        let mut f = self.open(path)?;
        f.seek(io::SeekFrom::Start(off))?;
        let mut b = vec![0; len];
        f.read_exact(&mut b)?;
        Ok(b.into())
    }

    /// The file, to read as a stream.
    ///
    /// # Errors
    /// The file can't be opened.
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>>;

    /// The file as text; invalid UTF-8 is an error.
    ///
    /// # Errors
    /// The file can't be read, or is not UTF-8.
    fn read_string(&self, path: &Path) -> io::Result<String> {
        let bytes = self.read(path)?;
        std::str::from_utf8(&bytes)
            .map(str::to_owned)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn is_file(&self, path: &Path) -> bool {
        self.meta(path).is_ok_and(|m| !m.dir)
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.meta(path).is_ok_and(|m| m.dir)
    }

    fn exists(&self, path: &Path) -> bool {
        self.meta(path).is_ok()
    }

    /// These files, kept by what reads long after opening (the game's archives).
    fn shared(&self) -> Arc<dyn Files>;
}

/// `path` and the folders it is in, but the empty one.
fn folders(path: &Path) -> impl Iterator<Item = &Path> {
    path.ancestors().filter(|d| !d.as_os_str().is_empty())
}

/// Where a path is.
pub trait Located {
    /// Whether it is in the folder `dir` itself, not in one of its folders.
    fn directly_in(&self, dir: &Path) -> bool;
}

impl Located for Path {
    fn directly_in(&self, dir: &Path) -> bool {
        self.parent() == Some(dir)
    }
}

/// A shared [`Files`]: what the game's archives keep, as they read long after opening.
pub type Shared = Arc<dyn Files>;

/// One file of [`Files`] as vicerpf's source of bytes.
#[derive(Debug, Clone)]
pub struct Source {
    pub files: Shared,
    pub path: PathBuf,
}

impl RpfSource for Source {
    fn read_at(&self, off: u64, len: usize) -> anyhow::Result<Vec<u8>> {
        Ok(self.files.read_at(&self.path, off, len)?.into())
    }
}

/// Where an archive's files go as they are unpacked: one stream per file, so no archive is held
/// whole in memory. Paths are the entries' own, checked to stay inside.
pub trait Sink {
    /// # Errors
    /// The host can't make it.
    fn dir(&mut self, rel: &Path) -> io::Result<()>;

    /// The file `rel`, to write; flushed by the caller.
    ///
    /// # Errors
    /// The host can't make it.
    fn create(&mut self, rel: &Path) -> io::Result<Box<dyn Write + '_>>;

    /// The file `rel` with `bytes`'s bytes; the count written.
    ///
    /// # Errors
    /// The host can't write it, or `bytes` fails.
    fn file(&mut self, rel: &Path, bytes: &mut dyn Read) -> io::Result<u64> {
        let mut w = self.create(rel)?;
        let n = io::copy(bytes, &mut w)?;
        w.flush()?;
        Ok(n)
    }
}

/// The host the core reads from and writes through: its writers return [`Changes`], which the
/// host applies; archives stream into a [`Sink`].
pub trait Host: Files {
    /// Does `changes`, in order.
    ///
    /// # Errors
    /// An op's error, after the changes' `undo` ran.
    fn apply(&self, changes: &Changes) -> io::Result<Applied>;

    /// Where files streamed under folder `root` go.
    fn sink(&self, root: &Path) -> Box<dyn Sink + '_>;
}

/// One change to the host's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// A folder, with its parents.
    Dir(PathBuf),
    /// A file with these bytes; its folder is made.
    Write { at: PathBuf, bytes: Bytes },
    /// `at` the same file as `from` (a hard link), else a copy of it; its folder is made.
    Link { at: PathBuf, from: PathBuf },
    /// A file or folder gone, with what it holds; nothing there is fine.
    Remove(PathBuf),
    /// `from` moved to `to`, which must not exist.
    Rename { from: PathBuf, to: PathBuf },
}

/// What a writer wants done, in order. When an op fails the host stops, runs `undo` (each op's
/// error ignored) and gives the first error.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub ops: Vec<Op>,
    pub undo: Vec<Op>,
}

impl Changes {
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// `ops`, with nothing to undo.
    #[must_use]
    pub const fn of(ops: Vec<Op>) -> Self {
        Self {
            ops,
            undo: Vec::new(),
        }
    }
}

/// `ops` applied by `host`, a failure shown with `path`.
///
/// # Errors
/// The host's.
pub fn apply(host: &dyn Host, path: &Path, ops: Vec<Op>) -> Result<(), FileError> {
    host.apply(&Changes::of(ops))
        .map(drop)
        .map_err(crate::error::at(path))
}

/// `bytes` written to `at` by `host`, its folder made.
///
/// # Errors
/// The host's.
pub fn write(host: &dyn Host, at: &Path, bytes: impl Into<Vec<u8>>) -> Result<(), FileError> {
    let op = Op::Write {
        at: at.to_path_buf(),
        bytes: Bytes::from(bytes.into()),
    };
    apply(host, at, vec![op])
}

/// What applying [`Changes`] did with its links.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Applied {
    pub linked: usize,
    pub copied: usize,
    pub copied_bytes: u64,
    /// Why the first link failed, when any did.
    pub link_error: Option<String>,
}

/// Files in memory: tests, and hosts that hand the core bytes. Links are copies; clones share the
/// files.
#[derive(Debug, Default, Clone)]
pub struct Memory {
    files: Arc<Mutex<BTreeMap<PathBuf, Option<Bytes>>>>,
}

impl Memory {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `path` holding `bytes`, with its folders.
    pub fn put(&self, path: &Path, bytes: impl Into<Vec<u8>>) {
        self.put_bytes(path, bytes.into().into());
    }

    /// `path` holding `bytes`, with its folders, the bytes shared.
    pub fn put_bytes(&self, path: &Path, bytes: Bytes) {
        let mut files = self.lock();
        for dir in folders(path).skip(1) {
            files.insert(dir.to_path_buf(), None);
        }
        files.insert(path.to_path_buf(), Some(bytes));
    }

    /// The folder `path`, with its parents.
    pub fn put_dir(&self, path: &Path) {
        let mut files = self.lock();
        for dir in folders(path) {
            files.insert(dir.to_path_buf(), None);
        }
    }

    /// The file's bytes, for checks.
    #[must_use]
    pub fn get(&self, path: &Path) -> Option<Vec<u8>> {
        self.bytes(path).map(Vec::from)
    }

    fn bytes(&self, path: &Path) -> Option<Bytes> {
        self.lock().get(path).cloned().flatten()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<PathBuf, Option<Bytes>>> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn missing(path: &Path) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, path.display().to_string())
    }

    fn remove(&self, path: &Path) {
        self.lock().retain(|p, _| !p.starts_with(path));
    }

    fn apply_op(&self, op: &Op, applied: &mut Applied) -> io::Result<()> {
        match op {
            Op::Dir(d) => self.put_dir(d),
            Op::Write { at, bytes } => self.put_bytes(at, bytes.clone()),
            Op::Link { at, from } => {
                let bytes = self.read(from)?;
                self.put_bytes(at, bytes);
                applied.linked += 1;
            }
            Op::Remove(p) => self.remove(p),
            Op::Rename { from, to } => {
                if self.exists(to) {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        to.display().to_string(),
                    ));
                }
                let mut files = self.lock();
                let moved: Vec<_> = files
                    .keys()
                    .filter(|p| p.starts_with(from))
                    .cloned()
                    .collect();
                if moved.is_empty() {
                    return Err(Self::missing(from));
                }
                for p in moved {
                    let v = files.remove(&p).flatten();
                    let rest = p.strip_prefix(from).unwrap_or(&p);
                    files.insert(
                        if rest.as_os_str().is_empty() {
                            to.clone()
                        } else {
                            to.join(rest)
                        },
                        v,
                    );
                }
                drop(files);
            }
        }
        Ok(())
    }
}

impl Files for Memory {
    fn meta(&self, path: &Path) -> io::Result<Meta> {
        let len = self.lock().get(path).map(|b| b.as_ref().map(Bytes::len));
        match len {
            Some(Some(len)) => Ok(Meta {
                dir: false,
                len: len as u64,
                modified: None,
            }),
            Some(None) => Ok(Meta {
                dir: true,
                len: 0,
                modified: None,
            }),
            None => Err(Self::missing(path)),
        }
    }

    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        if !self.is_dir(dir) {
            return Err(Self::missing(dir));
        }
        // A folder's paths sort right after it, together: only those are walked, not every file.
        Ok(self
            .lock()
            .range::<Path, _>((Bound::Excluded(dir), Bound::Unbounded))
            .map(|(p, _)| p)
            .take_while(|p| p.starts_with(dir))
            .filter(|p| p.directly_in(dir))
            .cloned()
            .collect())
    }

    fn read(&self, path: &Path) -> io::Result<Bytes> {
        self.bytes(path).ok_or_else(|| Self::missing(path))
    }

    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        Ok(Box::new(io::Cursor::new(self.read(path)?)))
    }

    fn shared(&self) -> Shared {
        Arc::new(self.clone())
    }
}

/// Applies changes as the disk host does.
impl Host for Memory {
    fn apply(&self, changes: &Changes) -> io::Result<Applied> {
        let mut applied = Applied::default();
        for op in &changes.ops {
            if let Err(e) = self.apply_op(op, &mut applied) {
                for u in &changes.undo {
                    self.apply_op(u, &mut Applied::default()).ok();
                }
                return Err(e);
            }
        }
        Ok(applied)
    }

    fn sink(&self, root: &Path) -> Box<dyn Sink + '_> {
        Box::new(MemorySink {
            files: self,
            root: root.to_path_buf(),
        })
    }
}

/// A [`Sink`] into a [`Memory`], under `root`.
#[derive(Debug)]
pub struct MemorySink<'a> {
    pub files: &'a Memory,
    pub root: PathBuf,
}

impl Sink for MemorySink<'_> {
    fn dir(&mut self, rel: &Path) -> io::Result<()> {
        self.files.put_dir(&self.root.join(rel));
        Ok(())
    }

    fn create(&mut self, rel: &Path) -> io::Result<Box<dyn Write + '_>> {
        Ok(Box::new(MemoryFile {
            files: self.files,
            at: self.root.join(rel),
            bytes: Vec::new(),
        }))
    }
}

/// A file of a [`Memory`] being written: there on flush.
struct MemoryFile<'a> {
    files: &'a Memory,
    at: PathBuf,
    bytes: Vec<u8>,
}

impl Write for MemoryFile<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.files.put(&self.at, self.bytes.clone());
        Ok(())
    }
}

/// Deepest folder level looked at inside a pack.
const MAX_DEPTH: usize = 12;

/// Every file below `root`, sorted, down to `MAX_DEPTH` folders, leaving out Autoport's cache.
#[doc(hidden)]
pub fn files_under(fs: &dyn Files, root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs.list(&dir) else { continue };
        for e in entries {
            let Ok(m) = fs.meta(&e) else { continue };
            // Autoport's own cache, when a pack folder holds one, is no part of the pack
            if m.dir && depth < MAX_DEPTH && e.file_name() != Some(crate::CACHE_DIR.as_ref()) {
                stack.push((e, depth + 1));
            } else if !m.dir {
                out.push(e);
            }
        }
    }
    out.sort();
    out
}

/// One line per path: the path, its size and when it last changed (0 for a file that cannot be
/// read). The same lines mean the same files.
#[must_use]
pub fn file_stamps<P: AsRef<Path>>(fs: &dyn Files, paths: impl IntoIterator<Item = P>) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for p in paths {
        let p = p.as_ref();
        let m = fs.meta(p).ok();
        writeln!(
            out,
            "{}\t{}\t{}",
            p.display(),
            m.map_or(0, |m| m.len),
            m.map_or(0, |m| m.modified_nanos())
        )
        .ok();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_applies_changes_and_undoes_on_error() {
        let m = Memory::new();
        let root = Path::new("p");
        m.put(&root.join("a"), b"a".to_vec());
        let ok = Changes {
            ops: vec![
                Op::Link {
                    at: root.join("w").join("b"),
                    from: root.join("a"),
                },
                Op::Rename {
                    from: root.join("w"),
                    to: root.join("d"),
                },
            ],
            undo: Vec::new(),
        };
        assert_eq!(m.apply(&ok).unwrap().linked, 1);
        assert_eq!(m.get(&root.join("d").join("b")).unwrap(), b"a");
        assert_eq!(m.list(&root.join("d")).unwrap(), [root.join("d").join("b")]);
        let failing = Changes {
            ops: vec![
                Op::Dir(root.join("part")),
                Op::Link {
                    at: root.join("x"),
                    from: root.join("gone"),
                },
            ],
            undo: vec![Op::Remove(root.join("part"))],
        };
        assert!(m.apply(&failing).is_err());
        assert!(!m.exists(&root.join("part")));
    }
}
