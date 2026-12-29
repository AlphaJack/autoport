//! V textures (a model's embedded dictionary, or a `.ytd`) as VI ones: the same blocks,
//! tiled into VI's 4 KiB chains by `or-io` (`HeldTexture::tiled`). They are embedded in the
//! model by [`crate::write::textures`].

use or_io::Asset;
use or_io::codec::texture::TextureSource;
use or_io::gta5::{DrawableTarget, RmcDrawable};
use or_io::gta6::headerless::{HeldTexture, ModelTexture};

use crate::Error;

pub type Held = HeldTexture;

/// The textures a V file holds: a model's embedded dictionary, or a texture dictionary's.
///
/// # Errors
/// Not a file `or-io` reads.
pub fn read(bytes: &[u8]) -> Result<Vec<Held>, Error> {
    let asset = or_io::from_bytes(bytes).map_err(Error::Source)?;
    Ok(match asset {
        Asset::Fragment(f) => f
            .common_drawable
            .as_ref()
            .map_or_else(Vec::new, |d| embedded(&d.base)),
        Asset::FragmentGen9(f) => f
            .common_drawable
            .as_ref()
            .map_or_else(Vec::new, |d| embedded(&d.base)),
        Asset::Drawable(d) => embedded(&d.base),
        Asset::DrawableGen9(d) => embedded(&d.base),
        Asset::TextureDict(d) => listed(&d.entries, |t| &t.name),
        Asset::TextureDictGen9(d) => listed(&d.entries, |t| &t.name),
        _ => Vec::new(),
    })
}

fn embedded<T: DrawableTarget>(d: &RmcDrawable<T>) -> Vec<Held>
where
    T::Texture: TextureSource,
{
    let Some(dictionary) = d
        .shader_group
        .as_ref()
        .and_then(|g| g.texture_dictionary.as_ref())
    else {
        return Vec::new();
    };
    listed(&dictionary.entries, T::texture_name)
}

/// Every texture of a dictionary's entries, each under the name `name` gives it.
fn listed<X: TextureSource>(entries: &[Option<Box<X>>], name: impl Fn(&X) -> &str) -> Vec<Held> {
    entries
        .iter()
        .flatten()
        .map(|t| held(name(t), &**t))
        .collect()
}

fn held(name: &str, t: &(impl TextureSource + ?Sized)) -> Held {
    let (width, height) = t.stored_size();
    HeldTexture {
        name: name.to_ascii_lowercase(),
        width: u16::try_from(width).unwrap_or(u16::MAX),
        height: u16::try_from(height).unwrap_or(u16::MAX),
        format: t.pixel_format(),
        srgb: t.is_srgb(),
        mips: u8::try_from(t.stored_levels()).unwrap_or(u8::MAX),
        pixels: t.payload().to_vec(),
    }
}

/// Each texture tiled for VI, and one line for each that is not.
#[must_use]
pub fn tiled(textures: &[Held]) -> (Vec<ModelTexture>, Vec<String>) {
    let (mut out, mut report) = (Vec::new(), Vec::new());
    for t in textures {
        match t.tiled(None) {
            Ok(m) => out.push(m),
            Err(e) => report.push(format!("texture {}: not converted: {e}", t.name)),
        }
    }
    (out, report)
}
