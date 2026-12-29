//! Byte ranges vise-vfs serves from the package's `ranges/ranges.json` (`vise.byte_ranges.v1`;
//! `plugins/vise-vfs/README.md`, "Byte ranges").
//!
//! A range pack's bytes go to the title as they are, and so do the tables new cars share in title
//! files too large to stage whole. What vise-vfs does not take (a texture pool, past its budget)
//! has its archive entries rebuilt as files instead ([`crate::load::rebuild_ranges`]). Each range
//! carries the SHA-256 of the title's bytes it replaces (`expect_sha256`), so vise-vfs skips it
//! after a game update.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::error::FileError;
use crate::files::Files;
use crate::read::formats::text::SHA_LEN;
use crate::text::MIB_SHIFT;
use crate::write::apply::{Serve, hex};

/// The package folder vise-vfs reads ranges from.
pub const DIR: &str = "ranges";
/// Its manifest.
pub const MANIFEST: &str = "ranges.json";
const SCHEMA: &str = "vise.byte_ranges.v1";
/// vise-vfs's largest data file of one range.
pub const MAX_DATA: usize = 64 << MIB_SHIFT;
/// vise-vfs's budget of range data, all packages together: ranges past it are skipped.
pub const BUDGET: u64 = 512 << MIB_SHIFT;
/// vise-vfs's longest title file path.
pub const MAX_PATH: usize = 250;
/// Hex digits of a data file's SHA-256 in its name.
const NAME_HEX: usize = 16;
/// A texture pool's extension: vise-textures owns its reads, and vise-vfs rejects a manifest naming
/// one.
const POOL: &str = "ttpf";

/// One range as vise-vfs takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub file: String,
    pub offset: u64,
    pub bytes: Vec<u8>,
    /// SHA-256 of the title's bytes the range replaces.
    pub stock_sha256: [u8; SHA_LEN],
}

/// Why ranges do not go to vise-vfs.
#[derive(Debug)]
pub enum Error {
    /// A texture pool (`.ttpf`).
    Pool(String),
    /// A title file path vise-vfs rejects.
    Path(String),
    /// The title file is not in the title folder.
    Missing(String),
    /// The title file can't be read there.
    File(FileError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pool(file) => write!(
                f,
                "{file}: a texture pool, whose reads vise-textures serves"
            ),
            Self::Path(file) => write!(f, "{file}: a path vise-vfs does not take"),
            Self::Missing(file) => write!(f, "{file} not found in the title folder"),
            Self::File(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Whether vise-vfs serves ranges of title file `file`: not a texture pool, a relative path of at
/// most [`MAX_PATH`] bytes with no drive, empty, `.` or `..` part.
///
/// # Errors
/// Why not.
pub fn check(file: &str) -> Result<(), Error> {
    if Path::new(file)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(POOL))
    {
        return Err(Error::Pool(file.to_owned()));
    }
    let rejected = file.len() > MAX_PATH
        || file.contains(':')
        || file
            .split(['/', '\\'])
            .any(|p| p.is_empty() || p == "." || p == "..");
    if rejected {
        return Err(Error::Path(file.to_owned()));
    }
    Ok(())
}

/// `serve` as vise-vfs's ranges: each cut into pieces of at most [`MAX_DATA`], with the SHA-256 of
/// the bytes of the title in `title` each replaces.
///
/// # Errors
/// A range vise-vfs does not take ([`check`]), or its title file can't be read.
pub fn entries(fs: &dyn Files, title: &Path, serve: &[Serve]) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    for s in serve {
        check(&s.file)?;
        let path = crate::read::title::find_title_file(fs, title, &s.file)
            .ok_or_else(|| Error::Missing(s.file.clone()))?;
        let mut offset = s.offset;
        for piece in s.bytes.chunks(MAX_DATA) {
            let stock = fs
                .read_at(&path, offset, piece.len())
                .map_err(|e| Error::File(crate::error::at(&path)(e)))?;
            out.push(Entry {
                file: s.file.clone(),
                offset,
                bytes: piece.to_vec(),
                stock_sha256: Sha256::digest(&stock).into(),
            });
            offset += piece.len() as u64;
        }
    }
    Ok(out)
}

/// The bytes of range data `entries` hold.
#[must_use]
pub fn size(entries: &[Entry]) -> u64 {
    entries.iter().map(|e| e.bytes.len() as u64).sum()
}

/// The package's files of `entries` by their place in it: `ranges/ranges.json`, and each range's
/// data named by its SHA-256 (equal data, one file). None for no entries.
#[must_use]
pub fn files(entries: &[Entry]) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    if entries.is_empty() {
        return out;
    }
    let mut ranges = Vec::with_capacity(entries.len());
    for e in entries {
        let mut name = hex(&Sha256::digest(&e.bytes));
        name.truncate(NAME_HEX);
        name.push_str(".bin");
        ranges.push(serde_json::json!({
            "file": e.file,
            "offset": format!("{:#x}", e.offset),
            "data": name,
            "expect_sha256": hex(&e.stock_sha256),
        }));
        out.entry(format!("{DIR}/{name}"))
            .or_insert_with(|| e.bytes.clone());
    }
    let manifest = serde_json::json!({
        "schema": SCHEMA,
        "description": "Autoport: byte ranges of the car packs it loads",
        "ranges": ranges,
    });
    out.insert(
        format!("{DIR}/{MANIFEST}"),
        manifest.to_string().into_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Memory;

    #[test]
    fn takes_title_paths_but_pools() {
        assert!(check("levels.rpf").is_ok());
        assert!(check("x64/audio/sfx/RESIDENT.rpf").is_ok());
        assert!(matches!(
            check("data/ttdb/vehicles/ttdb_vehicles_loose_1_1.TTPF"),
            Err(Error::Pool(_))
        ));
        for file in [
            "/levels.rpf",
            "c:/levels.rpf",
            "a/../levels.rpf",
            "./levels.rpf",
        ] {
            assert!(matches!(check(file), Err(Error::Path(_))), "{file}");
        }
        assert!(check(&"a".repeat(MAX_PATH + 1)).is_err());
    }

    #[test]
    fn manifest_names_the_stock_bytes() {
        let host = Memory::new();
        let title = Path::new("title");
        host.put(&title.join("levels.rpf"), b"0123456789".as_slice());
        let serve = [Serve {
            file: "levels.rpf".into(),
            offset: 2,
            bytes: b"ab".to_vec().into(),
        }];
        let got = entries(&host, title, &serve).unwrap();
        assert_eq!(
            got[0].stock_sha256,
            <[u8; SHA_LEN]>::from(Sha256::digest(b"23"))
        );
        let files = files(&got);
        let json: serde_json::Value =
            serde_json::from_slice(&files[&format!("{DIR}/{MANIFEST}")]).unwrap();
        assert_eq!(json["schema"], SCHEMA);
        let range = &json["ranges"][0];
        assert_eq!(range["file"], "levels.rpf");
        assert_eq!(range["offset"], "0x2");
        assert_eq!(
            files[&format!("{DIR}/{}", range["data"].as_str().unwrap())],
            b"ab"
        );
        assert!(self::files(&[]).is_empty());
        assert_eq!(range["expect_sha256"], hex(&Sha256::digest(b"23")));
        assert!(matches!(
            entries(
                &host,
                title,
                &[Serve {
                    file: "gone.rpf".into(),
                    ..serve[0].clone()
                }]
            ),
            Err(Error::Missing(_))
        ));
    }
}
