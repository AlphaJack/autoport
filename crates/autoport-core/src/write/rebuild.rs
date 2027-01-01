//! Game entries written again: an entry's chunks recompressed in their stock room
//! ([`Archives::rewrite_entry`]), and a component's changes rebuilt as loose files.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use vicerpf_core::crypto::ctr_stripes;
use vicerpf_core::exe::{Exe, MAGIC_ENC};
use vicerpf_core::rpf::{Archive, Entry, Source, TocPatch, added_entry};
use vicerpf_core::write::{Change, rebuild};

use crate::cache::Cache;
use crate::error::{self, FileError};
use crate::files::{Files, Host, Op};
use crate::game::{
    Appended, Archives, ChunkAt, EXE, Error, HEAD_SHOWN, Hit, OpenError, Parts, Patches, TABLE,
    ZLIB, chunked, find_game_file, loose, untyped_ext,
};
use crate::ir::ctex::{self, Pools};
use crate::ir::{Range, dfx2};
use crate::read::formats::opensix::{self, Add, Appended as AppendedFile, Redirect};
use crate::span::Span;

mod edited;
mod errors;
mod pieces;
use edited::Edited;
pub use errors::{ChangeError, EditError, RebuildError, RewriteError};
pub use pieces::PiecesError;

impl Archives {
    /// The bytes to lay over `entry`'s stored bytes so the game reads `new` from it: every chunk
    /// whose decoded bytes change, recompressed into its stock room (`rechunk.rs`) and encrypted
    /// as the entry is. Returns the game file (`data.rpf`) and the patches, checked by reading them
    /// back.
    ///
    /// # Errors
    /// `new` is not the entry's size (the archive's chunk table would change), a chunk does not fit
    /// or uses another codec, or the read back differs.
    pub fn rewrite_entry(
        &self,
        archive: usize,
        entry: &Entry,
        new: &[u8],
    ) -> Result<(String, Patches), RewriteError> {
        let name = format!("{}/{:016x}", self.label(archive), entry.name);
        if new.len() as u64 != entry.size {
            return Err(RewriteError::EntrySize {
                name,
                new: new.len(),
                old: entry.size,
            });
        }
        // settles the cipher tables, too
        let old = self.read_entry(archive, entry)?;
        let ar = &self.opened[archive];
        let mut plain = ar.read_raw(entry).map_err(Error::Archive)?;
        let chunked = chunked(entry);
        let start = usize::try_from(entry.stored.saturating_sub(chunked)).unwrap_or(0);
        let crypt = |d: &mut [u8]| -> Result<(), Error> {
            if let Some(c) = &entry.cipher {
                let key = self.exe.key(c.key, MAGIC_ENC).map_err(Error::Archive)?;
                ctr_stripes(self.exe.enc(), key, &c.iv, &mut d[start..], c.stripes);
            }
            Ok(())
        };
        crypt(&mut plain)?;
        let (mut at, mut dec) = (start, 0usize);
        let mut changed = Vec::new();
        for (k, c) in entry.chunks.iter().enumerate() {
            let (size, stored, pad) = (c.size as usize, c.stored as usize, c.pad as usize);
            let (was, now) = (&old[dec..dec + size], &new[dec..dec + size]);
            if was != now {
                let bytes = match c.codec {
                    0 if size <= stored => now.to_vec(),
                    ZLIB => {
                        let room = crate::write::rechunk::Room { stored, pad };
                        crate::write::rechunk::zlib_into(now, room).map_err(|error| {
                            RewriteError::Rechunk {
                                name: name.clone(),
                                chunk: k,
                                error,
                            }
                        })?
                    }
                    codec => {
                        return Err(RewriteError::Codec {
                            name,
                            chunk: k,
                            codec,
                        });
                    }
                };
                plain[at..at + bytes.len()].copy_from_slice(&bytes);
                changed.push(at..at + bytes.len());
            }
            at += stored + pad;
            dec += size;
        }
        if dec != new.len() {
            return Err(RewriteError::Coverage { name });
        }
        crypt(&mut plain)?;
        let file = ar.label.split('/').next().unwrap_or_default().to_owned();
        let base = ar.base + entry.offset;
        let patches: Patches = changed
            .into_iter()
            .map(|r| (base + r.start as u64, plain[r].to_vec()))
            .collect();
        if self.read_patched(archive, entry, patches.clone())? != new {
            return Err(RewriteError::ReadBack { name });
        }
        Ok((file, patches))
    }

