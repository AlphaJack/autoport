//! A field of the model definitions in a resource of the catalogue's schema other than the
//! catalogue: a car's own `vehicleinfo` record, which holds its model definition too.

use super::words::{section_at, u16_at, u32_at, usize_at};
use super::{
    DIR_ENTRY, DIR_POINTER, DIR_SIZE, DIRECTORY_AT, Error, FIELD, FIELD_OFFSET, FIELD_TYPE, MAGIC,
    MAGIC_AT, MODEL, POOLS_AT, R, SCHEMA_AT, SCHEMA_FIELD_COUNT, SCHEMA_FIELDS, SCHEMA_ROW,
    SCHEMA_ROWS_AT, SCHEMA_SIZE, T_HASH, U32,
};
use crate::hash::joaat_exact;

/// Sets the 32-bit key field `field` (by its name in the resource's own schema) of every model
/// definition in `pso`, a decoded PSO resource. The number of rows set.
///
/// # Errors
/// `pso` is not a PSO resource, its schema has no such field of model definitions, or a pool
/// runs past its end.
pub fn set_model_hash(pso: &mut [u8], field: &str, value: u32) -> R<usize> {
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
    for &at in &rows {
        // in the row, so in the pool: checked above
        u32_at(pso, at)?;
        pso[at..at + U32].copy_from_slice(&value.to_le_bytes());
    }
    Ok(rows.len())
}

/// The row size of model definitions in `b`'s schema, and the offset of their 32-bit key field
/// named `field`.
fn model_field(b: &[u8], field: &str) -> R<(usize, usize)> {
    let start = section_at(b, SCHEMA_AT)?;
    let name = joaat_exact(field);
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
