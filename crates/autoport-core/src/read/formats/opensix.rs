//! `OpenSix` Lite (`opensix-lite.txt`, `<file>.o6meta`, `<file>.bin`): archive entries redirected to
//! data appended to a game file. Layout: `FORMATS.md`, "`OpenSix` Lite".

use std::path::{Path, PathBuf};
use std::{fmt, io};

use super::text::{HEX, hex_bytes};
use crate::files::Files;

pub const LIST: &str = "opensix-lite.txt";
const META_MAGIC: &[u8; 8] = b"O6LITE1\0";
const META_SIZE: usize = 8;
const META_DATA_END: usize = 24;
const META_TAIL_SIZE: usize = 32;
const META_HEADER: usize = 0x68;
pub const HEADER_LEN: usize = 0x40;
const META_LEN: usize = META_HEADER + HEADER_LEN;
/// Bytes of an entry's record; longer ones are kept whole.
const MIN_RECORD: usize = 20;
const ITEM: usize = 8;
const COLUMN_ID: usize = 16;
const MAX_META: u64 = 4096;
const MAX_PARTS: usize = 64;
const MAX_LIST: u64 = 16 << 20;

/// One `redirect <archive id> <record at> <row at|-> <record> <kind> <items|->` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redirect {
    /// The archive's id (header `+0x10`).
    pub archive: u64,
    pub record_at: u32,
    pub record: Vec<u8>,
    /// Row offset, kind and chunk items; None for an entry stored without chunks.
    pub row: Option<(u32, u8, Vec<u8>)>,
}

/// One `add <archive id> <row kind> <items|-> <column id>=<value> ...` line: a new entry of the
/// archive, its data appended as the redirected ones' is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Add {
    pub archive: u64,
    /// The chunk table's format, 0 for an entry stored without chunks.
    pub kind: u8,
    pub items: Vec<u8>,
    /// Its value of each column it has (`vicerpf_core::rpf::COL_*`), as the table stores it.
    pub values: Vec<(u64, Vec<u8>)>,
}

/// One game file the pack appends to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appended {
    /// The game file, e.g. `levels.rpf`.
    pub file: String,
    /// Its size and first bytes, as the pack was made for.
    pub size: u64,
    pub header: [u8; HEADER_LEN],
    /// Where the appended data starts in it.
    pub at: u64,
    /// The appended data, in parts to read one after the other.
    pub data: Vec<PathBuf>,
}

/// The lines under one `# pack <name>` comment, or the whole list when it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// The section's name; for a list without sections, its first comment.
    pub name: Option<String>,
    pub redirects: Vec<Redirect>,
    pub adds: Vec<Add>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lite {
    pub sections: Vec<Section>,
    pub files: Vec<Appended>,
}

impl Lite {
    /// The section named `name`, else the first (a list without sections is one, named by its
    /// first comment).
    #[must_use]
    pub fn section(&self, name: &str) -> Option<&Section> {
        (self.sections.iter())
            .find(|s| s.name.as_deref() == Some(name))
            .or_else(|| self.sections.first())
    }
}

#[derive(Debug)]
pub enum Error {
    Read {
        name: String,
        source: io::Error,
    },
    TooBig(String),
    Line(usize),
    /// No redirect or add line.
    NoRedirects,
    Meta(String),
    /// A `.o6meta` without its data (`.bin`, `.o6tail`, or `.o6tail.part<n>`).
    NoData(String),
    /// The data is not the size its description records.
    DataSize {
        name: String,
        have: u64,
        size: u64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { name, source } => write!(f, "{name}: {source}"),
            Self::TooBig(name) => write!(f, "{name}: too big"),
            Self::Line(n) => write!(f, "{LIST} line {n}: not a redirect or an add"),
            Self::NoRedirects => write!(f, "{LIST}: no entries redirected or added"),
            Self::Meta(name) => write!(f, "{name}: not an OpenSix Lite file description"),
            Self::NoData(name) => write!(f, "{name} has no data file beside it"),
            Self::DataSize { name, have, size } => {
                write!(f, "{name}: the data is {have} bytes, not {size}")
            }
        }
    }
}

impl std::error::Error for Error {}

fn read_capped(fs: &dyn Files, f: &Path, max: u64) -> Result<Vec<u8>, Error> {
    let name = f
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let len = fs
        .meta(f)
        .map_err(|source| Error::Read {
            name: name.clone(),
            source,
        })?
        .len;
    if len > max {
        return Err(Error::TooBig(name));
    }
    fs.read(f)
        .map(Vec::from)
        .map_err(|source| Error::Read { name, source })
}

/// The redirect on `line`, None when it is not one.
fn redirect(line: &str) -> Option<Redirect> {
    let f: Vec<&str> = line.split_ascii_whitespace().collect();
    let ["redirect", archive, record_at, row_at, record, kind, items] = f[..] else {
        return None;
    };
    let record = hex_bytes(record).filter(|r| r.len() >= MIN_RECORD)?;
    let row = match (row_at, items) {
        ("-", "-") => None,
        (_, "-") | ("-", _) => return None,
        _ => {
            let [kind] = hex_bytes(kind)?[..] else {
                return None;
            };
            let items = hex_bytes(items).filter(|i| whole_items(i))?;
            Some((u32::from_str_radix(row_at, HEX).ok()?, kind, items))
        }
    };
    Some(Redirect {
        archive: u64::from_str_radix(archive, HEX).ok()?,
        record_at: u32::from_str_radix(record_at, HEX).ok()?,
        record,
        row,
    })
}

