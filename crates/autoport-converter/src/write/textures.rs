//! The textures the bound shaders draw with, embedded in the model ([`embed`]);
//! [`crate::write::bind`] keys the shaders to them by name.

use std::collections::BTreeSet;

use or_io::container::rpf::{Rpf9Section, Rpf9Sections, grow_section};
use or_io::gta6::hash::{name_hash32, name_hash64};
use or_io::gta6::headerless::{ModelTexture, embed_texture, read_drawable_head};

use crate::read::layout::pointee;
use crate::{Error, Write};

/// Where pointers into the virtual section start, and their section nibble.
const VIRTUAL: u64 = 0x5000_0000;
const PHYSICAL_NIBBLE: u64 = 6;
const VIRTUAL_NIBBLE: u64 = 5;
const NIBBLE_SHIFT: u32 = 28;
const TARGET: u64 = 0x0fff_ffff;
const HIGH_HALF: u32 = 32;
/// A pointer word, a dictionary hash, and the alignment of what is added.
const WORD: usize = 8;
const HASH: usize = 4;
const ALIGN: usize = 16;
/// A key record: a header of kind 6 whose entry after it (+0x10) points back tagged 5 and holds
/// the key at +0x18, as `or-io` writes them (`embed_texture`).
const RECORD_KIND: u64 = 6;
const RECORD_TAG: u64 = 5;
const RECORD_ENTRY: usize = 0x10;
const RECORD_KEY: usize = 0x18;
const RECORD_LEN: usize = 0x20;
/// A texture object: its view aimed at from +0x28 lies at +0x50; its name record at +0x30; the
/// word 2 at +0x4C.
const OBJECT_VIEW: usize = 0x28;
const OBJECT_NAME: usize = 0x30;
const OBJECT_WORD: usize = 0x4c;
const OBJECT_VIEW_AT: usize = 0x50;
const OBJECT_WORD_VALUE: u32 = 2;
const OBJECT_LEN: usize = 0x70;
/// The fragment's drawable, its shader group, the group's dictionary.
const DRAWABLE: usize = 0x18;
const GROUP: usize = 0x10;
const DICTIONARY: usize = 0x08;
/// The dictionary's hash list and texture list: pointer, then count and capacity (u16 each).
const HASHES: usize = 0x20;
const TEXTURES: usize = 0x30;
const COUNT: usize = 8;
const CAPACITY: usize = 10;

/// `textures` embedded in the fragment `sections` hold, one dictionary listing them all, each
/// under the 64-bit key and 32-bit word of its name (what [`crate::write::bind`] keys the shaders to).
///
/// Stock VI cars have neither a `.ztd` of their own nor an embedded texture; LCK Car Maker
/// embeds every texture of a car in its models. `or-io` embeds one texture per drawable, so
/// each is embedded alone with the previous dictionary detached (its object stays, and
/// `or-io`'s re-pack keeps the pixels of every texture object it finds), and the last dictionary
/// is then given lists of all of them, sorted by word. Read back before it returns.
///
/// # Errors
/// `or-io` refuses an embed, the section is not laid out as expected, or a texture does not
/// read back.
pub fn embed(sections: &mut Rpf9Sections, textures: &[&ModelTexture]) -> Result<(), Error> {
    for t in textures {
        let group = group_of(&sections.virtual_section).ok_or(Error::Lost("the shader group"))?;
        sections.virtual_section[group + DICTIONARY..group + DICTIONARY + WORD].fill(0);
        let (key, word) = names(t);
        embed_texture(sections, true, key, word, t).map_err(|source| Write::Embed {
            texture: t.name.clone(),
            source,
        })?;
    }
    if textures.len() > 1 {
        list_all(sections, textures)?;
    }
    check(sections, textures)
}

fn names(t: &ModelTexture) -> (u64, u32) {
    (
        name_hash64(t.name.as_bytes()),
        name_hash32(t.name.as_bytes()),
    )
}