    /// The game file of the top-level archive `archive` rebuilt whole (vicerpf `rebuild`), with
    /// `changes` (entry, new decoded bytes) in place of those entries' contents, of any size.
    /// Its table is written anew, in the clear: the game loads it only with its signature check
    /// off (`signature.rs`). Returns the file's name and bytes.
    ///
    /// # Errors
    /// `archive` is nested, or vicerpf can't rebuild it.
    pub fn rebuild_file(
        &self,
        archive: usize,
        changes: Vec<(Entry, Vec<u8>)>,
    ) -> Result<(String, Vec<u8>), Error> {
        let ar = &self.opened[archive];
        if ar.label.contains('/') || ar.base != 0 {
            return Err(Error::Nested(ar.label.clone()));
        }
        let changes = changes
            .into_iter()
            .map(|(e, bytes)| Change {
                name: e.name,
                hash32: e.hash32,
                ty: e.ty,
                bytes,
                raw: false,
            })
            .collect();
        let mut out = Vec::new();
        rebuild(&self.exe, ar, changes, &mut out).map_err(Error::Archive)?;
        Ok((ar.label.clone(), out))
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rebuilt {
    /// Loose resources written.
    pub files: usize,
    /// Byte ranges written for vise-vfs instead of loose files ([`SERVE`]).
    pub ranges: usize,
    /// Resources left out, and why.
    pub skipped: Vec<String>,
    /// Entries written as loose files though byte ranges were tried, and why.
    pub notes: Vec<String>,
    /// Taken from an earlier start: nothing it depends on changed.
    pub cached: bool,
}

const STAMP: &str = ".inputs";
const SKIPPED: &str = ".skipped";
const NOTES: &str = ".notes";
/// Where a rebuild keeps the byte ranges it serves instead of loose files, one file each named
/// `<game file>@<offset hex>`.
pub const SERVE: &str = ".serve";

/// Sizes and times of everything a rebuild reads: the same means the same output.
/// `pack` is the component's file or folder, `raw` its ranges.
fn stamp(fs: &dyn Files, pack: &Path, raw: &[&Range], game_dir: &Path) -> String {
    let mut paths: Vec<PathBuf> = vec![pack.to_path_buf(), game_dir.join(EXE)];
    paths.extend(raw.iter().map(|r| r.data.path.clone()));
    paths.extend(
        raw.iter()
            .filter_map(|r| find_game_file(fs, game_dir, &r.file)),
    );
    paths.sort();
    paths.dedup();
    // rebuilds from before ranges were noted are made again
    format!(
        "{}\n{}",
        crate::write::overlay::NOTES,
        crate::files::file_stamps(fs, paths)
    )
}

/// How many files the built folder `out` holds, leaving out Autoport's own (`.inputs`,
/// `.requests` ...).
pub(crate) fn built_files(fs: &dyn Files, out: &Path) -> usize {
    crate::files::files_under(fs, out)
        .iter()
        .filter(|f| {
            !f.strip_prefix(out)
                .is_ok_and(|r| r.to_string_lossy().starts_with('.'))
        })
        .count()
}

/// The rebuild in `out` from an earlier start, when nothing it depends on changed.
fn cached(fs: &dyn Files, out: &Path, inputs: &str) -> Option<Rebuilt> {
    if !fs.read_string(&out.join(STAMP)).is_ok_and(|s| s == inputs) {
        return None;
    }
    let files = built_files(fs, out);
    let lines = |name: &str| -> Vec<String> {
        (fs.read_string(&out.join(name)).unwrap_or_default().lines())
            .filter(|l| !l.is_empty())
            .map(str::to_owned)
            .collect()
    };
    Some(Rebuilt {
        files,
        ranges: crate::files::files_under(fs, &out.join(SERVE)).len(),
        skipped: lines(SKIPPED),
        notes: lines(NOTES),
        cached: true,
    })
}

/// The byte ranges the rebuild in `out` serves instead of loose files ([`SERVE`]); a file named
/// otherwise is left out.
pub(crate) fn served(fs: &dyn Files, out: &Path) -> Vec<crate::write::apply::Serve> {
    let dir = out.join(SERVE);
    let mut found = crate::files::files_under(fs, &dir);
    found.sort();
    found
        .into_iter()
        .filter_map(|f| {
            let name = f.file_name()?.to_str()?;
            let (file, offset) = name.rsplit_once('@')?;
            let offset = u64::from_str_radix(offset, crate::text::HEX).ok()?;
            Some(crate::write::apply::Serve {
                file: file.to_owned(),
                offset,
                bytes: fs.read(&f).ok()?,
            })
        })
        .collect()
}

fn open_game<'a>(
    fs: &dyn Files,
    game_dir: &Path,
    game: &'a mut Option<Result<Archives, OpenError>>,
) -> Result<&'a mut Archives, OpenError> {
    game.get_or_insert_with(|| Archives::open(fs, game_dir))
        .as_mut()
        .map_err(|e| e.clone())
}

fn fresh(host: &dyn Host, out: &Path) -> Result<(), FileError> {
    let ops = vec![Op::Remove(out.to_path_buf()), Op::Dir(out.to_path_buf())];
    crate::files::apply(host, out, ops)
}

/// Writes `entry`'s loose file `<name>.<ext>` with decoded `data` into `out` (an audio metadata
/// file: `overrides/<its path>`, for vise-vfs's loose mount, with the ranges it changes noted), or
/// notes why not.
fn write_entry(
    host: &dyn Host,
    game: &Archives,
    out: &Path,
    (archive, entry): (usize, &Entry),
    name: &str,
    data: &[u8],
    done: &mut Rebuilt,
) -> Result<(), RebuildError> {
    if entry.ty.is_none()
        && untyped_ext(data).is_none()
        && let Some(rel) = game.rel_path(archive, entry, data)
    {
        let path = out.join(crate::write::package::OVERRIDES).join(&rel);
        crate::files::write(host, &path, data)?;
        // so another pack's ranges of the same file can be laid beside these (`overlay.rs`)
        let stock = game.read_entry(archive, entry)?;
        crate::write::overlay::note(
            host,
            out,
            &rel,
            crate::write::overlay::Change {
                stock: &stock,
                new: data,
            },
        )?;
        done.files += 1;
        return Ok(());
    }
    let Some(ext) = entry
        .ty
        .and_then(|t| game.ext(t))
        .or_else(|| untyped_ext(data))
    else {
        let head = data
            .iter()
            .take(HEAD_SHOWN)
            .fold(String::new(), |mut h, b| {
                write!(h, "{b:02x}").ok();
                h
            });
        done.skipped.push(format!(
            "{name}: a type the game's table does not name (starts {head})"
        ));
        return Ok(());
    };
    let bytes = loose(entry, data).map_err(|error| RebuildError::Loose {
        name: format!("{name}.{ext}"),
        error,
    })?;
    crate::files::write(host, &out.join(format!("{name}.{ext}")), bytes)?;
    done.files += 1;
    Ok(())
}

/// Writes a `.dgtex` (vise-textures, replace) for every texture of a pool the ranges change. Each
/// range must be whole stored chunks or whole records of the pool (an s21 `.s21patch` changes a
/// livery's chunks and its record's format); chunks of a changed texture the pack leaves alone
/// are the game's own.
fn pool_textures(
    host: &dyn Host,
    (serve, mut pools): (Vec<crate::write::apply::Serve>, Pools),
    out: &Path,
    done: &mut Rebuilt,
) -> Result<(), RebuildError> {
    let mut by_file: BTreeMap<String, Vec<crate::write::apply::Serve>> = BTreeMap::new();
    for s in serve {
        by_file.entry(s.file.clone()).or_default().push(s);
    }
    for (file, serve) in by_file {
        let ctex::GamePool { path, pool } = pools
            .remove(&file)
            .ok_or_else(|| RebuildError::NoPool(file.clone()))?;
        let mut pool = pool?;
        let PoolChanges {
            chunks: changed,
            records,
        } = changed_parts(&pool, &file, serve)?;
        let mut textures = std::collections::BTreeSet::new();
        for (key, record) in records {
            if !pool.set_record(key, record) {
                return Err(RebuildError::RecordMoved { file, key });
            }
            textures.insert(key);
        }
        for &i in changed.keys() {
            textures.insert(pool.texture_of(pool.chunks[i].va).ok_or_else(|| {
                RebuildError::ChunkOwner {
                    file: file.clone(),
                    chunk: i,
                }
            })?);
        }
        let rel = file.replace('/', "\\");
        for key in textures {
            let tex = pool_texture(&pool, &file, host, &path, key, &changed)?;
            let dgtex = crate::write::dgtex::to_dgtex(&tex, &pool, &rel).ok_or_else(|| {
                RebuildError::NoTexture {
                    file: file.clone(),
                    key,
                }
            })??;
            crate::files::write(host, &out.join(format!("0x{key:016x}.dgtex")), dgtex)?;
            done.files += 1;
        }
    }
    Ok(())
}

