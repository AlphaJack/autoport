#![doc = env!("CARGO_PKG_DESCRIPTION")]
//!
//! The command line, the VISE plugin and the `PengVIn` mod hand [`Disk`] to the core.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use autoport_ir::files::{Applied, Changes, Files, Host, Meta, Op, ReadSeek, Shared, Sink};
use bytes::Bytes;

/// The disk.
#[derive(Debug, Clone, Copy, Default)]
pub struct Disk;

impl Files for Disk {
    #[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
    fn meta(&self, path: &Path) -> io::Result<Meta> {
        let m = fs::metadata(path)?;
        Ok(Meta {
            dir: m.is_dir(),
            len: m.len(),
            modified: m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok()),
        })
    }

    #[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
    fn list(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect()
    }

    #[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
    fn read(&self, path: &Path) -> io::Result<Bytes> {
        fs::read(path).map(Bytes::from)
    }

    /// A slice of the file's map: the game is read in many small pieces.
    fn read_at(&self, path: &Path, off: u64, len: usize) -> io::Result<Bytes> {
        let map = mapped(path)?;
        #[cfg(feature = "reads")]
        note_read(path, off, len)?;
        let piece = usize::try_from(off)
            .ok()
            .and_then(|from| Some(from..from.checked_add(len)?))
            .filter(|r| r.end <= map.len())
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    format!("{}: {len} bytes at {off} pass its end", path.display()),
                )
            })?;
        Ok(map.slice(piece))
    }

    #[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
    fn open(&self, path: &Path) -> io::Result<Box<dyn ReadSeek>> {
        Ok(Box::new(io::BufReader::new(fs::File::open(path)?)))
    }

    fn shared(&self) -> Shared {
        Arc::new(*self)
    }
}

/// With the `reads` feature: the range appended to `<path>.reads` where that file exists, one
/// `offset<TAB>length` line each, for a partial copy of the game that holds only what a run reads.
#[cfg(feature = "reads")]
fn note_read(path: &Path, off: u64, len: usize) -> io::Result<()> {
    let mut log = path.as_os_str().to_owned();
    log.push(".reads");
    if let Ok(mut f) = fs::OpenOptions::new().append(true).open(&log) {
        writeln!(f, "{off}\t{len}")?;
    }
    Ok(())
}

/// The file at `path`, mapped once and kept for the life of the process: it is what is read, in
/// many small pieces, and mapping it for each cost more than reading it. A file changed while
/// mapped shows its new bytes; Autoport writes no file it reads this way (the game's).
#[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
fn mapped(path: &Path) -> io::Result<Bytes> {
    static MAPS: OnceLock<Mutex<BTreeMap<PathBuf, Bytes>>> = OnceLock::new();
    let mut maps = MAPS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(m) = maps.get(path) {
        return Ok(m.clone());
    }
    let file = fs::File::open(path)?;
    // SAFETY: `Mmap::map` is unsound when the file is truncated or written while mapped. The map is
    // read only, and the files mapped are the game's, which Autoport never writes or truncates; a
    // change by another process (see above) is not guarded against.
    let map = Bytes::from_owner(unsafe { memmap2::Mmap::map(&file) }?);
    maps.insert(path.to_path_buf(), map.clone());
    drop(maps);
    Ok(map)
}

impl Host for Disk {
    fn apply(&self, changes: &Changes) -> io::Result<Applied> {
        let mut applied = Applied::default();
        for op in &changes.ops {
            if let Err(e) = apply(op, &mut applied) {
                for u in &changes.undo {
                    apply(u, &mut Applied::default()).ok();
                }
                return Err(e);
            }
        }
        Ok(applied)
    }

    fn sink(&self, root: &Path) -> Box<dyn Sink + '_> {
        Box::new(DiskSink(root.to_path_buf()))
    }
}

#[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
fn parent_made(at: &Path) -> io::Result<()> {
    match at.parent() {
        Some(p) if !p.as_os_str().is_empty() => fs::create_dir_all(p),
        _ => Ok(()),
    }
}

#[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
fn apply(op: &Op, applied: &mut Applied) -> io::Result<()> {
    match op {
        Op::Dir(d) => fs::create_dir_all(d),
        Op::Write { at, bytes } => {
            parent_made(at)?;
            fs::write(at, bytes)
        }
        Op::Link { at, from } => {
            parent_made(at)?;
            match fs::hard_link(from, at) {
                Ok(()) => applied.linked += 1,
                Err(e) => {
                    applied.copied_bytes += fs::copy(from, at)?;
                    applied.copied += 1;
                    applied.link_error.get_or_insert_with(|| e.to_string());
                }
            }
            Ok(())
        }
        Op::Remove(p) => {
            // a link, or a junction on Windows, goes alone: what it leads to stays
            let gone = match fs::symlink_metadata(p) {
                Ok(m) if m.is_symlink() => fs::remove_file(p).or_else(|_| fs::remove_dir(p)),
                Ok(m) if m.is_dir() => fs::remove_dir_all(p),
                Ok(_) => fs::remove_file(p),
                Err(e) => Err(e),
            };
            match gone {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            }
        }
        Op::Rename { from, to } => fs::rename(from, to),
    }
}

/// Streamed files under a folder of the disk.
#[derive(Debug)]
pub struct DiskSink(pub PathBuf);

impl Sink for DiskSink {
    #[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
    fn dir(&mut self, rel: &Path) -> io::Result<()> {
        fs::create_dir_all(self.0.join(rel))
    }

    #[expect(clippy::disallowed_methods, reason = "the edge: the disk itself")]
    fn create(&mut self, rel: &Path) -> io::Result<Box<dyn Write + '_>> {
        let at = self.0.join(rel);
        parent_made(&at)?;
        Ok(Box::new(io::BufWriter::new(fs::File::create(&at)?)))
    }
}