/// The attached dictionary given lists of every texture of `textures`, sorted by word.
fn list_all(sections: &mut Rpf9Sections, textures: &[&ModelTexture]) -> Result<(), Error> {
    let n = textures.len();
    let hashes = (HASH * n).next_multiple_of(ALIGN);
    let by = isize::try_from((hashes + WORD * n).next_multiple_of(ALIGN))
        .map_err(|_| Write::TooManyTextures(n))?;
    let count = u16::try_from(n).map_err(|_| Write::TooManyTextures(n))?;
    let pointers = pointers(sections);
    let end = sections.virtual_section.len();
    let at =
        grow_section(sections, &pointers, Rpf9Section::Virtual, end, by).map_err(Write::Grow)?;
    // found after the grow, which may move what lies after the block map
    let mut listed = Vec::with_capacity(n);
    for t in textures {
        let (key, word) = names(t);
        let o =
            object_of(&sections.virtual_section, key).ok_or(Error::Lost("an embedded texture"))?;
        listed.push((word, o));
    }
    listed.sort_unstable();
    let v = &mut sections.virtual_section;
    for (i, (word, o)) in listed.iter().enumerate() {
        let h = at + HASH * i;
        v[h..h + HASH].copy_from_slice(&word.to_le_bytes());
        let p = at + hashes + WORD * i;
        v[p..p + WORD].copy_from_slice(&(VIRTUAL + *o as u64).to_le_bytes());
    }
    let group = group_of(v).ok_or(Error::Lost("the shader group"))?;
    let d = pointee(v, group + DICTIONARY).ok_or(Error::Lost("the embedded dictionary"))?;
    for (field, list) in [(HASHES, at), (TEXTURES, at + hashes)] {
        v[d + field..d + field + WORD].copy_from_slice(&(VIRTUAL + list as u64).to_le_bytes());
        for c in [COUNT, CAPACITY] {
            v[d + field + c..d + field + c + 2].copy_from_slice(&count.to_le_bytes());
        }
    }
    Ok(())
}

/// Every texture read back from the written dictionary, under its key and word, its pixels
/// untiled.
fn check(sections: &Rpf9Sections, textures: &[&ModelTexture]) -> Result<(), Error> {
    let mut head = read_drawable_head(&sections.virtual_section, Some(&sections.physical), true)
        .map_err(Write::Dictionary)?;
    for t in textures {
        let (key, word) = names(t);
        let back = head
            .textures
            .iter()
            .position(|r| r.as_ref().is_err() || r.as_ref().is_ok_and(|r| r.key == key))
            .ok_or_else(|| Write::Missing(t.name.clone()))?;
        match head.textures.remove(back) {
            Ok(r) if r.hash == word && r.texture.texture.is_ok() => {}
            Ok(_) => return Err(Write::OtherWord(t.name.clone()).into()),
            Err(e) => return Err(Write::Texture(e).into()),
        }
    }
    Ok(())
}

fn group_of(v: &[u8]) -> Option<usize> {
    pointee(v, pointee(v, DRAWABLE)? + GROUP)
}

fn word_at(v: &[u8], o: usize) -> Option<u64> {
    v.get(o..o + WORD)
        .map(|b| u64::from_le_bytes(b.try_into().unwrap_or_default()))
}

/// The texture object whose key record states `key`. A shader's slot may aim at another record
/// of the same key, so every such record is tried, and only an object of the form `or-io`
/// writes is taken.
fn object_of(v: &[u8], key: u64) -> Option<usize> {
    let entries: BTreeSet<u64> = (0..v.len().saturating_sub(RECORD_LEN - 1))
        .step_by(ALIGN)
        .filter(|&h| {
            let tagged = VIRTUAL + h as u64 + RECORD_TAG;
            word_at(v, h) == Some(RECORD_KIND)
                && word_at(v, h + RECORD_ENTRY) == Some(tagged)
                && word_at(v, h + RECORD_KEY) == Some(key)
        })
        .map(|h| VIRTUAL + (h + RECORD_ENTRY) as u64)
        .collect();
    (0..v.len().saturating_sub(OBJECT_LEN - 1))
        .step_by(WORD)
        .find(|&o| {
            word_at(v, o + OBJECT_NAME).is_some_and(|w| entries.contains(&w))
                && word_at(v, o + OBJECT_VIEW) == Some(VIRTUAL + (o + OBJECT_VIEW_AT) as u64)
                && v.get(o + OBJECT_WORD..o + OBJECT_WORD + HASH)
                    == Some(&OBJECT_WORD_VALUE.to_le_bytes()[..])
        })
}

/// The virtual-section offsets of every word that reads as a pointer into either section, the
/// list `or-io`'s own grows move.
fn pointers(s: &Rpf9Sections) -> Vec<usize> {
    let v = &s.virtual_section;
    (0..v.len().saturating_sub(WORD - 1))
        .step_by(WORD)
        .filter(|&o| {
            let w = word_at(v, o).unwrap_or(0);
            let target = usize::try_from(w & TARGET).unwrap_or(usize::MAX);
            w >> HIGH_HALF == 0
                && match w >> NIBBLE_SHIFT {
                    VIRTUAL_NIBBLE => target < v.len(),
                    PHYSICAL_NIBBLE => target < s.physical.len(),
                    _ => false,
                }
        })
        .collect()
}
