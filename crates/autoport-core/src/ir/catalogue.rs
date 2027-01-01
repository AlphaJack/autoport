//! A new car's own values in its rows of the vehicle catalogue (`lights_and_vehicleinfo`), by
//! field name: what `write::catalogue` sets over the rows cloned from a donor.

/// Which of a new vehicle's rows a [`Set`] goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// Its model definition.
    Model,
    /// Each of its appearances.
    Appearances,
    /// No field: its own body ([`Value::Body`]), which its body, part, appearance and preset rows
    /// take.
    Body,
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
    /// Vehicle Forge's own body (`research/startup_family.py` `extend`, its `own_body` path).
    Body(Body),
}

/// A Vehicle Forge package's own body.
///
/// The donor's body visual and body part cloned under the car's name, one appearance with the
/// fewest donor parts (its roof, damage options and plates taken off), and the presets that
/// choose the body, their optional roof, damage, plate and wheel choices set to none.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Body {
    /// Donor attachments taken off the body part, by their name after `<donor>_` (`omitVisuals`).
    pub omit: Vec<String>,
    /// Whether the Phoenix's blower assemblies go too (`omitVisuals` naming its induction base).
    pub induction: Induction,
    /// The wheel part families the car's own models have (`importedWheelAssembly`: `rims`,
    /// `tyres`, `brakediscs`, `calipers`): the donor's parts of these go.
    pub wheels: Vec<String>,
}

/// The Phoenix's blower assemblies, kept or taken off with its induction base.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Induction {
    #[default]
    Kept,
    Off,
}

/// A field of a new vehicle's rows set after its donor's are copied: by its name in the table's
/// own schema (name hashes keep their case), never by offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub rows: Rows,
    pub field: String,
    pub value: Value,
}