/// What the ranges put in a pool: the stored bytes of whole chunks, by chunk, and whole records
/// of its table, by texture.
#[derive(Debug, Default)]
struct PoolChanges {
    chunks: BTreeMap<usize, Vec<u8>>,
    records: BTreeMap<u64, [u8; ctex::RECORD]>,
}

/// What the ranges put in `pool`: each range is whole stored chunks or whole records.
fn changed_parts(
    pool: &ctex::Pool,
    file: &str,
    serve: Vec<crate::write::apply::Serve>,
) -> Result<PoolChanges, RebuildError> {
    let mut changed = PoolChanges::default();
    for s in serve {
        let mut at = s.offset;
        let mut rest: &[u8] = &s.bytes;
        while !rest.is_empty() {
            let not_whole = || RebuildError::NotWholeChunks {
                file: file.to_owned(),
                at,
            };
            if let Some(key) = pool.record_key_at(at) {
                let (record, tail) = rest
                    .split_first_chunk::<{ ctex::RECORD }>()
                    .ok_or_else(not_whole)?;
                changed.records.insert(key, *record);
                rest = tail;
                at += ctex::RECORD as u64;
                continue;
            }
            let (i, len) = pool
                .stored_chunk(at)
                .filter(|&(_, len)| len <= rest.len() as u64)
                .ok_or_else(not_whole)?;
            let n = usize::try_from(len)?;
            changed.chunks.insert(i, rest[..n].to_vec());
            rest = &rest[n..];
            at += len;
        }
    }
    Ok(changed)
}

/// Texture `key` of `pool` (in `path`) with the `changed` chunks in place of the game's, decoded.
fn pool_texture(
    pool: &ctex::Pool,
    file: &str,
    fs: &dyn Files,
    path: &Path,
    key: u64,
    changed: &BTreeMap<usize, Vec<u8>>,
) -> Result<ctex::Texture, RebuildError> {
    let base = pool.base(key).ok_or_else(|| RebuildError::NotPlaced {
        file: file.to_owned(),
        key,
    })?;
    let (mut pieces, mut data) = (Vec::new(), Vec::new());
    for i in pool.chunks_of(key) {
        let c = pool.chunks[i];
        let stored = if let Some(b) = changed.get(&i) {
            b.clone()
        } else {
            let (_, len) = pool.stored_chunk(c.off).ok_or(RebuildError::ChunkEnd)?;
            read_at(fs, path, Span { at: c.off, len })?
        };
        let before = data.len();
        std::io::Read::read_to_end(
            &mut flate2::read::ZlibDecoder::new(stored.as_slice()),
            &mut data,
        )
        .map_err(|source| RebuildError::Inflate {
            file: file.to_owned(),
            chunk: i,
            key,
            source,
        })?;
        if (data.len() - before) as u64 != c.size {
            return Err(RebuildError::InflateSize {
                file: file.to_owned(),
                chunk: i,
                key,
            });
        }
        pieces.push(ctex::Piece {
            offset: c.off,
            compressed: u32::try_from(stored.len())?,
            size: u32::try_from(c.size)?,
            place: u32::try_from(c.va - base)?,
        });
    }
    Ok(ctex::Texture { key, pieces, data })
}

fn read_at(fs: &dyn Files, path: &Path, span: Span<u64>) -> Result<Vec<u8>, RebuildError> {
    let Span { at: offset, len } = span;
    let len = usize::try_from(len)?;
    fs.read_at(path, offset, len).map(Vec::from).map_err(|e| {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            RebuildError::CutShort { offset }
        } else {
            RebuildError::Read(e)
        }
    })
}

/// A pack's ranges change their entries together: leaving one out would load half a change.
fn whole(r: Rebuilt) -> Result<Rebuilt, RebuildError> {
    if r.skipped.is_empty() {
        Ok(r)
    } else {
        Err(RebuildError::Partial(r.skipped))
    }
}

fn finish(
    host: &dyn Host,
    out: &Path,
    done: Rebuilt,
    inputs: &str,
) -> Result<Rebuilt, RebuildError> {
    if done.files == 0 && done.ranges == 0 {
        return Err(RebuildError::Nothing(done.skipped));
    }
    let write = |name: &str, text: &str| crate::files::write(host, &out.join(name), text);
    write(SKIPPED, &done.skipped.join("\n"))?;
    write(NOTES, &done.notes.join("\n"))?;
    write(STAMP, inputs)?;
    Ok(done)
}

/// Rebuilds the resources a `patches.txt` component changes into `out` as loose files for vise-vfs.
///
/// They are named by resource (`<name>.<ext>`, `0x<key>.<ext>` when the name is not known). `game`
/// is opened only when the inputs changed since the last rebuild.
///
/// # Errors
/// A piece does not fall on a chunk of the player's game (another version), the game can't be
/// read, or nothing could be rebuilt.
pub fn rebuild_patches(
    host: &dyn Host,
    c: &crate::model::Component,
    game_dir: &Path,
    game: &mut Option<Result<Archives, OpenError>>,
    out: &Path,
) -> Result<Rebuilt, RebuildError> {
    let raw: Vec<&Range> = c.ranges.iter().collect();
    let inputs = stamp(host, &c.path, &raw, game_dir);
    if let Some(r) = cached(host, out, &inputs) {
        return Ok(r);
    }
    let game = open_game(host, game_dir, game)?;
    // pieces per resource, in the order the pack lists them
    let mut groups: Vec<(ChunkAt, Vec<(usize, &Range)>)> = Vec::new();
    for r in &c.ranges {
        let at = game.chunk_at(&r.file, r.offset)?;
        if u64::from(at.entry.chunks[at.chunk].size) != r.len {
            return Err(RebuildError::ChunkSize {
                file: r.file.clone(),
                offset: r.offset,
                pack: r.len,
                game: at.entry.chunks[at.chunk].size,
            });
        }
        let key = (at.archive, at.entry.name);
        if let Some((_, v)) = groups
            .iter_mut()
            .find(|(g, _)| (g.archive, g.entry.name) == key)
        {
            v.push((at.chunk, r));
        } else {
            let k = at.chunk;
            groups.push((at, vec![(k, r)]));
        }
    }
    fresh(host, out)?;
    let mut done = Rebuilt::default();
    for (at, pieces) in &groups {
        let e = &at.entry;
        let stems: Vec<String> = pieces
            .iter()
            .filter_map(|(_, r)| Some(r.data.path.file_stem()?.to_string_lossy().into_owned()))
            .collect();
        let name = crate::game::stock::resource_name(e.name, stems.iter().map(String::as_str))
            .unwrap_or_else(|| format!("0x{:016x}", e.name));
        let data: Vec<bytes::Bytes> = pieces
            .iter()
            .map(|(_, r)| crate::write::apply::load(host, &r.data))
            .collect::<Result<_, _>>()?;
        let pieces: Vec<(usize, &[u8])> = pieces
            .iter()
            .zip(&data)
            .map(|((k, _), d)| (*k, &d[..]))
            .collect();
        let stock = game.read(at)?;
        let decoded = pieces::put_chunks(&stock, &at.sizes(), &pieces).map_err(|error| {
            RebuildError::Pieces {
                name: name.clone(),
                error,
            }
        })?;
        write_entry(host, game, out, (at.archive, e), &name, &decoded, &mut done)?;
    }
    finish(host, out, done, &inputs)
}

