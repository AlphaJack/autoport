//! What a pack only describes, built from the player's own game files, into the cache.
//!
//! A car recipe's tables and stream parts with what it left out, a `VRV1` recipe's chunks, the
//! stamp of a build's inputs, and Czft's `.ctex` textures converted to vise-textures' `.dgtex`
//! with the game's texture pools, each from what `read/from_game.rs` read and decoded.
//! `load/from_game.rs` runs both.

use std::borrow::Borrow;
use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};

use autoport_ir::files::{Changes, Op, Sink};
use autoport_ir::hash::sha256;
use autoport_ir::ir::car_recipe::{self, Inputs, Pair, Part, PartPatch, Table};
use autoport_ir::ir::ctex;
use autoport_ir::ir::vrv1::{self, Block, Op as ChunkOp};
use autoport_ir::names::PATCHES_TXT;
use autoport_ir::text::last_part;

use autoport_ir::cache::from_game::LEFT_OUT;
use autoport_ir::cache::from_game::NAMES;
use autoport_ir::cache::from_game::STAMP;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A texture is in none of the game's vehicle pools.
    #[error("{name}: texture {key:016x} is in none of the game's vehicle pools")]
    NotInPools { name: String, key: u64 },
    /// A texture does not convert.
    #[error("{name}: {error}")]
    Ctex { name: String, error: ctex::Error },
}

/// Why a car recipe's files are not built.
#[derive(Debug, thiserror::Error)]
pub enum RecipeError {
    /// The game's bytes are not the ones the recipe was made for (another game version).
    #[error("{0}: the game's bytes are not the ones the recipe was made for; another game version")]
    NotStock(String),
    /// A patch of `installer/parts` is damaged, or its result is not the part the recipe names.
    #[error("{0}: damaged patch; download the pack again")]
    Patch(String),
}

