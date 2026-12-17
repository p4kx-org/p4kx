// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::texture_codec::{DdsPngEncoding, DdsTransfer, DxgiFormat, TextureFormat};
use p4kx_extraction::{LoadedTexture, RgbaImage};

use super::SceneTextures;

#[test]
fn base_texture_upload_encodes_linear_rgb_before_mip_generation() -> Result<(), Box<dyn Error>> {
    const RGBA8_UNORM: TextureFormat = TextureFormat::Dxgi(DxgiFormat(28));
    let linear = [128, 64, 16, 255, 16, 128, 64, 81];
    let srgb = [188, 137, 71, 255, 71, 188, 137, 81];
    for (transfer, pixels) in [
        (DdsTransfer::Linear, linear),
        (DdsTransfer::Srgb, srgb),
        (DdsTransfer::Unknown, srgb),
    ] {
        let image = RgbaImage::new(2, 1, pixels.to_vec())?;
        let encoding = DdsPngEncoding::of(RGBA8_UNORM, transfer);
        let texture = LoadedTexture::new(image, true).with_dds_transfer(transfer, encoding);
        let mut textures = Vec::new();
        SceneTextures::default()
            .keep_texture(texture, &mut textures, None)
            .ok_or("rejected base texture")?;
        let (base, mips) = textures.first().ok_or("missing upload")?.take_pixels();
        assert_eq!(base, srgb, "sRGB upload for {transfer:?}");
        let mip = mips.first().ok_or("missing mip")?;
        assert_eq!(
            mip.rgba,
            [145, 165, 110, 168],
            "linear mean for {transfer:?}"
        );
    }
    Ok(())
}

#[test]
fn a_mask_must_clip_at_the_material_cutoff() -> Result<(), Box<dyn Error>> {
    let mut textures = Vec::new();
    let mut kept = SceneTextures::default();
    for (has_alpha, opacity, masked) in [
        (true, u8::MAX, false),
        (false, 0, false),
        (true, 0, true),
        (true, 127, true),
        (true, 128, true),
        (true, 254, true),
    ] {
        let rgba = vec![0, 0, 0, 255, 0, 0, 0, opacity];
        let texture = LoadedTexture::new(RgbaImage::new(2, 1, rgba)?, has_alpha);
        let index = kept
            .keep_texture(texture, &mut textures, None)
            .ok_or("missing test texture")?;
        assert_eq!(
            kept.clips(index, 1.0),
            masked,
            "alpha flag {has_alpha}, opacity {opacity}"
        );
        assert_eq!(
            kept.clips(index, 0.5),
            has_alpha && opacity < 128,
            "cutoff 0.5"
        );
    }
    assert!(
        !kept.clips(u32::MAX, 1.0),
        "unknown texture cannot clip decals"
    );
    Ok(())
}
