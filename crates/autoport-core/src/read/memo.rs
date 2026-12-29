//! Pack files whose integrity hashes passed at an earlier start, so unchanged files are not hashed
//! again.
//!
//! A file is known by its path, size and modification time. The hashes guard against damaged
//! downloads; the title's own bytes are still checked at every start.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::files::{Changes, Files, Meta, Op};

pub const FILE: &str = "verified.tsv";

#[derive(Debug, Default)]
pub struct Verified {
    file: Option<PathBuf>,
    known: BTreeSet<String>,
    /// Keys used or added in this run: what is saved (files gone since are dropped).
    seen: BTreeSet<String>,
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

/// `f`'s key: its path, size and time; none when the host gives no time.
fn key(f: &Path, m: Meta) -> Option<String> {
    let ns = m.modified?.as_nanos();
    Some(format!("{}\t{}\t{ns}", f.display(), m.len))
}

impl Verified {
    /// The memo saved in `file`; empty when there is none.
    #[must_use]
    pub fn load(fs: &dyn Files, file: PathBuf) -> Self {
        let known = fs
            .read_string(&file)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        Self {
            file: Some(file),
            known,
            seen: BTreeSet::new(),
        }
    }

    /// Whether `f` (as `m` says it is now) passed its checks before.
    pub fn check(&mut self, f: &Path, m: Meta) -> bool {
        match key(f, m) {
            Some(k) if self.known.contains(&k) => {
                self.seen.insert(k);
                true
            }
            _ => false,
        }
    }

    /// `f`, as `m` says it is now, passed its checks.
    pub fn add(&mut self, f: &Path, m: Meta) {
        if let Some(k) = key(f, m) {
            self.seen.insert(k);
        }
    }

    /// The files seen in this run written, when that differs from what was loaded.
    #[must_use]
    pub fn save(&self) -> Changes {
        let mut changes = Changes::default();
        if let Some(file) = self.file.as_ref().filter(|_| self.seen != self.known) {
            let keys: Vec<&str> = self.seen.iter().map(String::as_str).collect();
            changes.ops.push(Op::Write {
                at: file.clone(),
                bytes: (keys.join("\n") + "\n").into_bytes().into(),
            });
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::{Host, Memory};
    use std::time::Duration;

    #[test]
    fn remembers_unchanged_files() {
        let host = Memory::new();
        let (f, memo) = (Path::new("car.dat"), Path::new("cache").join(FILE));
        let at = |len| Meta {
            dir: false,
            len,
            modified: Some(Duration::from_secs(1)),
        };
        let mut v = Verified::load(&host, memo.clone());
        assert!(!v.check(f, at(3)));
        v.add(f, at(3));
        host.apply(&v.save()).unwrap();
        assert!(Verified::load(&host, memo.clone()).check(f, at(3)));
        assert!(!Verified::load(&host, memo).check(f, at(5)));
    }
}