/// Rebuilds the archive entries a raw-range component changes into `out` as loose files.
///
/// This is for hosts that cannot serve byte ranges. Raw-range components are byte patches, XOR
/// deltas and before/after blocks; `raw` is its cars' ranges ([`crate::ir::Car::raw`]),
/// `stock_pools` the game's texture pools they change, read, and `pack` its file or folder. The ranges are checked against the stock bytes first, as when they are
/// served.
///
/// # Errors
/// A range is not over the stock bytes, falls outside one entry or on an archive's index, or a
/// patched entry does not decode.
pub fn rebuild_ranges(
    host: &dyn Host,
    pack: &Path,
    (raw, stock_pools): (&[&Range], Pools),
    game_dir: &Path,
    game: &mut Option<Result<Archives, OpenError>>,
    cache: Cache<'_>,
    out: &Path,
) -> Result<Rebuilt, RebuildError> {
    let inputs = stamp(host, pack, raw, game_dir);
    if let Some(r) = cached(host, out, &inputs) {
        return whole(r);
    }
    let prepared = crate::write::apply::prepare(host, raw.iter().copied(), game_dir, cache)?;
    if prepared.serve.is_empty() {
        return Err(RebuildError::Installed);
    }
    let game = open_game(host, game_dir, game)?;
    // the pack's bytes per entry
    let mut groups: Vec<(usize, Entry, Patches)> = Vec::new();
    let mut pools: Vec<crate::write::apply::Serve> = Vec::new();
    for s in prepared.serve {
        // texture pools are no archives: their textures are staged for vise-textures
        if ctex::is_pool(&s.file) {
            pools.push(s);
            continue;
        }
        let end = s.offset + s.bytes.len() as u64;
        let (archive, entry) = match game.hit(&s.file, s.offset)? {
            Hit::Entry {
                archive,
                entry,
                start,
            } if end <= start + entry.stored => (archive, entry),
            Hit::Entry { entry, .. } => {
                return Err(RebuildError::SpansPast {
                    file: s.file,
                    offset: s.offset,
                    resource: entry.name,
                });
            }
            Hit::Index { archive } => {
                return Err(RebuildError::ChangesIndex {
                    file: s.file,
                    offset: s.offset,
                    archive: game.label(archive).to_owned(),
                });
            }
        };
        if let Some((_, _, v)) = groups
            .iter_mut()
            .find(|(a, e, _)| *a == archive && e.name == entry.name)
        {
            v.push((s.offset, s.bytes.to_vec()));
        } else {
            groups.push((archive, entry, vec![(s.offset, s.bytes.to_vec())]));
        }
    }
    fresh(host, out)?;
    let mut done = Rebuilt::default();
    pool_textures(host, (pools, stock_pools), out, &mut done)?;
    for (archive, e, patches) in groups {
        let name = crate::game::stock::resource_name(e.name, [])
            .unwrap_or_else(|| format!("0x{:016x}", e.name));
        let decoded =
            game.read_patched(archive, &e, patches)
                .map_err(|error| RebuildError::Patched {
                    name: name.clone(),
                    error,
                })?;
        write_entry(host, game, out, (archive, &e), &name, &decoded, &mut done)?;
    }
    // the pack's ranges change these entries together: leaving one out would load half a change
    if !done.skipped.is_empty() {
        return Err(RebuildError::Partial(done.skipped));
    }
    finish(host, out, done, &inputs)
}

/// Fails unless the game file at `path` has the size and header `a` was made for.
fn check_stock(fs: &dyn Files, path: &Path, a: &AppendedFile) -> Result<(), RebuildError> {
    let size = fs.meta(path).map_err(error::at(path))?.len;
    let head = fs
        .read_at(path, 0, opensix::HEADER_LEN)
        .map_err(error::at(path))?;
    if size != a.size || head[..] != a.header {
        return Err(RebuildError::NotStock(a.file.clone()));
    }
    Ok(())
}

/// Where an `OpenSix` Lite component's new entries go in its rebuilt folder, by key
/// (`addon/0x<key>.<ext>`): their names are not known.
pub const ADDON: &str = "addon";
/// Bumped when the same inputs rebuild to other files.
const REDIRECTS_VERSION: &str = "redirects 2";

/// The redirects of archive `id` as patches of its table of contents.
fn toc_patches(redirects: &[Redirect], id: u64) -> Vec<TocPatch<'_>> {
    redirects
        .iter()
        .filter(|r| r.archive == id)
        .map(|r| TocPatch {
            record_at: r.record_at,
            record: &r.record,
            row: r
                .row
                .as_ref()
                .map(|(at, kind, items)| (*at, *kind, &items[..])),
        })
        .collect()
}

/// The DFX2 edits of the data an `OpenSix` Lite pack appends to a game file (its car fix's).
#[derive(Debug)]
pub struct FileEdits {
    /// The game file, e.g. `levels.rpf`.
    pub file: String,
    /// The files of edits, joined in this order.
    pub parts: Vec<PathBuf>,
    pub edits: dfx2::Edits,
}

/// What an `OpenSix` Lite component's rebuild reads, as the stamp of its output: its list, the
/// game's executable, each game file and the data appended to it, and the edits of that data.
fn redirect_inputs(
    host: &dyn Host,
    c: &crate::model::Component,
    (files, edits): (&[AppendedFile], &[FileEdits]),
    game_dir: &Path,
) -> String {
    let mut paths = vec![c.path.join(opensix::LIST), game_dir.join(EXE)];
    for a in files {
        paths.extend(a.data.iter().cloned());
        paths.extend(find_game_file(host, game_dir, &a.file));
    }
    paths.extend(edits.iter().flat_map(|e| e.parts.iter().cloned()));
    format!(
        "{REDIRECTS_VERSION}\n{}",
        crate::files::file_stamps(host, paths)
    )
}