/// Whether `items` is one or more whole items.
fn whole_items(items: &[u8]) -> bool {
    !items.is_empty() && items.len().is_multiple_of(ITEM)
}

/// The add on `line`, None when it is not one (as `larp_addons.cpp` `Load` checks it).
fn add(line: &str) -> Option<Add> {
    let f: Vec<&str> = line.split_ascii_whitespace().collect();
    let ["add", archive, kind, items, values @ ..] = f.as_slice() else {
        return None;
    };
    let [kind] = hex_bytes(kind)?[..] else {
        return None;
    };
    let items = match *items {
        "-" if kind == 0 => Vec::new(),
        _ => hex_bytes(items).filter(|i| whole_items(i))?,
    };
    let values = values
        .iter()
        .map(|v| {
            let (id, value) = v.split_once('=')?;
            let value = hex_bytes(value).filter(|v| !v.is_empty())?;
            (id.len() == COLUMN_ID).then_some((u64::from_str_radix(id, HEX).ok()?, value))
        })
        .collect::<Option<Vec<_>>>()
        .filter(|v| !v.is_empty())?;
    Some(Add {
        archive: u64::from_str_radix(archive, HEX).ok()?,
        kind,
        items,
        values,
    })
}

/// The data of `<stem>` in the first of `dirs` that has it: `<stem>.bin`, `<stem>.o6tail`, or
/// `<stem>.o6tail.part1`, `part2`, ...
fn data_parts(fs: &dyn Files, stem: &str, dirs: &[&Path]) -> Option<Vec<PathBuf>> {
    dirs.iter().find_map(|d| {
        for ext in ["bin", "o6tail"] {
            let f = d.join(format!("{stem}.{ext}"));
            if fs.is_file(&f) {
                return Some(vec![f]);
            }
        }
        let parts: Vec<PathBuf> = (1..=MAX_PARTS)
            .map(|n| d.join(format!("{stem}.o6tail.part{n}")))
            .take_while(|f| fs.is_file(f))
            .collect();
        (!parts.is_empty()).then_some(parts)
    })
}

/// Reads the list in `dir` and every `<file>.o6meta` beside it; their data is in `dir` or the
/// first of `outer` that has it (the pack folder of the archive `dir` was unpacked from, the cars
/// folder).
///
/// # Errors
/// A file does not read, a line is not a redirect or an add, or a description is malformed.
pub fn read(fs: &dyn Files, dir: &Path, outer: &[PathBuf]) -> Result<Lite, Error> {
    let mut lite = read_list(fs, dir)?;
    lite.files = appended(fs, dir, outer)?;
    Ok(lite)
}

/// Reads the list in `dir`, without the data.
///
/// # Errors
/// The list does not read, or a line is not a redirect or an add.
pub fn read_list(fs: &dyn Files, dir: &Path) -> Result<Lite, Error> {
    let list = String::from_utf8_lossy(&read_capped(fs, &dir.join(LIST), MAX_LIST)?).into_owned();
    let mut out = Lite {
        sections: vec![Section {
            name: None,
            redirects: Vec::new(),
            adds: Vec::new(),
        }],
        files: Vec::new(),
    };
    let mut first_comment = None;
    for (n, raw) in list.lines().enumerate() {
        let line = raw.trim();
        let Some(cur) = out.sections.last_mut() else {
            break;
        };
        if let Some(c) = line.strip_prefix('#').map(str::trim) {
            if let Some(name) = c.strip_prefix("pack ") {
                out.sections.push(Section {
                    name: Some(name.trim().to_owned()),
                    redirects: Vec::new(),
                    adds: Vec::new(),
                });
            } else {
                first_comment.get_or_insert_with(|| c.to_owned());
            }
        } else if line.starts_with("add ") {
            cur.adds.push(add(line).ok_or(Error::Line(n + 1))?);
        } else if !line.is_empty() {
            cur.redirects
                .push(redirect(line).ok_or(Error::Line(n + 1))?);
        }
    }
    let named = out.sections.len() > 1;
    out.sections
        .retain(|s| !s.redirects.is_empty() || !s.adds.is_empty());
    if !named && let Some(s) = out.sections.first_mut() {
        s.name = first_comment;
    }
    if out.sections.is_empty() {
        return Err(Error::NoRedirects);
    }
    Ok(out)
}

