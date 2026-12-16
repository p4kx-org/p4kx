// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_blender::{Manifest, TextureEncoding, TextureRendition, TextureUse};
use p4kx_extraction::Archive;
use p4kx_testkit::{TestEntry, test_key};

use super::{TestResult, emission_dds, fixture_with_image, write_glow_fixture};

#[test]
fn illum_blend_shares_colour_pixels_but_keeps_tiling_and_mask_data_separate() -> TestResult {
    let library = br#"<Material><SubMaterials><Material/><Material Shader="Illum" MtlFlags="1024"/>
        <Material Name="Paint" Shader="Illum" StringGenMask="%BLENDLAYER"><Textures>
            <Texture Map="TexSlot9" File="objects/test/paint_diff.dds"/>
            <Texture Map="TexSlot1" File="objects/test/paint_diff.dds"><TexMod TileU="5"/></Texture>
            <Texture Map="TexSlot12" File="objects/test/paint_diff.dds"/>
        </Textures></Material></SubMaterials></Material>"#;
    let image = TestEntry::stored(
        "Data/Objects/Test/paint_diff.dds",
        emission_dds([128, 64, 32, 255])?,
    );
    let fixture = fixture_with_image(&["Glow"], library, image)?;
    let archive = Archive::open_with_key(&fixture.path, Some(test_key()))?;
    let out = tempfile::tempdir()?;
    let package = out.path().join("scene");
    write_glow_fixture(&archive, &package)?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(package.join("scene.json"))?)?;
    let paint = manifest
        .materials
        .iter()
        .find(|row| row.name == "Paint")
        .ok_or("paint")?;
    let [secondary, primary, mask] = paint.textures.as_slice() else {
        return Err("expected both colours and a mask".into());
    };
    assert_eq!(secondary.usage, TextureUse::Other);
    assert_eq!(primary.usage, TextureUse::Diffuse);
    assert_eq!(secondary.elements.as_slice(), &[]);
    let tiling = primary.elements.first().ok_or("tiling")?;
    assert_eq!(tiling.name, "TexMod");
    let scale = tiling.attributes.first().ok_or("scale")?;
    assert_eq!(scale.name, "TileU");
    assert_eq!(scale.value, "5");
    assert_eq!(secondary.texture, primary.texture);
    for (slot, rendition, encoding) in [
        (
            secondary,
            TextureRendition::Colour,
            TextureEncoding::LinearColour,
        ),
        (mask, TextureRendition::Data, TextureEncoding::Data),
    ] {
        let image = manifest
            .textures
            .iter()
            .find(|row| Some(&row.id) == slot.texture.as_ref())
            .ok_or("image")?;
        assert_eq!(image.source_rendition, Some(rendition));
        assert_eq!(image.encoding, Some(encoding));
    }
    Ok(())
}
