// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks colour multipliers and exclusion of ambiguous image bindings.

use p4kx_gltf::{GlbOptions, LoadedTexture, PreviewLighting, preview_lighting};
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
        coated_paint().alpha_test(0.5),
        coated_paint().texture("TexSlot1", "another_diff.tif"),
        metal_pair(DIFFUSE).texture("TexSlot10", "other_spec.tif"),
        metal_pair(DIFFUSE).texture("TexSlot4", "other_spec.tif"),
        metal_pair(DIFFUSE).opacity(0.5),
        metal_finish("objects/test/other_diff.dds"),
        metal_finish(DIFFUSE).texture("TexSlot9", DIFFUSE),
        metal_finish(DIFFUSE).texture("TexSlot10", SPECULAR),
        metal_finish(DIFFUSE).alpha_test(0.5),
        metal_finish(DIFFUSE).opacity(0.5),
        metal_finish(DIFFUSE).specular([0.3; 3]),
        metal_finish(DIFFUSE).specular([0.75, 0.62, 0.50]),
        metal_finish(DIFFUSE).string_gen_mask("%NORMAL_MAP%BLENDLAYER%STENCIL_MAP"),
        metal_pair(DIFFUSE)
            .texture("TexSlot12", "first_mix.tif")
            .texture("TexSlot12", "second_mix.tif"),
        metal_pair("objects/test/other_diff.dds"),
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

fn coated_paint() -> TestMtlMaterial {
    illum()
        .surface_type("metal_dense")
        .diffuse([0.061; 3])
        .specular([0.591, 0.275, 0.051])
        .string_gen_mask("%NORMAL_MAP%USE_DAMAGE_MAP%VERTCOLORS")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/paint_ddna.dds")
}

fn metal_pair(second: &str) -> TestMtlMaterial {
    panel(DIFFUSE)
        .surface_type("metal_dense")
        .diffuse([0.016; 3])
        .specular([0.28, 0.25, 0.23])
        .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%BLENDLAYER%USE_DAMAGE_MAP%VERTCOLORS")
        .texture("TexSlot9", second)
        .texture("TexSlot10", SPECULAR)
}

#[test]
fn shared_metal_keeps_the_reflected_colour_without_a_diffuse_image() -> TestResult {
    let grey = [128, 128, 128, 255];
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &layer_textures::uniform(grey)?);
    let name = "metal";
    let bright = [0.28, 0.25, 0.23];
    let dark = [0.045, 0.04, 0.037];
    for (panel, [red, green, blue]) in [
        (metal_pair(DIFFUSE), bright),
        (metal_pair(DIFFUSE).specular(dark), dark),
        (
            metal_pair("other_diff.tif").texture("TexSlot12", "mix.tif"),
            bright,
        ),
    ] {
        let slots = [layer_textures::unused(), panel.attribute("Name", name)];
        let (glb, summary) = layer_textures::export(&slots, Vec::new(), &loader)?;
        assert!(
            summary.texture_fallbacks.is_empty(),
            "the diffuse map is unused"
        );
        let pbr = support::material(&glb, name)?.pbr_metallic_roughness();
        assert_eq!(layer_textures::base_of(&glb, name)?.pixel(0, 0), Some(grey));
        assert_eq!(
            pbr.base_color_factor().map(f32::to_bits),
            [red, green, blue, 1.0_f32].map(f32::to_bits)
        );
        assert_eq!(pbr.metallic_factor().to_bits(), 1.0_f32.to_bits());
        assert!(
            pbr.metallic_roughness_texture().is_none(),
            "metalness is constant"
        );
    }
    Ok(())
}

#[test]
fn shared_metal_separates_ambiguous_and_dielectric_bindings() -> TestResult {
    let black = [0, 0, 0, 255];
    let grey = [128, 128, 128, 255];
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform(black)?)
        .with(SPECULAR, &layer_textures::uniform(grey)?);
    for other in [
        metal_pair(DIFFUSE).surface_type("cloth"),
        metal_pair("other_diff.tif")
            .texture("TexSlot12", "mix.tif")
            .specular([0.045, 0.04, 0.037]),
        metal_pair(DIFFUSE).texture("TexSlot10", "other_spec.tif"),
        metal_pair(DIFFUSE).texture("TexSlot4", "other_spec.tif"),
        metal_pair(DIFFUSE).texture("TexSlot9", DIFFUSE),
        metal_pair(DIFFUSE)
            .texture("TexSlot12", "one.tif")
            .texture("TexSlot12", "two.tif"),
    ] {
        let slots = [
            layer_textures::unused(),
            metal_pair(DIFFUSE).attribute("Name", "metal"),
            other.attribute("Name", "other"),
        ];
        let (glb, _) = layer_textures::export(&slots, Vec::new(), &loader)?;
        assert_eq!(
            layer_textures::base_of(&glb, "metal")?.pixel(0, 0),
            Some(grey)
        );
        assert_eq!(
            layer_textures::base_of(&glb, "other")?.pixel(0, 0),
            Some(black)
        );
        let packed = support::packed_image(&glb, &support::material(&glb, "other")?)?;
        assert_eq!(packed.pixel(0, 0), Some([255, 255, 0, 255]));
    }
    Ok(())
}

