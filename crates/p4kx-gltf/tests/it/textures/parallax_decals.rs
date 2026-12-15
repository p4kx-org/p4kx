// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Coverage of alpha-tested decals with diffuse alpha or a separate RGB mask.

use std::error::Error;

use p4kx_gltf::{GlbOptions, LoadedTexture, MaterialMode};
use p4kx_testkit::TestMtlMaterial;
use p4kx_testkit::gltf::material::AlphaMode;
use p4kx_texture::RgbaImage;

use super::support::{self, Stub, TestResult};

const DIFFUSE: &str = "objects/test/panel_diff.dds";
const MASK: &str = "Objects/Test/panel_mask.tif";
const PIXEL: [u8; 4] = [125, 70, 32, 127];
const CUTOFF: f32 = 0.03;

fn decal(name: &str, mask: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(name)
        .shader("MeshDecal")
        .string_gen_mask("%DIFFUSE_MAP%VERTDATA%PARALLAX_OCCLUSION_MAPPING%USE_DAMAGE_MAP")
        .diffuse([1.0; 3])
        .emissive([1.0; 3])
        .glow(1.0)
        .alpha_test(CUTOFF)
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", mask)
}

fn diffuse_only() -> Result<Stub, Box<dyn Error>> {
    Ok(Stub::default()
        .sized()
        .with(DIFFUSE, &support::texture(PIXEL, true)?))
}

fn hull_motif(name: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(name)
        .shader("MeshDecal")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot1", DIFFUSE)
}

#[test]
fn unmasked_motif_needs_its_image_even_with_a_normal_map() -> TestResult {
    const NORMAL: &str = "objects/test/hull_ddna.dds";
    let source = [
        support::plain("unused"),
        hull_motif("letters"),
        hull_motif("stripe").texture("TexSlot2", NORMAL),
    ];
    let normal = support::texture([128, 128, 255, 255], false)?;
    let loader = Stub::default().sized().with(NORMAL, &normal);
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_colour_samples(),
        support::textured(),
    ] {
        let (glb, _) = support::export(&source, &loader, &options)?;
        for name in ["letters", "stripe"] {
            let slot = support::material(&glb, name)?;
            assert_eq!(slot.alpha_mode(), AlphaMode::Blend);
            let pbr = slot.pbr_metallic_roughness();
            assert!(pbr.base_color_texture().is_none());
            assert!(pbr.base_color_factor()[3].abs() < f32::EPSILON, "{name}");
        }
    }
    let loader = diffuse_only()?.with(NORMAL, &normal);
    let (glb, _) = support::export(&source, &loader, &support::textured())?;
    for name in ["letters", "stripe"] {
        let slot = support::material(&glb, name)?;
        let pbr = slot.pbr_metallic_roughness();
        assert!(pbr.base_color_texture().is_some());
        assert_eq!(pbr.base_color_factor()[3].to_bits(), 1.0_f32.to_bits());
    }
    Ok(())
}

#[test]
fn unmasked_motif_preserves_other_sources_of_colour_and_coverage() -> TestResult {
    for control in [
        hull_motif("control").diffuse([0.2, 0.4, 0.6]),
        hull_motif("control").specular([0.6, 0.7, 0.8]),
        hull_motif("control").emissive([1.0; 3]).glow(2.0),
        hull_motif("control").texture("TexSlot7", "objects/test/hull_mask.dds"),
        hull_motif("control").texture("TexSlot6", "$TintPaletteDecal"),
    ] {
        let source = [support::plain("unused"), control, support::plain("trim")];
        let (glb, _) = support::export(&source, &Stub::default(), &GlbOptions::default())?;
        let pbr = support::material(&glb, "control")?.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_factor()[3].to_bits(), 1.0_f32.to_bits());
    }
    Ok(())
}

