// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks colour sampling on bare and polished metal.

use p4kx_gltf::GlbOptions;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{COLOURED, CYAN, DIFFUSE, NAME, colours};
use crate::layer_specular::{cube_materials, parent};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

#[test]
fn bare_metal_with_only_a_reflection_tile_can_supply_its_own_colour() -> TestResult {
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", COLOURED);
    let mut model = scene_support::read_cube()?;
    model.materials = layer_textures::status(
        &cube_materials(parent("HardSurface", "")),
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    let loader = Stub::default()
        .sized()
        .with(COLOURED, &layer_textures::uniform(CYAN)?);
    let options = GlbOptions::default().with_colour_samples();
    let glb = colours(&model, &options, &loader)?;
    let pbr = support::material(&glb, NAME)?.pbr_metallic_roughness();
    assert_eq!(pbr.base_color_factor(), [0.0, 1.0, 1.0, 1.0]);
    Ok(())
}

const SHADING: &str = "objects/test/shading_diff.dds";

fn polished_base() -> TestMtlMaterial {
    TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([0.9, 0.8, 0.7])
        .texture("TexSlot2", "objects/test/panel_ddna.tif")
        .texture("TexSlot6", COLOURED)
}

fn polished_tile() -> TestMtlMaterial {
    polished_base().texture("TexSlot8", "objects/test/panel_blend.tif")
}

fn shaded_panel(flags: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask(&format!("%VERTCOLORS%USE_DAMAGE_MAP%MACRO_AO_MAP{flags}"))
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", "0"),
        ])
        .texture("TexSlot1", SHADING)
}

fn check_reflection(
    base: TestMtlMaterial,
    finish: &TestMtlMaterial,
    expected: Option<[f32; 2]>,
) -> TestResult {
    let mut model = scene_support::read_cube()?;
    let image = layer_textures::uniform(CYAN)?;
    model.materials = layer_textures::status(
        &cube_materials(base),
        vec![("layers/primary", TestMtl::single(finish).cryxml())],
    );
    let shade = layer_textures::uniform([255, 0, 255, 255])?;
    let loader = Stub::default()
        .sized()
        .with(COLOURED, &image)
        .with(SHADING, &shade);
    let glb = colours(
        &model,
        &GlbOptions::default().with_colour_samples(),
        &loader,
    )?;
    let pbr = support::material(&glb, NAME)?.pbr_metallic_roughness();
    if let Some([g, b]) = expected {
        let paint = model
            .materials
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("metal")?;
        assert!(
            p4kx_gltf::preview_needs_sample(paint),
            "the reflection supplies the visible colour"
        );
        let calls = loader.calls();
        assert_eq!(calls.len(), 2, "one reflection and one shading image");
        for map in [COLOURED, SHADING] {
            assert!(calls.contains(&(map.to_owned(), 8)), "missing {map}");
        }
        let [red, green, blue, _] = pbr.base_color_factor();
        assert!(
            red == 0.0 && (green - g).abs() < 0.005 && (blue - b).abs() < 0.005,
            "tinted reflection {red} {green} {blue}"
        );
    } else {
        assert!(loader.calls().is_empty(), "ambiguous reflection");
    }
    Ok(())
}

#[test]
fn polished_metal_samples_the_tinted_reflection_under_macro_shading() -> TestResult {
    let base =
        || shaded_panel("%MACRO_NORMAL_MAP").texture("TexSlot3", "objects/test/shading_ddna.tif");
    check_reflection(base(), &polished_tile(), Some([0.0, 0.7]))?;
    check_reflection(
        base(),
        &polished_tile().texture("TexSlot6", "extra_spec.dds"),
        None,
    )?;
    check_reflection(base(), &polished_tile().texture("TexSlot1", DIFFUSE), None)
}

#[test]
fn opaque_detail_metal_samples_its_only_colour_image() -> TestResult {
    let base = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%USE_DETAIL_MAPS")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", "0"),
        ]);
    let tint = p4kx_model::srgb8_to_linear(160);
    let finish = polished_base()
        .specular([tint; 3])
        .texture("TexSlot8", "objects/test/grime_a.dds");
    check_reflection(base.clone().opacity(0.5), &finish, None)?;
    check_reflection(base.clone().texture("TexSlot1", SHADING), &finish, None)?;
    check_reflection(
        base.clone(),
        &finish.clone().texture("TexSlot6", "extra_spec.dds"),
        None,
    )?;
    let mut model = scene_support::read_cube()?;
    model.materials = layer_textures::status(
        &cube_materials(base),
        vec![("layers/primary", TestMtl::single(&finish).cryxml())],
    );
    let loader = Stub::default()
        .sized()
        .with(COLOURED, &layer_textures::uniform(CYAN)?);
    let options = GlbOptions::default();
    let original = colours(&model, &options, &loader)?;
    let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
    let paint = model
        .materials
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("metal")?;
    assert!(p4kx_gltf::preview_needs_sample(paint));
    assert_eq!(loader.calls(), [(COLOURED.to_owned(), 8)]);
    super::check_sample(&original, &sampled, [0.0, tint, tint])
}

#[test]
fn polished_metal_ignores_only_explicitly_inactive_wear() -> TestResult {
    let finish = polished_base()
        .specular([0.35; 3])
        .texture("TexSlot8", "objects/test/grime_a.dds");
    check_reflection(shaded_panel(""), &finish, None)?;
    for weight in ["0", "0.5", "invalid"] {
        let base = shaded_panel("%WEAR_LAYER")
            .public_param("WearBlendBase", weight)
            .layer_with(&[("Name", "Wear"), ("Path", "layers/primary.mtl")]);
        check_reflection(base, &finish, (weight == "0").then_some([0.0, 0.35]))?;
    }
    Ok(())
}
