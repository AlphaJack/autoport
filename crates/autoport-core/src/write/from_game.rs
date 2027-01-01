//! What a pack only describes, built from the player's own game files, into the cache.
//!
//! A car recipe's files with what it left out, the stamp of a build's inputs, and Czft's `.ctex`
//! textures (decoded by `read/from_game.rs`) converted to vise-textures' `.dgtex` with the game's
//! texture pools. `load/from_game.rs` runs both.

use std::borrow::Borrow;
use std::path::{Path, PathBuf};

use crate::files::{Changes, Op};
use crate::ir::ctex;

/// The stamp of a build's inputs, in its folder.
pub const STAMP: &str = ".inputs";
/// What a car recipe left out, one line each, in its output.
pub const LEFT_OUT: &str = ".left-out";
/// The names of the name-only textures of a conversion, one hex key a line.
pub const NAMES: &str = ".names";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A texture is in none of the game's vehicle pools.
    #[error("{name}: texture {key:016x} is in none of the game's vehicle pools")]
    NotInPools { name: String, key: u64 },
    /// A texture does not convert.
    #[error("{name}: {error}")]
    Ctex { name: String, error: ctex::Error },
}

/// Writes `lines` to `at`, one per line.
fn lines_write<S: Borrow<str>>(at: PathBuf, lines: &[S]) -> Op {
    Op::Write {
        at,
        bytes: lines.join("\n").into_bytes().into(),
    }
}

/// The stamp of the inputs of the build in `dir`.
#[must_use]
pub fn stamp(dir: &Path, inputs: String) -> Op {
    Op::Write {
        at: dir.join(STAMP),
        bytes: inputs.into_bytes().into(),
    }
}

/// The files of a car recipe built into `out`.
#[derive(Debug)]
pub struct Recipe {
    /// Its tables and stream parts, by where they go.
    pub files: Vec<(PathBuf, Vec<u8>)>,
    /// Its `patches.txt` lists' lines, by where they go.
    pub lists: Vec<(PathBuf, Vec<String>)>,
    /// What it left out.
    pub left_out: Vec<String>,
}

/// A car recipe's files into `out`, in place of what was there: `made`, and the stamp of its
/// `inputs` last.
#[must_use]
pub fn recipe(out: &Path, made: Recipe, inputs: String) -> Changes {
    let mut ops = vec![Op::Remove(out.to_path_buf())];
    ops.extend(made.files.into_iter().map(|(at, bytes)| Op::Write {
        at,
        bytes: bytes.into(),
    }));
    ops.extend(made.lists.into_iter().map(|(at, l)| lines_write(at, &l)));
    ops.push(lines_write(out.join(LEFT_OUT), &made.left_out));
    ops.push(stamp(out, inputs));
    Changes {
        ops,
        undo: Vec::new(),
    }
}

/// The `.dgtex` of every texture with pieces in the `.ctex` `files`, by the game's `pools`,
/// written into `out` with the stamp of their `inputs`; the number written and the names of the
/// name-only textures.
///
/// # Errors
/// A texture is in none of the pools, or does not convert.
pub fn convert(
    files: &[ctex::File],
    pools: &[(String, ctex::Pool)],
    out: &Path,
    inputs: &str,
) -> Result<(Changes, usize, Vec<u64>), Error> {
    let (mut converted, mut names) = (0usize, Vec::new());
    let mut ops = vec![Op::Remove(out.to_path_buf()), Op::Dir(out.to_path_buf())];
    for f in files {
        for t in &f.textures {
            if t.pieces.is_empty() {
                if !names.contains(&t.key) {
                    names.push(t.key);
                }
                continue;
            }
            let dgtex = pools
                .iter()
                .find_map(|(rel, p)| crate::write::dgtex::to_dgtex(t, p, rel))
                .ok_or_else(|| Error::NotInPools {
                    name: f.name.clone(),
                    key: t.key,
                })?
                .map_err(|error| Error::Ctex {
                    name: f.name.clone(),
                    error,
                })?;
            ops.push(Op::Write {
                at: out.join(format!("{}_{:016x}.dgtex", f.stem, t.key)),
                bytes: dgtex.into(),
            });
            converted += 1;
        }
    }
    let list: Vec<String> = names.iter().map(|n| format!("{n:016x}\n")).collect();
    let list = list.concat();
    ops.push(Op::Write {
        at: out.join(NAMES),
        bytes: list.into_bytes().into(),
    });
    ops.push(Op::Write {
        at: out.join(STAMP),
        bytes: bytes::Bytes::copy_from_slice(inputs.as_bytes()),
    });
    let changes = Changes {
        ops,
        undo: vec![Op::Remove(out.to_path_buf())],
    };
    Ok((changes, converted, names))
}
