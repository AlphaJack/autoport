//! Each written geometry's shader bound to its V colour map.
//!
//! As Vehicle Forge binds its own (`compiler/native_materials.py`), the diffuse slot, and on a layered shader its colour slots,
//! take a key whose record names the texture by its 32-bit hash. The game finds that texture in
//! the car's texture dictionary, which [`crate::write::textures`] writes.
//!
//! A shader shared by geometries of different V materials takes the largest mesh's map; the
//! normal and specular slots keep the donor's, since V stores those maps in other encodings.

use std::collections::BTreeMap;

use or_io::container::rpf::{Rpf9Role, Rpf9Sections};
use or_io::gta6::hash::{name_hash32, name_hash64};
use or_io::gta6::headerless::{ParameterValue, Shader, write_materials_with};

use crate::fit::material::is_colour;
use crate::read::source::Source;
use crate::{Error, Write};

/// The diffuse sampler's parameter hash, and the colour samplers of the layered families
/// (`native_finishes.py`, `COLOUR`), which Vehicle Forge binds to the diffuse map too.
pub const DIFFUSE: u32 = 0xc8e8_c282;
const COLOUR: [u32; 2] = [0x3463_94ea, 0x7d4f_12e2];

/// One written mesh: its V shader, its vertex count and the donor shader its geometry draws with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drawn {
    pub source_shader: u16,
    pub vertices: usize,
    pub donor_shader: u16,
}

/// The colour map each donor shader takes: the one of the largest mesh drawn with it whose V
/// material names a texture among `held`.
#[must_use]
pub fn maps(source: &Source, drawn: &[Drawn], held: &[String]) -> BTreeMap<u16, String> {
    let mut order = drawn.to_vec();
    order.sort_by_key(|d| std::cmp::Reverse(d.vertices));
    let mut out = BTreeMap::new();
    for d in order {
        let Some(material) = source.materials.get(usize::from(d.source_shader)) else {
            continue;
        };
        let found = (material.textures.iter())
            .filter(|n| is_colour(n))
            .find(|n| held.iter().any(|h| h.eq_ignore_ascii_case(n)));
        if let Some(name) = found {
            out.entry(d.donor_shader)
                .or_insert_with(|| name.to_ascii_lowercase());
        }
    }
    out
}

/// `shaders` with the colour slots of each shader `maps` names keyed to its map; how many slots.
#[must_use]
pub fn keyed(shaders: &[Shader], maps: &BTreeMap<u16, String>) -> (Vec<Shader>, usize) {
    let mut out = shaders.to_vec();
    let mut slots = 0;
    for (&index, name) in maps {
        let Some(shader) = out.get_mut(usize::from(index)) else {
            continue;
        };
        let key = name_hash64(name.as_bytes());
        let wanted: Vec<u8> = (shader.parameters.iter())
            .filter_map(|p| match p.value {
                ParameterValue::Texture { slot }
                    if p.hash == DIFFUSE || COLOUR.contains(&p.hash) =>
                {
                    Some(slot)
                }
                _ => None,
            })
            .collect();
        for slot in wanted {
            if let Some(k) = shader.texture_keys.get_mut(usize::from(slot)) {
                *k = Some(key);
                slots += 1;
            }
        }
    }
    (out, slots)
}

/// The shaders of the fragment `sections` holds bound as `maps` says; a line saying what was done.
///
/// # Errors
/// `or-io` does not lay the edited shaders out.
pub fn bind(
    sections: &mut Rpf9Sections,
    shaders: &[Shader],
    maps: &BTreeMap<u16, String>,
) -> Result<String, Error> {
    let (edited, slots) = keyed(shaders, maps);
    let words: BTreeMap<u64, u32> = (maps.values())
        .map(|n| (name_hash64(n.as_bytes()), name_hash32(n.as_bytes())))
        .collect();
    write_materials_with(
        Rpf9Role::DrawableWithBound,
        sections,
        None,
        &edited,
        &|key| words.get(&key).copied(),
    )
    .map_err(Write::Materials)?;
    Ok(format!(
        "{} shaders bound to their V colour maps ({slots} texture slots): {}",
        maps.len(),
        maps.values().cloned().collect::<Vec<_>>().join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use or_io::gta6::hash::name_hash64;
    use or_io::gta6::headerless::{Parameter, ParameterValue, Shader};

    use super::{DIFFUSE, Drawn, keyed, maps};
    use crate::read::source::{Material, Source};

    #[test]
    fn the_largest_mesh_names_a_shared_shaders_map() {
        let source = Source {
            materials: vec![
                Material {
                    effect: 0,
                    textures: vec!["Body".to_owned(), "body_n".to_owned()],
                },
                Material {
                    effect: 0,
                    textures: vec!["trim".to_owned()],
                },
            ],
            ..Source::default()
        };
        let drawn = [
            Drawn {
                source_shader: 1,
                vertices: 10,
                donor_shader: 4,
            },
            Drawn {
                source_shader: 0,
                vertices: 99,
                donor_shader: 4,
            },
            Drawn {
                source_shader: 1,
                vertices: 5,
                donor_shader: 2,
            },
        ];
        let held = ["body".to_owned(), "trim".to_owned()];
        let m = maps(&source, &drawn, &held);
        assert_eq!(m.get(&4).map(String::as_str), Some("body"));
        assert_eq!(m.get(&2).map(String::as_str), Some("trim"));

        let shader = Shader {
            name_hash: 0,
            texture_keys: vec![Some(1), Some(2)],
            parameters: vec![
                Parameter {
                    hash: 0,
                    value: ParameterValue::Texture { slot: 0 },
                },
                Parameter {
                    hash: DIFFUSE,
                    value: ParameterValue::Texture { slot: 1 },
                },
            ],
        };
        let shaders = vec![shader.clone(), shader.clone(), shader];
        let (out, slots) = keyed(&shaders, &m);
        assert_eq!(slots, 1);
        assert_eq!(
            out[2].texture_keys,
            vec![Some(1), Some(name_hash64(b"trim"))]
        );
        assert_eq!(out[0], shaders[0]);
    }
}
