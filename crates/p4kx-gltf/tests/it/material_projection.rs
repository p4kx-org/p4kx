// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Static material coverage in ordinary glTF and indexed Blender-package geometry.

use p4kx_gltf::GlbOptions;
use p4kx_testkit::TestMtlMaterial;
use p4kx_testkit::gltf::material::AlphaMode;
use serde_json::Value;

use crate::textures::support::{Stub, TestResult, export, material, plain, texture, textured};

fn decal() -> TestMtlMaterial {
    TestMtlMaterial::new("decal")
        .shader("Illum")
        .string_gen_mask("%DECAL%DECAL_OPACITY_MAP")
        .alpha_test(0.4)
        .diffuse([1.0; 3])
        .texture("TexSlot1", "mark_diff.tif")
}

#[test]
fn the_illum_shape_requires_real_mask_samples() -> TestResult {
    let source = [plain("unused"), decal(), plain("paint")];
    for (has_alpha, sample) in [(true, 128), (true, 255), (false, 0)] {
        let map = texture([245, 246, 247, sample], has_alpha)?;
        let loader = Stub::default().with("mark_diff.dds", &map);
        let (glb, _) = export(&source, &loader, &textured())?;
        let decal = material(&glb, "decal")?;
        assert_eq!(decal.alpha_mode(), AlphaMode::Mask, "authored mask");
        let colour = decal.pbr_metallic_roughness().base_color_factor();
        assert_eq!(colour[3].to_bits(), 0, "alpha {has_alpha} sample {sample}");
        assert!(
            decal.extras().is_none(),
            "ordinary GLB has no package annotations"
        );
    }
    Ok(())
}

#[test]
fn blended_parallax_decals_need_the_diffuse_alpha_but_the_specular_surface_remains() -> TestResult {
    let panel = decal()
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .alpha_test(0.01)
        .string_gen_mask("%NORMAL_MAP%DECAL%PARALLAX_OCCLUSION_MAPPING")
        .texture("TexSlot2", "mark_ddna.tif")
        .texture("TexSlot8", "mark_displ.tif");
    let surface = panel
        .clone()
        .attribute("Name", "panel")
        .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%DECAL%PARALLAX_OCCLUSION_MAPPING")
        .texture("TexSlot4", "mark_spec.tif");
    let source = [plain("unused"), panel, surface];
    let loader = decal_loader([0, 128, 255, 255])?;
    for (options, visible) in [
        (GlbOptions::default(), false),
        (GlbOptions::default().with_colour_samples(), false),
        (textured(), true),
    ] {
        let (glb, _) = export(&source, &loader, &options)?;
        for (name, covered) in [("decal", visible), ("panel", true)] {
            let slot = material(&glb, name)?;
            assert_eq!(slot.alpha_mode(), AlphaMode::Mask, "{name}");
            assert_eq!(slot.alpha_cutoff(), Some(0.01), "{name}");
            let factor = slot.pbr_metallic_roughness().base_color_factor();
            assert_eq!(factor[3] > 0.0, covered, "{name} with mask {visible}");
        }
    }
    Ok(())
}