#[test]
fn coloured_reflections_follow_the_previews_choice_of_image() -> TestResult {
    let mixed = metal_pair("objects/test/paint_diff.dds")
        .texture("TexSlot12", "objects/test/paint_mix.dds");
    let pair = metal_pair(DIFFUSE);
    let muted = pair
        .clone()
        .diffuse([0.13; 3])
        .specular([0.05, 0.042, 0.041]);
    for (paint, image, expected) in [
        (coated_paint(), DIFFUSE, [0.061, 0.0, 0.0]),
        (muted, DIFFUSE, [0.13, 0.0, 0.0]),
        (pair, SPECULAR, [0.0, 0.0625, 0.0575]),
        (mixed, SPECULAR, [0.0, 0.0625, 0.0575]),
    ] {
        let model = unlayered(paint)?;
        let loader = maps(SPECULAR)?;
        let options = GlbOptions::default();
        let original = colours(&model, &options, &loader)?;
        let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
        assert_eq!(loader.calls(), [(image.to_owned(), 8)]);
        check_sample(&original, &sampled, expected)?;
        let missing = colours(&model, &options.with_colour_samples(), &Stub::default())?;
        assert_eq!(
            scene_support::base_colours(&missing),
            scene_support::base_colours(&original)
        );
    }
    Ok(())
}

fn metal_finish(second: &str) -> TestMtlMaterial {
    let normal = "objects/test/panel_ddna.dds";
    illum()
        .surface_type("metal_dense")
        .diffuse([0.0; 3])
        .specular([0.55; 3])
        .string_gen_mask("%NORMAL_MAP%BLENDLAYER%USE_DAMAGE_MAP%VERTCOLORS")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", normal)
        .texture("TexSlot3", normal)
        .texture("TexSlot9", second)
        .texture("TexSlot12", "objects/test/panel_blnd.dds")
}

#[test]
fn shared_metal_images_drive_preview_lighting() -> TestResult {
    for (panel, expected) in [
        (metal_finish(DIFFUSE), PreviewLighting::Metal),
        (metal_pair(DIFFUSE), PreviewLighting::Metal),
        (
            metal_pair(DIFFUSE).surface_type("cloth"),
            PreviewLighting::Diffuse,
        ),
        (
            metal_pair(DIFFUSE).texture("TexSlot10", "other_spec.tif"),
            PreviewLighting::Diffuse,
        ),
        (metal_pair(DIFFUSE).opacity(0.5), PreviewLighting::Diffuse),
    ] {
        let surface = layer_textures::status(&[panel], Vec::new());
        let paint = surface
            .library()
            .and_then(|lib| lib.material(0))
            .ok_or("surface")?;
        assert_eq!(preview_lighting(paint), expected, "{}", paint.name);
    }
    Ok(())
}

#[test]
fn black_illum_blends_keep_constant_partial_reflectance_without_modulating_it() -> TestResult {
    let normal = "objects/test/panel_ddna.dds";
    let loader = maps(SPECULAR)?.with(normal, &layer_textures::uniform([128, 128, 255, 64])?);
    for (reflection, share, lighting) in [
        (0.185, 0.1, PreviewLighting::Diffuse),
        (0.43, 0.8, PreviewLighting::Metal),
    ] {
        let model = unlayered(metal_finish(DIFFUSE).specular([reflection; 3]))?;
        let paint = model
            .materials
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("panel")?;
        let expected = [reflection * share; 3];
        for mapped in [true, false] {
            let (rgb, path) = p4kx_gltf::preview_base(paint, mapped);
            assert!(scene_support::close(rgb, expected), "{mapped} {rgb:?}");
            assert!(path.is_none());
        }
        assert_eq!(preview_lighting(paint), lighting);
        assert!(p4kx_gltf::diffuse_texture_path(paint).is_none());
        for options in [
            GlbOptions::default(),
            GlbOptions::default().with_colour_samples(),
            GlbOptions::default().with_package_previews(),
            support::textured(),
        ] {
            let mut output = Vec::new();
            p4kx_gltf::write_glb_with(&model, &options, &loader, &mut output)?;
            let glb = p4kx_testkit::check_glb(&output)?;
            let surface = support::material(&glb, crate::layer_specular::NAME)?;
            let pbr = surface.pbr_metallic_roughness();
            let [r, g, b, _] = pbr.base_color_factor();
            assert!(scene_support::close([r, g, b], expected), "{r} {g} {b}");
            assert!((pbr.metallic_factor() - share).abs() < 1e-6);
            assert!(pbr.base_color_texture().is_none());
            if options.materials == p4kx_gltf::MaterialMode::Textures {
                assert!(surface.normal_texture().is_some());
                assert!(pbr.metallic_roughness_texture().is_some());
            }
        }
        assert!(loader.calls().iter().all(|(path, _)| path == normal));
    }
    Ok(())
}

