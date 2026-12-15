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

#[test]
fn polished_metal_samples_the_tinted_reflection_under_macro_shading() -> TestResult {
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([0.9, 0.8, 0.7])
        .texture("TexSlot2", "objects/test/panel_ddna.tif")
        .texture("TexSlot6", COLOURED)
        .texture("TexSlot8", "objects/test/panel_blend.tif");
    let base = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%MACRO_NORMAL_MAP%MACRO_AO_MAP")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", "0"),
        ])
        .texture("TexSlot1", "objects/test/shading_diff.tif")
        .texture("TexSlot3", "objects/test/shading_ddna.tif");
    let mut model = scene_support::read_cube()?;
    let image = layer_textures::uniform(CYAN)?;
    for (finish, sampled) in [
        (child.clone(), true),
        (child.clone().texture("TexSlot6", "extra_spec.dds"), false),
        (child.texture("TexSlot1", DIFFUSE), false),
    ] {
        model.materials = layer_textures::status(
            &cube_materials(base.clone()),
            vec![("layers/primary", TestMtl::single(&finish).cryxml())],
        );
        let loader = Stub::default().sized().with(COLOURED, &image);
        let glb = colours(
            &model,
            &GlbOptions::default().with_colour_samples(),
            &loader,
        )?;
        let pbr = support::material(&glb, NAME)?.pbr_metallic_roughness();
        if sampled {
            assert_eq!(loader.calls(), [(COLOURED.to_owned(), 8)]);
            let [red, green, blue, _] = pbr.base_color_factor();
            assert!(red == 0.0 && (green - 0.8).abs() < 0.005 && (blue - 0.7).abs() < 0.005);
        } else {
            assert!(loader.calls().is_empty(), "ambiguous reflection");
        }
    }
    Ok(())
}