/// The game file at `path` read with the data `a` appends to it.
fn appended(
    host: &dyn Host,
    path: &Path,
    a: &AppendedFile,
) -> Result<Arc<dyn Source>, RebuildError> {
    let shared = host.shared();
    let data = Parts::new(&shared, &a.data).map_err(error::at(path))?;
    Ok(Arc::new(Appended {
        inner: Arc::new(crate::files::Source {
            files: shared,
            path: path.to_path_buf(),
        }),
        at: a.at,
        data: Arc::new(data),
    }))
}

/// `e` of `ar` decoded (`name` names it), with the changes of `edited` when they change it.
fn read_entry(
    exe: &Exe,
    (ar, e): (&Archive, &Entry),
    edited: Option<&Edited<'_>>,
    name: &str,
) -> Result<Vec<u8>, RebuildError> {
    match edited.filter(|ed| ed.touches(ar, e)) {
        Some(ed) => ed.read(ar, e).map_err(|error| RebuildError::Edited {
            name: name.to_owned(),
            error,
        }),
        None => ar.read(exe, e).map_err(|error| RebuildError::Patched {
            name: name.to_owned(),
            error: Error::Archive(error),
        }),
    }
}

/// Rebuilds the entries an `OpenSix` Lite component redirects and adds into `out` as loose files.
///
/// They are read from the game's files with the pack's data appended, and with the changes of the
/// edits of that data when the component is a car fix.
///
/// # Errors
/// A game file is not the one the pack was made for, an entry's archive is not in the game,
/// an entry does not decode, or the edits are not for that data.
pub fn rebuild_redirects(
    host: &dyn Host,
    c: &crate::model::Component,
    (redirects, adds, files, edits): (&[Redirect], &[Add], &[AppendedFile], &[FileEdits]),
    game_dir: &Path,
    game: &mut Option<Result<Archives, OpenError>>,
    out: &Path,
) -> Result<Rebuilt, RebuildError> {
    let inputs = redirect_inputs(host, c, (files, edits), game_dir);
    if let Some(r) = cached(host, out, &inputs) {
        return whole(r);
    }
    let game = open_game(host, game_dir, game)?;
    fresh(host, out)?;
    let mut done = Rebuilt::default();
    let mut left: Vec<u64> = redirects
        .iter()
        .map(|r| r.archive)
        .chain(adds.iter().map(|a| a.archive))
        .collect();
    left.sort_unstable();
    left.dedup();
    for a in files {
        let path = find_game_file(host, game_dir, &a.file)
            .ok_or_else(|| Error::NotFound(a.file.clone()))?;
        check_stock(host, &path, a)?;
        let src = appended(host, &path, a)?;
        let edited = (edits.iter().find(|x| x.file == a.file)).map(|x| Edited {
            edits: &x.edits,
            at: a.at,
        });
        for id in left.clone() {
            let Some(i) = game.archive_with_id(&a.file, id)? else {
                continue;
            };
            let ar = &game.opened[i];
            let ar = Archive::open_source(
                &game.exe,
                src.clone(),
                &path,
                ar.base,
                ar.len,
                ar.label.clone(),
            )
            .map_err(Error::Archive)?;
            let patches = toc_patches(redirects, id);
            for (k, e) in ar
                .patched_entries(&game.exe, &patches)
                .map_err(Error::Archive)?
            {
                let known = crate::game::stock::resource_name(e.name, []);
                let by_key = known.is_none();
                let name = known.unwrap_or_else(|| format!("0x{:016x}", e.name));
                let data = read_entry(&game.exe, (&ar, &e), edited.as_ref(), &name)?;
                let stock = game.opened[i].entries.get(k).cloned();
                let redirected = Redirection {
                    stock: stock.as_ref().filter(|s| by_key && s.name == e.name),
                    entry: &e,
                    data: &data,
                };
                if !table_ranges(host, game, (i, redirected), out, &mut done)? {
                    write_entry(host, game, out, (i, &e), &name, &data, &mut done)?;
                }
            }
            for add in adds.iter().filter(|a| a.archive == id) {
                let from = (&ar, i, edited.as_ref());
                write_added(host, game, from, add, out, &mut done)?;
            }
            left.retain(|a| *a != id);
        }
    }
    if let Some(id) = left.first() {
        return Err(RebuildError::NoArchive(*id));
    }
    // the redirects change these entries together: leaving one out would load half a car
    if !done.skipped.is_empty() {
        return Err(RebuildError::Partial(done.skipped));
    }
    finish(host, out, done, &inputs)
}

/// A redirected entry: the game's own of its name (None when its name is known), the entry as
/// redirected, and its decoded bytes.
#[derive(Clone, Copy)]
struct Redirection<'a> {
    stock: Option<&'a Entry>,
    entry: &'a Entry,
    data: &'a [u8],
}