#[test]
fn rigged_partial_reflection_uses_no_diffuse_value() -> TestResult {
    let model = unlayered(metal_finish(DIFFUSE).specular([0.185; 3]))?;
    let pieces = [p4kx_gltf::RigPiece::new("panel", &model, &model.materials)];
    let (_, emission) = p4kx_gltf::write_rigged_glb_animated_observed(
        &[],
        &pieces,
        &[],
        &support::textured(),
        &maps(SPECULAR)?,
        &mut Vec::new(),
    )?;
    let piece = emission.parts().first().ok_or("panel")?;
    assert!(piece.material_slots().any(|slot| slot == 1));
    assert!(!piece.material_uses_diffuse(1));
    assert!(piece.material_uses_diffuse(2));
    Ok(())
}

#[test]
fn partial_reflection_requires_an_unambiguous_opaque_black_metal_blend() -> TestResult {
    let other = "objects/test/different_diff.dds";
    for paint in [
        metal_finish(DIFFUSE).surface_type("cloth"),
        metal_finish(DIFFUSE).opacity(0.5),
        metal_finish(DIFFUSE).alpha_test(0.5),
        metal_finish(DIFFUSE).texture("TexSlot4", SPECULAR),
        metal_finish(DIFFUSE).string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%BLENDLAYER"),
        metal_finish(other),
    ] {
        let status = layer_textures::status(&[paint.specular([0.185; 3])], Vec::new());
        let material = status
            .library()
            .and_then(|lib| lib.material(0))
            .ok_or("paint")?;
        assert_eq!(
            p4kx_gltf::preview_base(material, true),
            ([0.0; 3], Some(DIFFUSE.to_owned()))
        );
    }
    Ok(())
}

#[test]
fn metal_finishes_sample_the_common_diffuse_tile_once() -> TestResult {
    let model = unlayered(metal_finish(DIFFUSE))?;
    let loader = maps(SPECULAR)?;
    let options = GlbOptions::default();
    let original = colours(&model, &options, &loader)?;
    let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
    assert_eq!(loader.calls(), [(DIFFUSE.to_owned(), 8)]);
    check_sample(&original, &sampled, [0.55, 0.0, 0.0])?;
    let missing = colours(&model, &options.with_colour_samples(), &Stub::default())?;
    assert_eq!(
        scene_support::base_colours(&missing),
        scene_support::base_colours(&original)
    );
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

fn masked_paint() -> TestMtlMaterial {
    panel(DIFFUSE)
        .diffuse([0.6, 0.2, 0.1])
        .specular([0.04; 3])
        .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP")
        .texture("TexSlot2", "objects/test/paint_ddna.dds")
        .alpha_test(0.5)
}

fn shared_paint(second: &str) -> TestMtlMaterial {
    masked_paint()
        .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%BLENDLAYER")
        .texture("TexSlot9", second)
        .texture("TexSlot10", SPECULAR)
}

#[test]
fn masked_paints_apply_the_tint_to_rgb_and_covered_texels() -> TestResult {
    let blue = layer_textures::uniform([0, 0, 255, 255])?;
    let rgb = LoadedTexture::new(blue.image, false);
    let red = [255, 0, 0, 255];
    let clear = [0, 255, 0, 0];
    let mask = layer_textures::image([red, clear, clear, red])?
        .with_dds_alpha(p4kx_texture::DdsAlphaAssociation::Straight, true);
    for paint in [masked_paint(), shared_paint(DIFFUSE)] {
        let model = unlayered(paint)?;
        let options = GlbOptions::default();
        for (image, expected) in [(&rgb, [0.0, 0.0, 0.1]), (&mask, [0.6, 0.0, 0.0])] {
            let loader = Stub::default().sized().with(DIFFUSE, image);
            let original = colours(&model, &options, &loader)?;
            let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
            assert_eq!(
                loader.calls(),
                [(DIFFUSE.to_owned(), p4kx_gltf::CUTOUT_MIP)]
            );
            check_sample(&original, &sampled, expected)?;
        }
    }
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
        shared_paint("objects/test/other_diff.dds"),
        masked_paint().specular([0.8; 3]),
        masked_paint().texture("TexSlot1", DIFFUSE),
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
