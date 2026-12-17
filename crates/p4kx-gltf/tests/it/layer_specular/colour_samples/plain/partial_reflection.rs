// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks fractional reflection, source attribution and ambiguous material bindings.

use p4kx_gltf::{GlbOptions, PreviewLighting, preview_lighting};

use super::{DIFFUSE, SPECULAR, maps, metal_finish, unlayered};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support;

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