/// Why a `VRV1` recipe's chunks are not built.
#[derive(Debug, thiserror::Error)]
pub enum ChunkError {
    /// A block's bytes reach past the stock blocks.
    #[error("damaged recipe")]
    Damaged,
    /// A rebuilt block is not the one the recipe names.
    #[error("damaged recipe: a rebuilt block is not the one the recipe names")]
    Rebuilt,
    /// The output folder can't be made.
    #[error("{0}")]
    Out(#[source] io::Error),
    /// A rebuilt block can't be written.
    #[error("{name}: {source}")]
    WriteBlock { name: String, source: io::Error },
    /// The list of the blocks can't be written.
    #[error("{0}")]
    WriteList(#[source] io::Error),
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

/// Changes the joined pieces of `t` into the table, every change and the result checked; with
/// the other car of the recipe (`pair`), its extra changes too.
///
/// # Errors
/// The game's bytes are not the ones the recipe was made for: another size, other bytes where a
/// change goes, or another result.
pub fn build_table(t: &Table, mut d: Vec<u8>, pair: Pair) -> Result<Vec<u8>, RecipeError> {
    if d.len() as u64 != t.size {
        return Err(RecipeError::NotStock(t.file.clone()));
    }
    let extra: &[car_recipe::Change] = match pair {
        Pair::Alone => &[],
        Pair::WithOther => &t.extra,
    };
    for c in t.changes.iter().chain(extra) {
        let end = c.at.checked_add(c.new.len());
        let Some(old) = end.and_then(|e| d.get_mut(c.at..e)) else {
            return Err(RecipeError::NotStock(t.file.clone()));
        };
        if !sha256(old).starts_with(&c.old) {
            return Err(RecipeError::NotStock(format!("{} at 0x{:x}", t.file, c.at)));
        }
        old.copy_from_slice(&c.new);
    }
    let want = match (pair, t.sha_both) {
        (Pair::WithOther, Some(both)) => both,
        _ => t.sha,
    };
    let got = sha256(&d);
    if got != want && !t.sha_also.contains(&got) {
        return Err(RecipeError::NotStock(t.file.clone()));
    }
    Ok(d)
}

/// Builds `part` from the game's stock file and its patch, decoded: copies of the stock bytes,
/// then a byte added to each byte of the output.
///
/// # Errors
/// A copy reaches past the stock file or the part, or the result is not the part the recipe names.
pub fn build_part(part: &Part, stock: &[u8], patch: &PartPatch) -> Result<Vec<u8>, RecipeError> {
    let damaged = || RecipeError::Patch(part.patch.clone());
    let mut out = vec![0u8; patch.size];
    for c in &patch.copies {
        let src = (stock.get(c.from..c.from.saturating_add(c.len))).ok_or_else(damaged)?;
        let dst = (out.get_mut(c.to..c.to.saturating_add(c.len))).ok_or_else(damaged)?;
        dst.copy_from_slice(src);
    }
    for (byte, add) in out.iter_mut().zip(&patch.adds) {
        *byte = byte.wrapping_add(*add);
    }
    if sha256(&out) != part.sha {
        return Err(damaged());
    }
    Ok(out)
}

/// The files of the car recipe `recipe` built from `from`, with its other car (`pair`) or alone.
///
/// Its tables and parts, and its `patches.txt` lists without the lines of a table left out (one
/// the car does not need, whose game bytes differ), as the installer's loader finds no file for
/// them.
///
/// # Errors
/// A table the car needs or a part does not build.
pub fn recipe_files(
    recipe: &car_recipe::Recipe,
    pair: Pair,
    from: Inputs,
) -> Result<Recipe, RecipeError> {
    let mut files = Vec::new();
    let mut left_out = Vec::new();
    let mut gone: Vec<&str> = Vec::new();
    for (t, (at, joined)) in recipe.tables.iter().zip(from.tables) {
        match build_table(t, joined, pair) {
            Ok(bytes) => files.push((at, bytes)),
            Err(_) if !t.needed => {
                left_out.push(format!("{}: left out: {}", t.file, t.without));
                gone.push(last_part(&t.file));
            }
            Err(e) => return Err(e),
        }
    }
    for (p, (at, stock, patch)) in recipe.parts.iter().zip(from.parts) {
        files.push((at, build_part(p, &stock, &patch)?));
    }
    let lists = (from.lists.into_iter())
        .map(|(at, lines)| {
            let kept = (lines.into_iter())
                .filter(|l| !gone.iter().any(|g| l.contains(g)))
                .collect();
            (at, kept)
        })
        .collect();
    Ok(Recipe {
        files,
        lists,
        left_out,
    })
}

/// The chunks of the `VRV1` recipe `table` into `out`.
///
/// `<at hex>.bin` per block, made by its ops (`ops(block)`) over the stock blocks decoded and
/// joined (`stock`), then `patches.txt` over them (decoded chunks of the archive). Each block
/// goes to `out` as it is made: a recipe rebuilds up to a gigabyte.
///
/// # Errors
/// A block's ops do not read or reach past the stock bytes, a block is not the one the recipe
/// names, or `out` can't be written.
pub fn chunks<E: From<ChunkError>>(
    out: &mut dyn Sink,
    (table, stock): (&vrv1::Recipe, &[u8]),
    mut ops: impl FnMut(&Block) -> Result<Vec<ChunkOp>, E>,
) -> Result<(), E> {
    out.dir(Path::new("")).map_err(ChunkError::Out)?;
    let mut list = format!("# rebuilt from a {} recipe\n", table.archive);
    for b in &table.blocks {
        let mut made = Vec::with_capacity(usize::try_from(b.size).unwrap_or(0));
        for op in ops(b)? {
            match op {
                ChunkOp::Fresh(bytes) => made.extend(bytes),
                ChunkOp::Copy { from, len } => {
                    let piece = (from.checked_add(len))
                        .and_then(|end| stock.get(from..end))
                        .ok_or(ChunkError::Damaged)?;
                    made.extend_from_slice(piece);
                }
            }
        }
        if sha256(&made) != b.after {
            return Err(ChunkError::Rebuilt.into());
        }
        let name = format!("{:x}.bin", b.at);
        if let Err(source) = out.file(Path::new(&name), &mut made.as_slice()) {
            return Err(ChunkError::WriteBlock { name, source }.into());
        }
        writeln!(list, "{}\t0x{:x}\t{}\t{name}", table.archive, b.at, b.size).ok();
    }
    out.file(Path::new(PATCHES_TXT), &mut list.as_bytes())
        .map_err(ChunkError::WriteList)?;
    Ok(())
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
