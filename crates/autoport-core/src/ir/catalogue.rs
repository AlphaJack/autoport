//! A new car's own values in its rows of the vehicle catalogue (`lights_and_vehicleinfo`), by
//! field name: what `write::catalogue` sets over the rows cloned from a donor.

/// Which of a new vehicle's rows a [`Set`] goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// Its model definition.
    Model,
    /// Each of its appearances.
    Appearances,
}

/// What a [`Set`] writes, checked against the field's schema type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// The value of an entry of the field's enum, by the entry's name.
    Enum(String),
    I32(i32),
    /// The same field's value in this stock model's row (model rows only; a 32-bit key, number or
    /// enum value).
    SameAs(String),
    /// Red, green and blue of a colour; its alpha is kept.
    Rgb([u8; 3]),
    Hash(u32),
}

/// A field of a new vehicle's rows set after its donor's are copied: by its name in the table's
/// own schema (name hashes keep their case), never by offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub rows: Rows,
    pub field: String,
    pub value: Value,
}
