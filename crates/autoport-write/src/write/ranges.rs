//! Byte ranges vise-vfs serves from the package's `ranges/ranges.json` (`vise.byte_ranges.v1`;
//! `plugins/vise-vfs/README.md`, "Byte ranges").
//!
//! A range pack's bytes go to the game as they are, and so do the tables new cars share in game
//! files too large to stage whole. What vise-vfs does not take (a texture pool, past its budget)
//! has its archive entries rebuilt as files instead (`autoport_core::load::rebuild_ranges`). Each range
//! carries the SHA-256 of the game's bytes it replaces (`expect_sha256`), so vise-vfs skips it
//! after a game update.

use std::collections::BTreeMap;
use std::path::Path;

use sha2::{Digest, Sha256};

use autoport_ir::error;
use autoport_ir::error::FileError;
use autoport_ir::files::Files;
use autoport_ir::game;
use autoport_ir::ir::shared::Serve;
use autoport_ir::text::SHA_LEN;
use autoport_ir::text::hex_text;
use autoport_ir::vise::ranges::MAX_DATA;
use autoport_ir::vise::ranges::SCHEMA;
use autoport_ir::vise::ranges::{self as vfs, Refused};
use autoport_ir::vise::ranges::{DIR, MANIFEST};

/// Hex digits of a data file's SHA-256 in its name.
const NAME_HEX: usize = 16;

/// One range as vise-vfs takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub file: String,
    pub offset: u64,
    pub bytes: Vec<u8>,
    /// SHA-256 of the game's bytes the range replaces.
    pub stock_sha256: [u8; SHA_LEN],
}

/// Why ranges do not go to vise-vfs.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A texture pool (`.ttpf`).
    #[error("{0}: a texture pool, whose reads vise-textures serves")]
    Pool(String),
    /// A game file path vise-vfs rejects.
    #[error("{0}: a path vise-vfs does not take")]
    Path(String),
    /// The game file is not in the game folder.
    #[error("{0} not found in the game folder")]
    Missing(String),
    /// The game file can't be read there.
    #[error("{0}")]
    File(#[source] FileError),
}

/// Whether vise-vfs serves ranges of game file `file` ([`vfs::check`]).
///
/// # Errors
/// Why not.
pub fn check(file: &str) -> Result<(), Error> {
    vfs::check(file).map_err(|r| match r {
        Refused::Pool => Error::Pool(file.to_owned()),
        Refused::Path => Error::Path(file.to_owned()),
    })
}

/// `serve` as vise-vfs's ranges: each cut into pieces of at most [`MAX_DATA`], with the SHA-256 of
/// the bytes of the game in `game` each replaces.
///
/// # Errors
/// A range vise-vfs does not take ([`check`]), or its game file can't be read.
pub fn entries(fs: &dyn Files, game: &Path, serve: &[Serve]) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    for s in serve {
        check(&s.file)?;
        let path = game::find_game_file(fs, game, &s.file)
            .ok_or_else(|| Error::Missing(s.file.clone()))?;
        let mut offset = s.offset;
        for piece in s.bytes.chunks(MAX_DATA) {
            let stock = fs
                .read_at(&path, offset, piece.len())
                .map_err(|e| Error::File(error::at(&path)(e)))?;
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
        let mut name = hex_text(&Sha256::digest(&e.bytes));
        name.truncate(NAME_HEX);
        name.push_str(".bin");
        ranges.push(serde_json::json!({
            "file": e.file,
            "offset": format!("{:#x}", e.offset),
            "data": name,
            "expect_sha256": hex_text(&e.stock_sha256),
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
    use autoport_ir::files::Memory;
    use autoport_ir::vise::ranges::MAX_PATH;

    #[test]
    fn takes_game_paths_but_pools() {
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
        let game = Path::new("title");
        host.put(&game.join("levels.rpf"), b"0123456789".as_slice());
        let serve = [Serve {
            file: "levels.rpf".into(),
            offset: 2,
            bytes: b"ab".to_vec().into(),
        }];
        let got = entries(&host, game, &serve).unwrap();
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
        assert_eq!(range["expect_sha256"], hex_text(&Sha256::digest(b"23")));
        assert!(matches!(
            entries(
                &host,
                game,
                &[Serve {
                    file: "gone.rpf".into(),
                    ..serve[0].clone()
                }]
            ),
            Err(Error::Missing(_))
        ));
    }
}