#[test]
fn shared_diffuse_uses_each_masks_luminance_at_the_diffuse_size() -> TestResult {
    let source = [
        support::plain("unused"),
        decal("panel", MASK),
        decal("trim", "Objects/Test/trim_mask.tif"),
    ];
    let stripes = RgbaImage::new(1, 2, vec![0, 0, 222, 255, 0, 192, 0, 255])?;
    let loader = diffuse_only()?
        .with(
            "objects/test/panel_mask.dds",
            &LoadedTexture::new(stripes, false),
        )
        .with(
            "objects/test/trim_mask.dds",
            &support::texture([255, 0, 0, 255], false)?,
        );
    let (glb, summary) = support::export(&source, &loader, &support::textured())?;
    assert!(
        summary.texture_fallbacks.is_empty(),
        "both masks are present"
    );
    let [red, green, blue, _] = PIXEL;
    for (name, rows) in [("panel", [16, 137]), ("trim", [54, 54])] {
        let slot = support::material(&glb, name)?;
        assert_eq!(
            slot.alpha_mode(),
            AlphaMode::Blend,
            "partial coverage on {name}"
        );
        let [_, _, _, opacity] = slot.pbr_metallic_roughness().base_color_factor();
        assert!(
            (opacity - 1.0).abs() < f32::EPSILON,
            "the mask supplies coverage on {name}"
        );
        let image = support::base_image(&glb, &slot)?;
        assert_eq!(
            (image.width, image.height),
            (support::SIDE, support::SIDE),
            "diffuse size for {name}"
        );
        for (row, alpha) in [0, 1].into_iter().zip(rows) {
            for column in 0..support::SIDE {
                assert_eq!(
                    image.pixel(column, row),
                    Some([red, green, blue, alpha]),
                    "diffuse RGB and linear mask coverage for {name} at ({column}, {row})"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_luminous_decal_without_its_mask_has_zero_coverage() -> TestResult {
    let source = [
        support::plain("unused"),
        decal("panel", MASK),
        support::plain("hull"),
    ];
    let loader = diffuse_only()?;
    for options in [GlbOptions::default(), support::textured()] {
        let (glb, summary) = support::export(&source, &loader, &options)?;
        let slot = support::material(&glb, "panel")?;
        assert_eq!(
            slot.alpha_mode(),
            AlphaMode::Blend,
            "zero alpha must take effect"
        );
        let [_, _, _, alpha] = slot.pbr_metallic_roughness().base_color_factor();
        assert!(alpha.abs() < f32::EPSILON, "no unmasked glow on the hull");
        if options.materials == MaterialMode::Textures {
            let [failure] = summary.texture_fallbacks.as_slice() else {
                return Err("only the mask texture is missing".into());
            };
            assert_eq!(failure.file, MASK, "preserve the authored path");
        } else {
            assert!(
                summary.texture_fallbacks.is_empty(),
                "colour mode reads no images"
            );
        }
    }
    Ok(())
}

#[test]
fn unlit_parallax_decals_keep_the_authored_diffuse_alpha_test() -> TestResult {
    let source = [
        support::plain("unused"),
        decal("off", MASK).glow(0.0),
        decal("black", MASK).emissive([0.0; 3]),
    ];
    let (glb, summary) = support::export(&source, &diffuse_only()?, &support::textured())?;
    assert!(
        summary.texture_fallbacks.is_empty(),
        "unlit decals need no separate mask"
    );
    for name in ["off", "black"] {
        let slot = support::material(&glb, name)?;
        assert_eq!(
            slot.alpha_mode(),
            AlphaMode::Mask,
            "keep the alpha test on {name}"
        );
        assert_eq!(
            slot.alpha_cutoff().map(f32::to_bits),
            Some(CUTOFF.to_bits()),
            "authored cutoff for {name}"
        );
        let alpha = slot.pbr_metallic_roughness().base_color_factor()[3];
        assert!(
            (alpha - 1.0).abs() < f32::EPSILON,
            "use image alpha on {name}"
        );
        let image = support::base_image(&glb, &slot)?;
        assert_eq!(
            image.pixel(0, 0),
            Some(PIXEL),
            "retain diffuse alpha on {name}"
        );
    }
    Ok(())
}

#[test]
fn masked_mesh_decals_keep_their_cutoff_but_draw_nothing_without_a_base_image() -> TestResult {
    let source = [
        support::plain("unused"),
        decal("panel", MASK).glow(0.0).alpha_test(0.3),
        support::plain("text")
            .shader("MeshDecal")
            .alpha_test(0.5)
            .texture("TexSlot1", DIFFUSE),
    ];
    for options in [GlbOptions::default(), support::textured()] {
        let (glb, _) = support::export(&source, &Stub::default(), &options)?;
        for (name, cutoff) in [("panel", 0.3_f32), ("text", 0.5_f32)] {
            let slot = support::material(&glb, name)?;
            assert_eq!(slot.alpha_mode(), AlphaMode::Mask);
            assert_eq!(
                slot.alpha_cutoff().map(f32::to_bits),
                Some(cutoff.to_bits())
            );
            let pbr = slot.pbr_metallic_roughness();
            assert!(pbr.base_color_texture().is_none());
            assert!(pbr.base_color_factor()[3].abs() < f32::EPSILON, "{name}");
        }
    }
    Ok(())
}

#[test]
fn an_opaque_image_and_a_masked_hull_without_an_image_keep_full_coverage() -> TestResult {
    let source = [
        support::plain("unused"),
        decal("panel", MASK).glow(0.0),
        support::plain("hull").alpha_test(0.5),
    ];
    let loader = Stub::default().with(DIFFUSE, &support::texture([255; 4], false)?);
    let (glb, _) = support::export(&source, &loader, &support::textured())?;
    for name in ["panel", "hull"] {
        let slot = support::material(&glb, name)?;
        assert_eq!(slot.alpha_mode(), AlphaMode::Mask);
        let pbr = slot.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_texture().is_some(), name == "panel");
        assert!((pbr.base_color_factor()[3] - 1.0).abs() < f32::EPSILON);
    }
    Ok(())
}
