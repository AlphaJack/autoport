//! Made-up models as `LNbuild` walks them.

use crate::words::len64;

/// The keys of a shader's two textures: one of the model's own dictionary, one of the game's.
#[derive(Debug, Clone, Copy)]
pub struct Textures {
    pub own: u64,
    pub external: u64,
}

/// A model's virtual block: one shader of the two `textures`.
#[must_use]
pub fn block(textures: Textures) -> Vec<u8> {
    let Textures { own, external } = textures;
    let mut b = vec![0u8; 0x1A0];
    let mut ptr = |at: usize, to: usize| {
        b[at..at + 8].copy_from_slice(&((5u64 << 28) | len64(to)).to_le_bytes());
    };
    ptr(0x18, 0x20); // the drawable
    ptr(0x30, 0x40); // its shader group
    ptr(0x48, 0x60); // the group's dictionary
    ptr(0x50, 0xA0); // its shaders
    ptr(0x90, 0xA8); // the dictionary's textures
    ptr(0xA8, 0x100);
    ptr(0xA0, 0xB0); // the shader
    ptr(0xC0, 0xE0); // its slots
    ptr(0xD0, 0xF0); // its info
    ptr(0xE0, 0x100);
    ptr(0xE8, 0x140);
    ptr(0x130, 0x180); // the textures' references
    ptr(0x170, 0x190);
    b[0x58] = 1; // one shader
    b[0x98] = 1; // one texture of its own
    b[0xF1] = 2; // two slots
    b[0x188..0x190].copy_from_slice(&own.to_le_bytes());
    b[0x198..0x1A0].copy_from_slice(&external.to_le_bytes());
    b
}
