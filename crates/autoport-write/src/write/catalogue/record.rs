//! A field of the model definitions in a resource of the catalogue's schema other than the
//! catalogue: a car's own `vehicleinfo` record, which holds its model definition too.

use vicerpf_cars::write::read_loose;

use super::words::{section_at, usize_at};
use super::{
    DIR_ENTRY, DIR_POINTER, DIR_SIZE, DIRECTORY_AT, Error, FIELD, FIELD_OFFSET, FIELD_TYPE, MAGIC,
    MAGIC_AT, MODEL, POOLS_AT, R, SCHEMA_AT, SCHEMA_FIELD_COUNT, SCHEMA_FIELDS, SCHEMA_ROW,
    SCHEMA_ROWS_AT, SCHEMA_SIZE, T_HASH, U32,
};
use autoport_ir::hash::joaat_exact;
use autoport_ir::ir::catalogue::Rows;
use autoport_ir::ir::catalogue::Set;
use autoport_ir::ir::catalogue::Value;
use autoport_ir::le::{u16_at, u32_at};
use autoport_ir::text;

/// Sets the 32-bit key field `field` (by its name in the resource's own schema) of every model
/// definition in `pso`, a decoded PSO resource. The number of rows set.
///
/// # Errors
/// `pso` is not a PSO resource, its schema has no such field of model definitions, or a pool
/// runs past its end.
pub fn set_model_hash(pso: &mut [u8], field: &str, value: u32) -> R<usize> {
    let rows = model_rows(pso, field)?;
    for &at in &rows {
        // in the row, so in the pool: checked by `model_rows`
        u32_at(pso, at)?;
        pso[at..at + U32].copy_from_slice(&value.to_le_bytes());
    }
    Ok(rows.len())
}

/// The 32-bit key field `field` of each model definition in `record`, a car's own record (a loose
/// resource).
///
/// # Errors
/// As [`set_model_hash`].
pub fn own_hashes(record: &[u8], field: &str) -> R<Vec<u32>> {
    let pso = &record[head(record)..];
    let rows = model_rows(pso, field)?;
    rows.into_iter()
        .map(|at| u32_at(pso, at).map_err(Error::from))
        .collect()
}

/// Where the decoded body of `record`, a loose resource, starts: after its head, or at 0 when it
/// has none.
fn head(record: &[u8]) -> usize {
    let body = read_loose(record).map_or(record.len(), |(_, b)| b.len());
    record.len().saturating_sub(body)
}

/// A car's own record `record` (a loose resource, the model definition's) with the model-row
/// `sets`, each a 32-bit key by its field's name in the record's own schema.
///
/// # Errors
/// The record is no PSO resource or has no model definition, a field is not in its schema, or a
/// set is not a key of a model row.
pub fn set_own(record: &[u8], sets: &[Set]) -> R<Vec<u8>> {
    let at = head(record);
    let mut out = record.to_vec();
    for s in sets {
        let (Rows::Model, Value::Hash(key)) = (s.rows, &s.value) else {
            return Err(Error::FieldKind {
                what: MODEL.what,
                field: s.field.clone(),
            });
        };
        if set_model_hash(&mut out[at..], &s.field, *key)? == 0 {
            return Err(Error::NoneOf(MODEL.what.to_owned()));
        }
    }
    Ok(out)
}

/// Where the 32-bit key field `field` of each model definition of `pso` is.
fn model_rows(pso: &[u8], field: &str) -> R<Vec<usize>> {
    if pso.get(MAGIC_AT..MAGIC_AT + MAGIC.len()) != Some(MAGIC) {
        return Err(Error::NotPso);
    }
    let (size, offset) = model_field(pso, field)?;
    let dir = section_at(pso, DIRECTORY_AT)?;
    let mut rows = Vec::new();
    for i in 0..usize::from(u16_at(pso, POOLS_AT)?) {
        let at = dir + DIR_ENTRY * i;
        if u32_at(pso, at)? != MODEL.tag {
            continue;
        }
        let len = usize_at(pso, at + DIR_SIZE)?;
        let start = section_at(pso, at + DIR_POINTER)?;
        if start + len > pso.len() {
            return Err(Error::PoolPastEnd(i + 1));
        }
        rows.extend((start..start + len).step_by(size).map(|r| r + offset));
    }
    Ok(rows)
}

/// The row size of model definitions in `b`'s schema, and the offset of their 32-bit key field
/// named `field`.
fn model_field(b: &[u8], field: &str) -> R<(usize, usize)> {
    let start = section_at(b, SCHEMA_AT)?;
    let name = field_hash(field);
    for j in 0..usize::from(u16_at(b, SCHEMA_ROWS_AT)?) {
        let row = start + SCHEMA_ROW * j;
        if u32_at(b, row)? != MODEL.tag {
            continue;
        }
        let size = usize_at(b, row + SCHEMA_SIZE)?;
        let fields = section_at(b, row + SCHEMA_FIELDS)?;
        for k in 0..usize::from(u16_at(b, row + SCHEMA_FIELD_COUNT)?) {
            let f = fields + FIELD * k;
            let offset = usize_at(b, f + FIELD_OFFSET)?;
            let fits = size > 0 && offset + U32 <= size;
            if u32_at(b, f)? == name && u32_at(b, f + FIELD_TYPE)? == T_HASH && fits {
                return Ok((size, offset));
            }
        }
    }
    Err(Error::NamedField {
        what: MODEL.what,
        field: field.to_owned(),
        count: 0,
    })
}

/// How vicerpf writes a field whose name is not known: `_0x` and the 8 hex digits of its hash.
const HASHED: &str = "_0x";
/// The hex digits of a hashed field's name.
const HASH_DIGITS: usize = 8;

/// The hash a schema names field `name` by: `name`'s own (case kept), or the one it spells as
/// vicerpf writes a field whose name is not known (`_0x37B841D6`).
pub(super) fn field_hash(name: &str) -> u32 {
    name.strip_prefix(HASHED)
        .filter(|d| d.len() == HASH_DIGITS && d.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(text::hex_u32)
        .unwrap_or_else(|| joaat_exact(name))
}