fn appended(fs: &dyn Files, dir: &Path, outer: &[PathBuf]) -> Result<Vec<Appended>, Error> {
    let mut files = Vec::new();
    let mut metas: Vec<PathBuf> = fs
        .list(dir)
        .map_err(|source| Error::Read {
            name: dir.display().to_string(),
            source,
        })?
        .into_iter()
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("o6meta"))
        })
        .collect();
    metas.sort();
    for m in metas {
        let name = m
            .file_name()
            .map_or_default(|n| n.to_string_lossy().into_owned());
        let b = read_capped(fs, &m, MAX_META)?;
        let u64_at = |o: usize| {
            b.get(o..o + size_of::<u64>())
                .and_then(|s| Some(u64::from_le_bytes(s.try_into().ok()?)))
        };
        let (Some(size), Some(at), Some(tail), Some(header)) = (
            u64_at(META_SIZE),
            u64_at(META_DATA_END),
            u64_at(META_TAIL_SIZE),
            b.get(META_HEADER..META_LEN)
                .and_then(|h| <[u8; HEADER_LEN]>::try_from(h).ok()),
        ) else {
            return Err(Error::Meta(name));
        };
        if !b.starts_with(META_MAGIC) || at > size {
            return Err(Error::Meta(name));
        }
        let stem = m
            .file_stem()
            .map_or_default(|s| s.to_string_lossy().into_owned());
        let dirs: Vec<&Path> = std::iter::once(dir)
            .chain(outer.iter().map(PathBuf::as_path))
            .collect();
        let data = data_parts(fs, &stem, &dirs).ok_or_else(|| Error::NoData(name.clone()))?;
        // the installer fills the size in; a pack that records it is checked
        if tail != 0 {
            let have = data
                .iter()
                .filter_map(|p| fs.meta(p).ok())
                .map(|m| m.len)
                .sum();
            if have != tail {
                return Err(Error::DataSize {
                    name,
                    have,
                    size: tail,
                });
            }
        }
        files.push(Appended {
            file: format!("{stem}.rpf"),
            size,
            header,
            at,
            data,
        });
    }
    if files.is_empty() {
        return Err(Error::NoData(LIST.into()));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_redirects_and_descriptions() {
        let host = crate::files::Memory::new();
        let (dir, outer) = (Path::new("list"), Path::new("outer"));
        host.put_dir(dir);
        let record = "00".repeat(MIN_RECORD);
        host.put(&dir.join(LIST), format!(
                "# A car in place of the fast\nredirect 00000000000000AB 10 2C {record} 02 0102030405060708\n\
                 redirect 00000000000000CD 24 - {record} 03 -\n\
                 add 00000000000000CD 02 0102030405060708 73BCB72DCE74F11F=0100000000000000\n"
            ));
        let mut meta = vec![0u8; META_LEN];
        meta[..8].copy_from_slice(META_MAGIC);
        meta[META_SIZE..META_SIZE + 8].copy_from_slice(&0x5000u64.to_le_bytes());
        meta[META_DATA_END..META_DATA_END + 8].copy_from_slice(&0x4000u64.to_le_bytes());
        meta[META_HEADER] = 0x39;
        host.put(&dir.join("levels.o6meta"), meta);
        for n in 1..=2 {
            host.put(&outer.join(format!("levels.o6tail.part{n}")), [0u8; 16]);
        }
        assert!(matches!(read(&host, dir, &[]), Err(Error::NoData(_))));
        // the pack's top first (no data there), then the cars folder
        let outer = [Path::new("pack").to_path_buf(), outer.to_path_buf()];
        let lite = read(&host, dir, &outer).unwrap();
        assert_eq!(lite.files[0].data.len(), 2);
        let [s] = &lite.sections[..] else {
            panic!("one section")
        };
        assert_eq!(
            s.adds,
            [Add {
                archive: 0xCD,
                kind: 2,
                items: (1..=8).collect(),
                values: vec![(vicerpf_core::rpf::COL_NAME, 1u64.to_le_bytes().into())],
            }]
        );
        assert_eq!(add("add 00000000000000CD 02 00 name=1"), None);
        assert!(add("add CD 00 - 73BCB72DCE74F11F=01").is_some());
        assert_eq!(s.name.as_deref(), Some("A car in place of the fast"));
        assert_eq!(s.redirects.len(), 2);
        assert_eq!(s.redirects[0].archive, 0xAB);
        assert_eq!(s.redirects[0].row, Some((0x2C, 2, (1..=8).collect())));
        assert_eq!(s.redirects[1].row, None);
        let list = host.read_string(&dir.join(LIST)).unwrap();
        host.put(
            &dir.join(LIST),
            format!(
                "# about\n# pack one\n{list}# pack two\n{}",
                list.lines().nth(1).unwrap()
            ),
        );
        let lite = read(&host, dir, &outer).unwrap();
        let names: Vec<_> = lite
            .sections
            .iter()
            .map(|s| (s.name.as_deref(), s.redirects.len()))
            .collect();
        assert_eq!(names, [(Some("one"), 2), (Some("two"), 1)]);
        assert_eq!(
            (
                lite.files[0].file.as_str(),
                lite.files[0].size,
                lite.files[0].at,
                lite.files[0].header[0]
            ),
            ("levels.rpf", 0x5000, 0x4000, 0x39)
        );
        host.put(&dir.join(LIST), "redirect 1 2\n");
        assert!(matches!(read(&host, dir, &outer), Err(Error::Line(1))));
    }
}
