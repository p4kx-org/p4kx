// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks palette interactions between tiled hull paint and weathering.

use super::{PAINT, check_diffuse_read, colour, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_specular::{DIFFUSE, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::Stub;
use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;

const NORMAL: &str = "%MACRO_NORMAL_MAP%USE_DAMAGE_MAP%WEAR_LAYER";
const PARALLAX: &str = "%PARALLAX_OCCLUSION_MAPPING%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER";
const OTHER: &str = "objects/test/wear_diff.dds";

fn tile(image: &str) -> TestMtlMaterial {
    dielectric_layer("panel")
        .texture("TexSlot1", image)
        .texture("TexSlot2", "objects/test/coat_ddna.dds")
        .texture("TexSlot7", "objects/test/paint_detail.dds")
        .texture("TexSlot8", "objects/test/dust_blend.dds")
}

fn layered(slot: &str, image: &str) -> MaterialStatus {
    let parent = shared_tile_panel(slot, "0.1")
        .string_gen_mask(NORMAL)
        .texture("TexSlot3", "objects/test/macro_ddna.dds");
    panel_status(parent, &tile(DIFFUSE), &tile(image))
}

fn inactive(slot: &str, weight: &str) -> MaterialStatus {
    let parent = shared_tile_panel(slot, weight).string_gen_mask(PARALLAX);
    let wear = dielectric_layer("weathering")
        .texture("TexSlot1", OTHER)
        .texture("TexSlot2", "objects/test/wear_ddna.dds")
        .texture("TexSlot8", "objects/test/rust_blend.dds");
    panel_status(parent, &tile(DIFFUSE), &wear)
}

fn palette() -> TintPalette {
    let dark = TintEntry {
        tint: [0.02; 3],
        ..PAINT
    };
    TintPalette::new("paint", [PAINT, PAINT, dark], [1.0; 3])
}

#[test]
fn identical_active_colours_or_zero_wear_need_one_diffuse_image() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = palette();
    let red = layer_textures::uniform([255, 0, 0, 255])?;
    for status in [layered("1", DIFFUSE), inactive("3", "0")] {
        let base = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(base).ok_or("paint")?;
        assert!(p4kx_gltf::preview_needs_sample(&paint));
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(DIFFUSE, &red);
        let (glb, _) = scene_support::write(
            &scene,
            &GlbOptions::default().with_colour_samples(),
            &loader,
        )?;
        check_diffuse_read(&loader);
        let [red, green, blue] = colour(&glb, NAME)?;
        assert!((red - PAINT.tint[0]).abs() < 0.005);
        assert_eq!([green, blue], [0.0; 2]);
    }
    Ok(())
}

#[test]
fn active_conflicting_bindings_and_malformed_weights_are_not_flattened() -> TestResult {
    for status in [
        layered("2", DIFFUSE),
        layered("1", OTHER),
        inactive("3", "0.1"),
        inactive("3", "invalid"),
        inactive("0", "0"),
    ] {
        let base = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette().apply(base).ok_or("paint")?;
        assert!(!p4kx_gltf::preview_needs_sample(&paint));
    }
    Ok(())
}