/// Writes a redirected table the game names only by key (`0x<key>.zmt`, which vise-vfs takes by
/// no number) as byte ranges of its game file instead: its stock entry with each changed chunk
/// recompressed in its room ([`Archives::rewrite_entry`]), in `out`'s [`SERVE`]. Whether it did;
/// when it can't, why is noted and the entry is left to a loose file.
fn table_ranges(
    host: &dyn Host,
    game: &Archives,
    (archive, r): (usize, Redirection<'_>),
    out: &Path,
    done: &mut Rebuilt,
) -> Result<bool, RebuildError> {
    let Some(stock) = r.stock.filter(|_| r.entry.ty == Some(TABLE)) else {
        return Ok(false);
    };
    let name = format!(
        "0x{:016x}.{}",
        r.entry.name,
        game.ext(TABLE).unwrap_or_default()
    );
    let patches = if stock.rsc == r.entry.rsc {
        game.rewrite_entry(archive, stock, r.data)
            .map_err(|e| e.to_string())
    } else {
        Err("its blocks change size".to_owned())
    };
    match patches {
        Ok((file, patches)) => {
            for (offset, bytes) in patches {
                let at = out.join(SERVE).join(format!("{file}@{offset:x}"));
                crate::files::write(host, &at, bytes)?;
                done.ranges += 1;
            }
            Ok(true)
        }
        Err(why) => {
            done.notes
                .push(format!("{name}: a loose file, not byte ranges; {why}"));
            Ok(false)
        }
    }
}

/// Writes the entry `add` puts in `ar` (the game's archive `archive`) as `addon/0x<key>.<ext>`,
/// with the changes of `edited` when they change it.
fn write_added(
    host: &dyn Host,
    game: &Archives,
    (ar, archive, edited): (&Archive, usize, Option<&Edited<'_>>),
    add: &Add,
    out: &Path,
    done: &mut Rebuilt,
) -> Result<(), RebuildError> {
    let values: Vec<(u64, &[u8])> = add.values.iter().map(|(c, v)| (*c, &v[..])).collect();
    let patched = |name: String, error| RebuildError::Patched {
        name,
        error: Error::Archive(error),
    };
    let e = added_entry(&values, add.kind, &add.items)
        .map_err(|error| patched(format!("{:016x}", add.archive), error))?;
    let name = format!("0x{:016x}", e.name);
    let data = read_entry(&game.exe, (ar, &e), edited, &name)?;
    write_entry(
        host,
        game,
        &out.join(ADDON),
        (archive, &e),
        &name,
        &data,
        done,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Memory;

    /// What [`rebuilds_redirected_entries`] reads: a game whose `levels.rpf` has a known id, a
    /// redirect of the car's model to a copy of it appended there, and an add of it under `added`.
    struct Redirection {
        dir: PathBuf,
        key: u64,
        added: u64,
        entry: Entry,
        stock: Vec<u8>,
        game: Archives,
        redirect: Redirect,
        add: Add,
        file: AppendedFile,
    }

    fn redirected(host: &Memory, path: &str) -> Redirection {
        use vicerpf_core::rpf::{COL_CHUNKS, COL_LOC, COL_NAME};
        const ID: u64 = 0x0123_4567_89AB_CDEF;
        let dir = crate::fixture::game(host, "opensix");
        let key = crate::hash::name_hash(path);
        let levels = dir.join("levels.rpf");
        let mut bytes = Vec::from(host.read(&levels).unwrap());
        // the test archives share one id; the game's are told apart by it
        let base = {
            let mut game_ro = Archives::with_exe(host, &dir, crate::fixture::exe());
            let (arc, _) = game_ro.find("levels.rpf", key).unwrap();
            usize::try_from(game_ro.opened[arc].base).unwrap()
        };
        bytes[base + 0x10..base + 0x18].copy_from_slice(&ID.to_le_bytes());
        host.put(&levels, bytes.clone());
        let mut game_ro = Archives::with_exe(host, &dir, crate::fixture::exe());
        let (arc, entry) = game_ro.find("levels.rpf", key).unwrap();
        let stock = game_ro.read_entry(arc, &entry).unwrap();
        let ar = &game_ro.opened[arc];
        let (toc, raws) = ar.raw_toc(&game_ro.exe).unwrap();
        let index = ar
            .entries
            .iter()
            .position(|x| x.name == entry.name)
            .unwrap();
        let loc = &raws[index]
            .iter()
            .find(|(col, _)| *col == COL_LOC)
            .unwrap()
            .1;
        let found = toc.windows(loc.len()).position(|w| w == &loc[..]).unwrap();
        let at = bytes.len() as u64;
        let data = dir.join("levels.bin");
        host.put(&data, ar.read_raw(&entry).unwrap());
        let mut record = loc.clone();
        let offset = (at - ar.base) >> 4
            | (u64::from_le_bytes(loc[..8].try_into().unwrap()) & !0xFF_FFFF_FFFF);
        record[..8].copy_from_slice(&offset.to_le_bytes());
        let redirect = Redirect {
            archive: ID,
            record_at: u32::try_from(found - 0x40).unwrap(),
            record,
            row: None,
        };
        let (kind, items) = raws[index]
            .iter()
            .find(|(col, _)| *col == COL_CHUNKS)
            .map_or((0, Vec::new()), |(_, v)| (v[7], v[8..].to_vec()));
        let added = key ^ 1;
        let add = Add {
            archive: ID,
            kind,
            items,
            values: vec![
                (COL_LOC, redirect.record.clone()),
                (COL_NAME, added.to_le_bytes().into()),
            ],
        };
        let file = AppendedFile {
            file: "levels.rpf".into(),
            size: at,
            header: bytes[..opensix::HEADER_LEN].try_into().unwrap(),
            at,
            data: vec![data],
        };
        Redirection {
            dir,
            key,
            added,
            entry,
            stock,
            game: game_ro,
            redirect,
            add,
            file,
        }
    }

    /// A redirect to a copy of `fast`'s model appended to `levels.rpf` rebuilds that model, an add
    /// of the same data under a new key stages it by key, and a changed game file is refused.
    #[test]
    fn rebuilds_redirected_entries() {
        let host = Memory::new();
        let Redirection {
            dir,
            key,
            added,
            entry,
            stock,
            game: game_ro,
            redirect,
            add,
            mut file,
        } = redirected(&host, crate::fixture::CAR);
        let comp = crate::model::Component::new(crate::ir::Format::OpenSixLite, dir.clone(), "car");
        let out = dir.join("out");
        let mut game = Some(Ok(game_ro));
        let rebuilt = rebuild_redirects(
            &host,
            &comp,
            (
                std::slice::from_ref(&redirect),
                std::slice::from_ref(&add),
                std::slice::from_ref(&file),
                &[],
            ),
            &dir,
            &mut game,
            &out,
        )
        .unwrap();
        assert_eq!(rebuilt.files, 2);
        let written = host.read(&out.join(format!("0x{key:016x}.zft"))).unwrap();
        assert_eq!(written, loose(&entry, &stock).unwrap());
        let staged = host
            .read(&out.join(ADDON).join(format!("0x{added:016x}.zft")))
            .unwrap();
        assert_eq!(staged, written);
        file.size += 1;
        crate::files::apply(&host, &out, vec![Op::Remove(out.clone())]).unwrap();
        assert!(matches!(
            rebuild_redirects(
                &host,
                &comp,
                (&[redirect], &[], &[file], &[]),
                &dir,
                &mut game,
                &out
            ),
            Err(RebuildError::NotStock(_))
        ));
    }

    /// DFX2 edits of the data appended to `levels.rpf`: one block at `at` of it, `packed` and
    /// `unpacked` bytes, zlib (mode 0) or stored (1) as the chunk there is, its one patch `EDIT` at
    /// its start.
    fn edits(at: u64, (packed, unpacked): (u32, u32), codec: u8) -> Vec<FileEdits> {
        use std::io::Write as _;
        let mut d = b"DFX2".to_vec();
        d.extend(1u32.to_le_bytes());
        d.extend(at.to_le_bytes());
        let mode = u32::from(codec != ZLIB);
        for w in [packed, unpacked, mode, 0, 1] {
            d.extend(w.to_le_bytes());
        }
        d.extend([0, 4]);
        d.extend(b"EDIT");
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&d).unwrap();
        let mut stored = u32::try_from(d.len()).unwrap().to_le_bytes().to_vec();
        stored.extend(z.finish().unwrap());
        vec![FileEdits {
            file: "levels.rpf".into(),
            parts: Vec::new(),
            edits: crate::read::formats::dfx2::parse(&stored).unwrap(),
        }]
    }

    /// A car fix's edits of the appended data change the chunk they fall on, as its own tool
    /// would; edits for a chunk of another size are refused.
    #[test]
    fn edits_change_the_appended_data() {
        let host = Memory::new();
        let Redirection {
            dir,
            key,
            entry,
            stock,
            game: game_ro,
            redirect,
            file,
            ..
        } = redirected(&host, crate::fixture::CAR);
        let first = entry.chunks[0];
        let chunked: u64 = (entry.chunks.iter())
            .map(|c| u64::from(c.stored + c.pad))
            .sum();
        let at = entry.stored - chunked;
        let comp = crate::model::Component::new(crate::ir::Format::OpenSixFix, dir.clone(), "car");
        let out = dir.join("out");
        let mut game = Some(Ok(game_ro));
        let lists = (
            std::slice::from_ref(&redirect),
            &[][..],
            std::slice::from_ref(&file),
        );
        let fixed = edits(at, (first.stored, first.size), first.codec);
        let rebuilt = rebuild_redirects(
            &host,
            &comp,
            (lists.0, lists.1, lists.2, &fixed),
            &dir,
            &mut game,
            &out,
        )
        .unwrap();
        assert_eq!(rebuilt.files, 1);
        let mut want = stock;
        want[..4].copy_from_slice(b"EDIT");
        let written = host.read(&out.join(format!("0x{key:016x}.zft"))).unwrap();
        assert_eq!(written, loose(&entry, &want).unwrap());
        crate::files::apply(&host, &out, vec![Op::Remove(out.clone())]).unwrap();
        let other = edits(at, (first.stored, first.size + 1), first.codec);
        assert!(matches!(
            rebuild_redirects(
                &host,
                &comp,
                (lists.0, lists.1, lists.2, &other),
                &dir,
                &mut game,
                &out
            ),
            Err(RebuildError::Edited {
                error: EditError::Block { .. },
                ..
            })
        ));
    }

    /// A redirected table named by key is written as byte ranges of `levels.rpf` over its stock
    /// entry, which then reads as the redirected one, and as no loose file.
    #[test]
    fn tables_named_by_key_are_byte_ranges() {
        let host = Memory::new();
        let Redirection {
            dir,
            key,
            entry,
            stock,
            game: game_ro,
            redirect,
            file,
            ..
        } = redirected(&host, "vehicles/class");
        assert_eq!(entry.ty, Some(TABLE));
        let first = entry.chunks[0];
        let chunked: u64 = (entry.chunks.iter())
            .map(|c| u64::from(c.stored + c.pad))
            .sum();
        let fixed = edits(
            entry.stored - chunked,
            (first.stored, first.size),
            first.codec,
        );
        let comp = crate::model::Component::new(crate::ir::Format::OpenSixLite, dir.clone(), "car");
        let out = dir.join("out");
        let mut game = Some(Ok(game_ro));
        let run = |game: &mut Option<Result<Archives, OpenError>>| {
            rebuild_redirects(
                &host,
                &comp,
                (
                    std::slice::from_ref(&redirect),
                    &[],
                    std::slice::from_ref(&file),
                    &fixed,
                ),
                &dir,
                game,
                &out,
            )
            .unwrap()
        };
        let built = run(&mut game);
        assert_eq!((built.files, built.notes.len()), (0, 0), "{built:?}");
        assert_ne!(built.ranges, 0);
        assert!(!host.exists(&out.join(format!("0x{key:016x}.zmt"))));
        let serve = served(&host, &out);
        assert_eq!(serve.len(), built.ranges);
        assert!(serve.iter().all(|s| s.file == "levels.rpf"));
        let mut want = stock;
        want[..4].copy_from_slice(b"EDIT");
        let Some(Ok(game_ro)) = &mut game else {
            panic!("the game opened")
        };
        let (arc, _) = game_ro.find("levels.rpf", key).unwrap();
        let patches = (serve.iter())
            .map(|s| (s.offset, s.bytes.to_vec()))
            .collect();
        assert_eq!(game_ro.read_patched(arc, &entry, patches).unwrap(), want);
        let again = run(&mut game);
        assert_eq!((again.cached, again.ranges), (true, built.ranges));
    }

    /// A game file rebuilt whole takes an entry of another size, and keeps the others.
    #[test]
    fn a_file_rebuilt_whole_takes_any_size() {
        let host = Memory::new();
        let dir = crate::fixture::game(&host, "rebuild_file");
        let mut game = Archives::with_exe(&host, &dir, crate::fixture::exe());
        let key = crate::hash::name_hash(crate::write::gameconfig::NAME);
        let (a, e) = game.find("data.rpf", key).unwrap();
        let handling = crate::hash::name_hash("data/vehiclehandling");
        let (h, he) = game.find("data.rpf", handling).unwrap();
        let stock = game.read_entry(h, &he).unwrap();
        let new = vec![7u8; usize::try_from(e.size).unwrap() + 100_000];
        let (file, bytes) = game.rebuild_file(a, vec![(e, new.clone())]).unwrap();
        assert_eq!(file, "data.rpf");
        let rebuilt = dir.join("rebuilt");
        host.put(&rebuilt.join(&file), bytes);
        let mut again = Archives::with_exe(&host, &rebuilt, crate::fixture::exe());
        let (a, e) = again.find("data.rpf", key).unwrap();
        assert_eq!(again.read_entry(a, &e).unwrap(), new);
        let (h, he) = again.find("data.rpf", handling).unwrap();
        assert_eq!(again.read_entry(h, &he).unwrap(), stock);
        // a nested archive is not a file of its own (both languages have the table: take the first)
        let lang = crate::hash::name_hash("global");
        let (n, ne) = again
            .entries("data.rpf")
            .unwrap()
            .into_iter()
            .find(|(_, e)| e.name == lang)
            .unwrap();
        assert!(matches!(
            again.rebuild_file(n, vec![(ne, Vec::new())]),
            Err(Error::Nested(_))
        ));
    }
    /// The loose files a rebuild wrote into `out`, but Autoport's own.
    fn written(host: &Memory, out: &Path) -> Vec<PathBuf> {
        crate::files::files_under(host, out)
            .into_iter()
            .filter(|f| {
                !f.strip_prefix(out)
                    .is_ok_and(|r| r.to_string_lossy().starts_with('.'))
            })
            .collect()
    }

    /// A raw-range car is rebuilt as the loose table its ranges change, read back with them laid
    /// over; again with nothing changed it comes from the cache; on a game that already has its
    /// bytes there is nothing to rebuild.
    #[test]
    fn a_raw_range_car_is_rebuilt_as_its_loose_table() {
        let host = Memory::new();
        let dir = crate::fixture::tests::game_with_exe(&host, "rebuild_ranges");
        let ranges = crate::fixture::tests::table_ranges(&host, &dir, "car", &[(5, 4)]);
        let raw: Vec<&Range> = ranges.iter().collect();
        let (pack, out, cache) = (
            dir.join("packs").join("car"),
            dir.join("built"),
            dir.join("cache"),
        );
        let rebuild = |out: &Path| {
            rebuild_ranges(
                &host,
                &pack,
                (&raw, Pools::new()),
                &dir,
                &mut None,
                Cache(&cache),
                out,
            )
        };
        let done = rebuild(&out).unwrap();
        assert_eq!(
            done,
            Rebuilt {
                files: 1,
                ..Rebuilt::default()
            }
        );
        let [file] = &written(&host, &out)[..] else {
            panic!("{:?}", written(&host, &out));
        };
        assert!(
            file.to_string_lossy().ends_with(".zmt"),
            "{}",
            file.display()
        );
        let (game, a, e) = crate::fixture::tests::handling(&host, &dir);
        let mut table = game.read_entry(a, &e).unwrap();
        table[5] ^= 4;
        assert_eq!(host.get(file), Some(table));
        assert!(rebuild(&out).unwrap().cached);
        // the car's bytes put in the game file itself
        let data = dir.join("data.rpf");
        let mut installed = host.get(&data).unwrap();
        for r in &ranges {
            let at = usize::try_from(r.offset).unwrap();
            let bytes = host.get(&r.data.path).unwrap();
            installed[at..at + bytes.len()].copy_from_slice(&bytes);
        }
        host.put(&data, installed);
        let e = rebuild(&dir.join("built again")).unwrap_err();
        assert!(matches!(e, RebuildError::Installed), "{e}");
    }

    /// A range over an archive's index is not rebuilt, and new bytes of another size than an
    /// entry's are not laid over its chunks.
    #[test]
    fn a_range_over_an_index_or_of_another_size_is_refused() {
        let host = Memory::new();
        let dir = crate::fixture::tests::game_with_exe(&host, "rebuild_index");
        let data = dir.join("packs").join("index.bin");
        host.put(&data, *b"XXXX");
        let index = Range {
            file: "data.rpf".into(),
            offset: 0,
            len: 4,
            raw: true,
            old_sha256: None,
            new_sha256: None,
            file_stock: None,
            table: false,
            data: crate::ir::DataRef {
                path: data,
                offset: 0,
                len: 4,
                zlib: false,
                xor: false,
            },
        };
        let e = rebuild_ranges(
            &host,
            &dir.join("packs"),
            (&[&index], Pools::new()),
            &dir,
            &mut None,
            Cache(&dir.join("cache")),
            &dir.join("built"),
        )
        .unwrap_err();
        assert!(matches!(e, RebuildError::ChangesIndex { .. }), "{e}");
        let (game, a, e) = crate::fixture::tests::handling(&host, &dir);
        let short = game.rewrite_entry(a, &e, &[0; 3]).unwrap_err();
        assert!(
            matches!(short, RewriteError::EntrySize { new: 3, .. }),
            "{short}"
        );
        assert!(
            short.to_string().contains(": 3 bytes, the game's are "),
            "{short}"
        );
    }

    /// A pool range that changes a texture's chunks and its record (an s21 `.s21patch` livery) is
    /// one `.dgtex` with the new record; a record that moves the texture, or part of one, is
    /// refused.
    #[test]
    fn pool_chunks_and_records_make_one_texture() {
        use std::io::Write as _;
        let host = Memory::new();
        let game = Path::new("game");
        let file = "data/ttdb/vehicles/ttdb_vehicles_loose_0_1.ttpf";
        use crate::read::formats::ctex::{game_pools, read_pool, tests::pool as stock_pool};
        let stock = stock_pool();
        host.put(
            &game
                .join("data")
                .join("ttdb")
                .join("vehicles")
                .join("ttdb_vehicles_loose_0_1.ttpf"),
            stock.clone(),
        );
        let pool = read_pool(&mut stock.as_slice()).unwrap();
        let pools = || game_pools(&host, game, std::iter::once(file));
        // texture 0x20: chunks 0x1000 (4 KiB, 0x800 stored), 0x1800 (8 KiB), 0x2000 (4 KiB, 0x400)
        let chunk = |fill: u8, size: usize, stored: usize| {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
            z.write_all(&vec![fill; size]).unwrap();
            let mut b = z.finish().unwrap();
            b.resize(stored, 0);
            b
        };
        let serve = |offset: u64, bytes: Vec<u8>| crate::write::apply::Serve {
            file: file.to_owned(),
            offset,
            bytes: bytes.into(),
        };
        let mut record = pool.record(0x20).unwrap();
        record[4] ^= 0x0a;
        let parts = vec![
            serve(
                0x1000,
                [chunk(1, 0x1000, 0x800), chunk(2, 0x2000, 0x800)].concat(),
            ),
            serve(0x2000, chunk(3, 0x1000, 0x400)),
            serve(pool.records_at, record.to_vec()),
        ];
        let out = Path::new("out");
        let mut done = Rebuilt::default();
        pool_textures(&host, (parts, pools()), out, &mut done).unwrap();
        assert_eq!(done.files, 1);
        let d = host.get(&out.join("0x0000000000000020.dgtex")).unwrap();
        let mut want = record;
        want[8..12].copy_from_slice(&0xabc0_0000u32.to_le_bytes());
        assert_eq!(
            &d[0x18..0x28],
            &want,
            "the new record, address bits cleared"
        );
        let data = [vec![1u8; 0x1000], vec![2; 0x2000], vec![3; 0x1000]].concat();
        assert_eq!(&d[512..], &data[..]);
        // a record that moves the texture
        let mut moved = record;
        moved[8] ^= 1;
        let e = pool_textures(
            &host,
            (vec![serve(pool.records_at, moved.to_vec())], pools()),
            out,
            &mut done,
        )
        .unwrap_err();
        assert!(
            matches!(e, RebuildError::RecordMoved { key: 0x20, .. }),
            "{e}"
        );
        // half a record
        let e = pool_textures(
            &host,
            (vec![serve(pool.records_at, record[..8].to_vec())], pools()),
            out,
            &mut done,
        )
        .unwrap_err();
        assert!(matches!(e, RebuildError::NotWholeChunks { .. }), "{e}");
    }
}
