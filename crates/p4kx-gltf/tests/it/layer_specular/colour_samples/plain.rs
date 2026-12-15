// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks colour multipliers and exclusion of ambiguous image bindings.

use p4kx_gltf::GlbOptions;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{DIFFUSE, check_sample, colours, illum, maps, panel, unlayered};
use crate::layer_specular::SPECULAR;
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

#[test]
fn illum_pair_rejects_tints_transparency_and_ambiguous_maps() -> TestResult {
    let options = GlbOptions::default();
    for material in [
        illum()
            .texture("TexSlot1", DIFFUSE)
            .texture("TexSlot4", "ship_atlas_spec.tif"),
        panel("objects/test/layer_mask.dds"),
        panel(DIFFUSE).opacity(0.5),
        panel(DIFFUSE).diffuse([0.6, 0.2, 0.1]),
        panel(DIFFUSE).specular([0.7, 0.8, 0.9]),
        panel(DIFFUSE).string_gen_mask(""),
        illum().texture("TexSlot1", DIFFUSE),
        illum().texture("TexSlot4", SPECULAR),
    ] {
        let model = unlayered(material)?;
        let loader = maps(SPECULAR)?;
        let original = colours(&model, &options, &loader)?;
        let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
        assert!(
            loader.calls().is_empty(),
            "unexpected reads: {:?}",
            loader.calls()
        );
        assert_eq!(
            scene_support::base_colours(&sampled),
            scene_support::base_colours(&original)
        );
    }
    Ok(())
}

fn macro_paint() -> TestMtlMaterial {
    TestMtlMaterial::new("macro")
        .shader("HardSurface")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .string_gen_mask("%MACRO_AO_MAP%WEAR_LAYER")
        .texture("TexSlot1", DIFFUSE)
}

fn blended_panel() -> TestMtlMaterial {
    illum()
        .texture("TexSlot1", DIFFUSE)
        .diffuse([0.6, 0.2, 0.1])
        .specular([0.04; 3])
        .string_gen_mask("%SPECULAR_MAP%BLENDLAYER")
        .texture("TexSlot9", "objects/test/wear_diff.dds")
}

fn blend_paint() -> TestMtlMaterial {
    blended_panel().texture("TexSlot4", SPECULAR)
}

#[test]
fn opaque_blend_uses_primary_colour_with_a_diffuse_blend_image() -> TestResult {
    let paint = blended_panel()
        .texture("TexSlot4", "objects/test/blend_diff.dds")
        .texture("TexSlot12", "objects/test/dust_diff.dds");
    let model = unlayered(paint)?;
    let loader = maps(SPECULAR)?;
    let options = GlbOptions::default();
    let original = colours(&model, &options, &loader)?;
    let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
    assert_eq!(loader.calls(), [(DIFFUSE.to_owned(), 8)]);
    check_sample(&original, &sampled, [0.6, 0.0, 0.0])
}

#[test]
fn opaque_paints_apply_their_own_factor_to_a_shared_image_once() -> TestResult {
    let slots = [layer_textures::unused(), blend_paint(), macro_paint()];
    let model = support::model_with(TestMtl::multi(&slots).cryxml())?;
    let loader = maps(SPECULAR)?;
    let options = GlbOptions::default();
    let original = colours(&model, &options, &loader)?;
    let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
    assert_eq!(loader.calls(), [(DIFFUSE.to_owned(), 8)]);
    check_sample(&original, &sampled, [0.6, 0.0, 0.0])?;
    let paint = support::material(&sampled, "macro")?.pbr_metallic_roughness();
    assert_eq!(paint.base_color_factor(), [1.0, 0.0, 0.0, 1.0]);
    let missing = colours(&model, &options.with_colour_samples(), &Stub::default())?;
    assert_eq!(
        scene_support::base_colours(&missing),
        scene_support::base_colours(&original)
    );
    Ok(())
}

#[test]
fn opaque_paint_sampling_excludes_masks_and_competing_sources() -> TestResult {
    for paint in [
        macro_paint().alpha_test(0.5),
        macro_paint().string_gen_mask("%WEAR_LAYER"),
        macro_paint().texture("TexSlot2", "objects/test/coverage_mask.dds"),
        blended_panel(),
        blended_panel().texture("TexSlot4", "objects/test/blend_mask.dds"),
        blended_panel().texture("TexSlot4", "objects/test/blend_diff.dds"),
        blend_paint().alpha_test(0.5),
        blend_paint().specular([0.8; 3]),
        blend_paint().texture("TexSlot1", "objects/test/other_diff.dds"),
    ] {
        let model = unlayered(paint)?;
        let loader = maps(SPECULAR)?;
        colours(
            &model,
            &GlbOptions::default().with_colour_samples(),
            &loader,
        )?;
        assert!(
            loader.calls().is_empty(),
            "unexpected reads: {:?}",
            loader.calls()
        );
    }
    Ok(())
}
