// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, Texture};
use p4kx_gltf::LoadedTexture;
use p4kx_texture::RgbaImage;

pub(crate) const HUE_TABLE: &str = "Engine/EngineAssets/Textures/layerblendHueLUT.dds";
const MAX_EDGE: u32 = 128;

pub(crate) fn read(archive: &Archive) -> Result<LoadedTexture, String> {
    let texture = Texture::from_archive(archive, HUE_TABLE).map_err(|e| e.to_string())?;
    let header = texture.header();
    let side = header.width();
    if !(2..=MAX_EDGE).contains(&side)
        || header.height() != side
        || !(2..=MAX_EDGE).contains(&header.depth())
        || header.surfaces() != 1
    {
        return Err("unsupported hue volume dimensions".into());
    }
    let slices = texture.decode_surfaces(0).map_err(|e| e.to_string())?;
    atlas(&slices, side, header.depth()).map(|image| LoadedTexture::new(image, true))
}

fn atlas(slices: &[RgbaImage], side: u32, depth: u32) -> Result<RgbaImage, String> {
    if slices.len() != depth as usize
        || slices
            .iter()
            .any(|slice| slice.width() != side || slice.height() != side)
    {
        return Err("incomplete hue volume".into());
    }
    let stride = side as usize * 4;
    let mut pixels = Vec::with_capacity(stride * side as usize * slices.len());
    for y in 0..side as usize {
        for slice in slices {
            let row = slice
                .pixels()
                .get(y * stride..(y + 1) * stride)
                .ok_or("incomplete hue row")?;
            pixels.extend_from_slice(row);
        }
    }
    RgbaImage::new(side * depth, side, pixels).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{RgbaImage, atlas};
    #[test]
    fn keeps_xyz_order_in_horizontal_slices() -> Result<(), Box<dyn std::error::Error>> {
        let a = RgbaImage::new(2, 2, (0..16).collect())?;
        let b = RgbaImage::new(2, 2, (16..32).collect())?;
        assert!(atlas(std::slice::from_ref(&a), 2, 2).is_err());
        let image = atlas(&[a, b], 2, 2)?;
        assert_eq!((image.width(), image.height()), (4, 2));
        let expected = (0..8)
            .chain(16..24)
            .chain(8..16)
            .chain(24..32)
            .collect::<Vec<_>>();
        assert_eq!(image.pixels(), expected);
        Ok(())
    }
}
