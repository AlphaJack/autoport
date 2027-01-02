//! A car copy's own lamp glow points and wheel sizes: a node of the car IR.
//!
//! What an `OpenSix` vehicle pack (`.o6veh`) sets of the class item and the vehicle record its car
//! copy clones from its donor, as `OpenSix` installs it (`Gta6VehicleRegistry.MoveLights`,
//! `SetSize`). `read/formats/opensix_pack.rs` decodes it from the pack's `manifest.json`;
//! `write/class_shape.rs` puts it in the copy's class file.

/// Axes of a point: x, y, z.
pub const AXES: usize = 3;
/// A point or a move: x, y, z in metres.
pub type Vector = [f32; AXES];

/// A bone of the donor's model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bone {
    /// Its name, as the pack gives it.
    pub name: String,
    /// Its 32-bit code (`joaat` of the name in lower case): the key of its lamp group in the class
    /// item, and of its wheel row in the vehicle record.
    pub code: u32,
}

impl Bone {
    /// Whether `key` is its code.
    #[must_use]
    pub fn is(&self, key: Option<u32>) -> bool {
        key == Some(self.code)
    }
}

/// A lamp bone of the donor, moved with the model's lamp.
#[derive(Debug, Clone, PartialEq)]
pub struct LampMove {
    pub bone: Bone,
    pub by: Vector,
}

/// A wheel bone of the donor, given the model's wheel size.
#[derive(Debug, Clone, PartialEq)]
pub struct WheelSize {
    pub bone: Bone,
    pub radius: f32,
    pub width: f32,
}

/// What a car copy's class file takes of its pack, beside its models.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassShape {
    /// How many times as big the donor was made for the model: every lamp point grows as much first.
    pub size: f32,
    /// How far the vehicle was moved about its origin: every lamp point off the origin moves as far.
    pub shift: Vector,
    /// How far each of the donor's lamp bones moved to the model's lamp.
    pub lamps: Vec<LampMove>,
    /// The model's wheels, by the donor's wheel bone.
    pub wheels: Vec<WheelSize>,
}

impl Default for ClassShape {
    fn default() -> Self {
        Self {
            size: 1.0,
            shift: Vector::default(),
            lamps: Vec::new(),
            wheels: Vec::new(),
        }
    }
}

impl ClassShape {
    /// Whether the lamp points move at all: a lamp moved, the donor resized or moved.
    #[must_use]
    pub const fn moves_lamps(&self) -> bool {
        !self.lamps.is_empty() || self.resized() || self.shifted()
    }

    /// Whether the donor was made another size.
    #[must_use]
    pub const fn resized(&self) -> bool {
        (self.size - 1.0).abs() > f32::EPSILON
    }

    /// Whether the donor was moved.
    #[must_use]
    pub const fn shifted(&self) -> bool {
        self.shift[0] != 0.0 || self.shift[1] != 0.0 || self.shift[2] != 0.0
    }

    /// Whether it changes nothing of the copy.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        !self.moves_lamps() && self.wheels.is_empty()
    }
}
