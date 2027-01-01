//! The little of a PSO resource (`0DRP` at +0x10) the lamps read: its pools by type, the size and
//! fields its own schema gives each type, and references into the pools. Layout:
//! FORMATS.md -> "The vehicle catalogue" (the same resource format).

use super::{Error, R};

/// The header: its magic, the root's reference, the schema and directory pointers, the schema
/// row and pool counts (`u16`), and the size the game keeps of it in 4 KiB pages (0: all).
const MAGIC_AT: usize = 0x10;
const MAGIC: &[u8] = b"0DRP";
pub(super) const ROOT_AT: usize = 0x20;
const SCHEMA_AT: usize = 0x28;
pub(super) const DIRECTORY_AT: usize = 0x38;
const SCHEMA_ROWS_AT: usize = 0x48;
const POOLS_AT: usize = 0x4C;
pub(super) const KEPT_PAGES_AT: usize = 0x4E;

/// A pointer: [`VIRTUAL`] above [`POINTER_SHIFT`], the byte offset below.
const POINTER_SHIFT: u32 = 28;
const VIRTUAL: u64 = 0x5;
const POINTER_OFFSET: u64 = (1 << POINTER_SHIFT) - 1;

/// A reference: the offset above [`REF_SHIFT`], the pool number (1-based) in [`REF_POOL`], the
/// bits of [`REF_ZERO`] clear.
pub(super) const REF_SHIFT: u32 = 20;
const REF_POOL: u64 = 0xFFF;
const REF_ZERO: u64 = 0xF_F000;

/// A directory entry: type, size (`u32`), pointer.
pub(super) const DIR_ENTRY: usize = 16;
pub(super) const DIR_SIZE: usize = 4;
pub(super) const DIR_POINTER: usize = 8;

/// A schema row: type, ..., the fields pointer, the size (`u32`), the field count (`u16`); a field:
/// name, offset, type word, extra (`u32` each).
const SCHEMA_ROW: usize = 32;
const SCHEMA_FIELDS: usize = 16;
const SCHEMA_SIZE: usize = 24;
const SCHEMA_FIELD_COUNT: usize = 30;
const FIELD: usize = 16;
const FIELD_OFFSET: usize = 4;
const FIELD_TYPE: usize = 8;
const FIELD_EXTRA: usize = 12;
/// A type word: the type code in its low bits, an array's element field number above
/// [`ELEMENT_SHIFT`].
const TYPE_CODE: u32 = 0xFFFF;
const ELEMENT_SHIFT: u32 = 16;

/// Type codes the lamps check.
pub(super) const T_STRUCT: u32 = 0x05;
pub(super) const T_REF: u32 = 0x07;
pub(super) const T_U64: u32 = 0x08;
pub(super) const T_FLAGS: u32 = 0x15;
pub(super) const T_GUID: u32 = 0x17;
pub(super) const T_HALF: u32 = 0x20;
pub(super) const T_F32: u32 = 0x21;
pub(super) const T_VEC3: u32 = 0x33;
pub(super) const T_HASH: u32 = 0x4A;
pub(super) const T_HASH64: u32 = 0x54F;
/// An array `{u64 ref, u16 count, u16 capacity}`.
pub(super) const T_LIST: u32 = 0x52;
/// An array `{u32 count, u32 capacity, u64 ref}`.
pub(super) const T_ARRAY: u32 = 0x5C;
pub(super) const LIST_COUNT: usize = 8;
pub(super) const LIST_CAPACITY: usize = 10;
pub(super) const ARRAY_CAPACITY: usize = 4;
pub(super) const ARRAY_REF: usize = 8;

/// A pool: its type, size and where it starts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pool {
    pub(super) tag: u32,
    pub(super) size: usize,
    pub(super) at: usize,
}

/// A field a row type must have: its name, offset and type code, and for an array its element's
/// type code and extra word.
#[derive(Debug, Clone, Copy)]
pub(super) struct Want {
    pub(super) name: u32,
    pub(super) offset: usize,
    pub(super) code: u32,
    pub(super) element: Option<(u32, u32)>,
}

/// A row type: what it is, its type, its size and the fields read or written.
#[derive(Debug)]
pub(super) struct Spec {
    pub(super) what: &'static str,
    pub(super) tag: u32,
    pub(super) size: usize,
    pub(super) fields: &'static [Want],
}

/// A field of a schema row: name, offset, type word, extra.
#[derive(Debug, Clone, Copy)]
struct Field {
    name: u32,
    offset: usize,
    ty: u32,
    extra: u32,
}

/// The little-endian words of a resource.
#[derive(Debug, Clone, Copy)]
pub(super) struct Words<'a>(pub(super) &'a [u8]);

impl Words<'_> {
    fn word<const N: usize>(self, at: usize) -> R<[u8; N]> {
        self.0
            .get(at..)
            .and_then(<[u8]>::first_chunk)
            .copied()
            .ok_or(Error::PastEnd { at })
    }

    pub(super) fn u16(self, at: usize) -> R<u16> {
        self.word(at).map(u16::from_le_bytes)
    }

    pub(super) fn u32(self, at: usize) -> R<u32> {
        self.word(at).map(u32::from_le_bytes)
    }

    pub(super) fn u64(self, at: usize) -> R<u64> {
        self.word(at).map(u64::from_le_bytes)
    }

    /// The `u32` at `at` as a size or a count.
    pub(super) fn size(self, at: usize) -> R<usize> {
        offset(u64::from(self.u32(at)?))
    }

    /// The pointer at `at` as an offset in the resource.
    fn pointer(self, at: usize) -> R<usize> {
        let p = self.u64(at)?;
        if p >> POINTER_SHIFT != VIRTUAL {
            return Err(Error::NotVirtual(p));
        }
        offset(p & POINTER_OFFSET)
    }
}