#[test]
fn a_package_distinguishes_an_external_mask_from_a_runtime_projection() -> TestResult {
    let ui = plain("projection")
        .shader("UIPlane")
        .texture("TexSlot9", "$RenderToTexture");
    let source = [plain("unused"), ui, decal()];
    let (glb, _) = export(
        &source,
        &Stub::default(),
        &GlbOptions::default().with_material_indices(),
    )?;
    for (name, projection) in [("projection", Some(true)), ("decal", None)] {
        let slot = material(&glb, name)?;
        let extras = slot.extras().as_ref().ok_or("indexed material")?;
        let fields: Value = serde_json::from_str(extras.get())?;
        assert_eq!(
            fields.get("p4kx_static_overlay").and_then(Value::as_bool),
            projection,
            "{name}"
        );
        assert_eq!(
            fields.get("p4kx_index").and_then(Value::as_u64),
            slot.index().map(|index| index as u64),
            "{name}"
        );
        assert!(
            slot.pbr_metallic_roughness().base_color_factor()[3].abs() < f32::EPSILON,
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn static_display_background_and_clipped_effect_preserve_the_authored_values() -> TestResult {
    let display = TestMtlMaterial::new("screen")
        .shader("DisplayScreen")
        .diffuse([1.0; 3])
        .texture("TexSlot9", "$RenderToTexture")
        .public_param("BackColour", "0.01,0.02,0.03");
    let effect = plain("effect").shader("VFX_Transparent").alpha_test(0.5);
    for (opacity, expected) in [(0.2, 0.0), (0.7, 0.7)] {
        let source = [
            plain("unused"),
            display.clone(),
            effect.clone().opacity(opacity),
        ];
        let (glb, _) = export(&source, &Stub::default(), &GlbOptions::default())?;
        let screen = material(&glb, "screen")?
            .pbr_metallic_roughness()
            .base_color_factor();
        assert_eq!(
            screen,
            [0.01, 0.02, 0.03, 1.0],
            "display without a static image"
        );
        let colour = material(&glb, "effect")?
            .pbr_metallic_roughness()
            .base_color_factor();
        assert!(
            (colour[3] - expected).abs() < f32::EPSILON,
            "effect opacity {opacity}"
        );
    }
    Ok(())
}

fn lettering() -> TestMtlMaterial {
    decal()
        .opacity(0.5)
        .public_param("DecalDiffuseOpacity", "0.5")
}

#[test]
fn masked_illum_opacity_requires_a_clipped_image() -> TestResult {
    let source = [plain("unused"), lettering(), plain("paint")];
    let load = |sample, alpha| -> Result<Stub, Box<dyn std::error::Error>> {
        let map = texture([245, 246, 247, sample], alpha)?;
        Ok(Stub::default().with("mark_diff.dds", &map))
    };
    for (case, loader, options) in [
        ("missing", Stub::default(), textured()),
        ("no alpha", load(0, false)?, textured()),
        ("opaque", load(255, true)?, textured()),
        ("no cutout", load(128, true)?, textured()),
        ("colours", load(0, true)?, GlbOptions::default()),
        (
            "sampled",
            load(0, true)?,
            GlbOptions::default().with_colour_samples(),
        ),
    ] {
        let (glb, _) = export(&source, &loader, &options)?;
        let slot = material(&glb, "decal")?;
        assert_eq!(slot.alpha_mode(), AlphaMode::Blend, "{case}");
        let alpha = slot.pbr_metallic_roughness().base_color_factor()[3];
        assert_eq!(alpha.to_bits(), 0, "rectangular decal in {case}");
    }
    Ok(())
}

fn decal_loader(samples: [u8; 4]) -> Result<Stub, Box<dyn std::error::Error>> {
    use p4kx_gltf::LoadedTexture;
    use p4kx_texture::RgbaImage;

    let pixels = samples.into_iter().flat_map(|alpha| [21, 22, 23, alpha]);
    let map = LoadedTexture::new(RgbaImage::new(2, 2, pixels.collect())?, true);
    Ok(Stub::default().with("mark_diff.dds", &map))
}

#[test]
fn continuous_illum_decal_requires_coverage_and_retains_every_sample() -> TestResult {
    use crate::textures::support;

    let source = [
        plain("unused"),
        lettering().alpha_test(0.0),
        lettering().attribute("Name", "cut"),
    ];
    let loader = decal_loader([0, 23, 193, 255])?;
    let (glb, _) = export(&source, &loader, &textured())?;
    for (name, expected) in [("decal", [0, 23, 193, 255]), ("cut", [0, 0, 193, 255])] {
        let slot = material(&glb, name)?;
        assert_eq!(slot.alpha_mode(), AlphaMode::Blend, "{name}");
        assert_eq!(slot.alpha_cutoff(), None, "{name}");
        let pbr = slot.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_factor()[3].to_bits(), 0.25_f32.to_bits());
        let image = support::image_of(&glb, pbr.base_color_texture().map(|info| info.texture()))?;
        for (texel, alpha) in image.rgba.as_chunks::<4>().0.iter().zip(expected) {
            assert_eq!(texel[3], alpha, "{name}");
        }
    }
    for (loader, options) in [
        (Stub::default(), textured()),
        (decal_loader([255; 4])?, textured()),
        (loader, GlbOptions::default().with_colour_samples()),
    ] {
        let (glb, _) = export(&source, &loader, &options)?;
        let pbr = material(&glb, "decal")?.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_factor()[3].to_bits(), 0, "missing coverage");
    }
    Ok(())
}

#[test]
fn masked_illum_decals_test_a_shared_image_against_each_cutoff() -> TestResult {
    let stripe = decal().attribute("Name", "stripe").alpha_test(0.6);
    let source = [plain("unused"), decal(), stripe];
    let loader = decal_loader([255, 102, 153, 255])?;
    let (glb, _) = export(&source, &loader, &textured())?;
    for (name, cutoff, visible) in [("decal", 0.4, false), ("stripe", 0.6, true)] {
        let slot = material(&glb, name)?;
        assert_eq!(slot.alpha_mode(), AlphaMode::Mask, "{name}");
        assert_eq!(slot.alpha_cutoff(), Some(cutoff), "{name}");
        let pbr = slot.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_factor()[3] > 0.0, visible, "{name}");
    }
    assert_eq!(glb.document.images().len(), 1, "shared diffuse map");
    Ok(())
}

#[test]
fn masked_illum_opacity_blends_surviving_texels_per_cutoff() -> TestResult {
    use crate::textures::support;

    let stripe = lettering().attribute("Name", "stripe").alpha_test(0.6);
    let source = [plain("unused"), lettering(), stripe];
    let loader = decal_loader([101, 102, 153, 255])?;
    let (glb, _) = export(&source, &loader, &textured())?;
    for (name, expected) in [("decal", [0, 102, 153, 255]), ("stripe", [0, 0, 153, 255])] {
        let slot = material(&glb, name)?;
        assert_eq!(slot.alpha_mode(), AlphaMode::Blend, "{name}");
        assert_eq!(slot.alpha_cutoff(), None, "{name}");
        let pbr = slot.pbr_metallic_roughness();
        assert_eq!(
            pbr.base_color_factor()[3].to_bits(),
            0.25_f32.to_bits(),
            "{name}"
        );
        let image = support::image_of(&glb, pbr.base_color_texture().map(|info| info.texture()))?;
        assert_eq!((image.width, image.height), (2, 2), "{name}");
        let pixels = image.rgba.as_chunks::<4>().0;
        for (&texel, alpha) in pixels.iter().zip(expected) {
            assert_eq!(texel, [21, 22, 23, alpha], "{name}");
        }
    }
    Ok(())
}