/// `v` as an offset.
pub(super) fn offset(v: u64) -> R<usize> {
    usize::try_from(v).map_err(|_| Error::TooLarge)
}

/// The pointer to `at`.
pub(super) fn pointer(at: usize) -> R<u64> {
    let at = u64::try_from(at).map_err(|_| Error::TooLarge)?;
    if at > POINTER_OFFSET {
        return Err(Error::TooLarge);
    }
    Ok((VIRTUAL << POINTER_SHIFT) | at)
}

/// Bytes of a pool: its index (0-based) and their offset in it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Pooled {
    pub(super) index: usize,
    pub(super) offset: usize,
}

/// The reference to `at`.
pub(super) fn reference(at: Pooled) -> R<u64> {
    let pool = u64::try_from(at.index + 1).map_err(|_| Error::TooLarge)?;
    let offset = u64::try_from(at.offset).map_err(|_| Error::TooLarge)?;
    if pool > REF_POOL || offset.leading_zeros() < REF_SHIFT {
        return Err(Error::TooLarge);
    }
    Ok((offset << REF_SHIFT) | pool)
}

/// A resource read as far as the lamps need it.
#[derive(Debug)]
pub(super) struct Pso<'a> {
    pub(super) b: Words<'a>,
    pub(super) pools: Vec<Pool>,
    pub(super) directory: usize,
}

impl<'a> Pso<'a> {
    pub(super) fn parse(b: &'a [u8]) -> R<Self> {
        if b.get(MAGIC_AT..MAGIC_AT + MAGIC.len()) != Some(MAGIC) {
            return Err(Error::NotPso);
        }
        let w = Words(b);
        let directory = w.pointer(DIRECTORY_AT)?;
        let count = usize::from(w.u16(POOLS_AT)?);
        let mut pools = Vec::with_capacity(count);
        for i in 0..count {
            let entry = directory + DIR_ENTRY * i;
            let size = w.size(entry + DIR_SIZE)?;
            let at = if size == 0 {
                0
            } else {
                w.pointer(entry + DIR_POINTER)?
            };
            if at + size > b.len() {
                return Err(Error::PastEnd { at });
            }
            pools.push(Pool {
                tag: w.u32(entry)?,
                size,
                at,
            });
        }
        Ok(Self {
            b: w,
            pools,
            directory,
        })
    }

    /// The schema row of `tag`: its size and fields.
    fn schema(&self, tag: u32) -> R<(usize, Vec<Field>)> {
        let w = self.b;
        let start = w.pointer(SCHEMA_AT)?;
        let mut found = None;
        for j in 0..usize::from(w.u16(SCHEMA_ROWS_AT)?) {
            let row = start + SCHEMA_ROW * j;
            if w.u32(row)? != tag {
                continue;
            }
            if found.is_some() {
                return Err(Error::TypeTwice(tag));
            }
            let at = w.pointer(row + SCHEMA_FIELDS)?;
            let fields = (0..usize::from(w.u16(row + SCHEMA_FIELD_COUNT)?))
                .map(|k| {
                    let f = at + FIELD * k;
                    Ok(Field {
                        name: w.u32(f)?,
                        offset: w.size(f + FIELD_OFFSET)?,
                        ty: w.u32(f + FIELD_TYPE)?,
                        extra: w.u32(f + FIELD_EXTRA)?,
                    })
                })
                .collect::<R<Vec<Field>>>()?;
            found = Some((w.size(row + SCHEMA_SIZE)?, fields));
        }
        found.ok_or(Error::NoType(tag))
    }

    /// The schema says what `spec` says: its size, and each field by name at its offset, of its
    /// type (an array's element too).
    pub(super) fn check(&self, spec: &Spec) -> R<()> {
        let (size, fields) = self.schema(spec.tag)?;
        if size != spec.size {
            return Err(Error::RowSize {
                what: spec.what,
                size,
                want: spec.size,
            });
        }
        for want in spec.fields {
            let element = |f: &Field| {
                let at = usize::try_from(f.ty >> ELEMENT_SHIFT).ok()?;
                fields.get(at).map(|e| (e.ty & TYPE_CODE, e.extra))
            };
            let ok = fields.iter().any(|f| {
                f.name == want.name
                    && f.offset == want.offset
                    && f.ty & TYPE_CODE == want.code
                    && want.element.is_none_or(|e| element(f) == Some(e))
            });
            if !ok {
                return Err(Error::Field {
                    what: spec.what,
                    offset: want.offset,
                });
            }
        }
        Ok(())
    }

    /// Where reference `r` points, with `len` bytes there in a pool of type `tag`: (pool index,
    /// offset in the resource).
    pub(super) fn at(&self, r: u64, tag: u32, len: usize) -> R<(usize, usize)> {
        let index = offset(r & REF_POOL)?;
        if index == 0 || index > self.pools.len() || r & REF_ZERO != 0 {
            return Err(Error::NotAPool(r));
        }
        let pool = self.pools[index - 1];
        let off = offset(r >> REF_SHIFT)?;
        if off + len > pool.size {
            return Err(Error::PastPool(r));
        }
        if pool.tag != tag {
            return Err(Error::WrongPool { r, tag: pool.tag });
        }
        Ok((index - 1, pool.at + off))
    }

    /// Where each row of the pools of `spec`'s type starts.
    pub(super) fn rows(&self, spec: &Spec) -> R<Vec<usize>> {
        let mut out = Vec::new();
        for p in self.pools.iter().filter(|p| p.tag == spec.tag) {
            if p.size % spec.size != 0 {
                return Err(Error::NotWholeRows(spec.what));
            }
            out.extend((0..p.size / spec.size).map(|i| p.at + spec.size * i));
        }
        Ok(out)
    }
}
