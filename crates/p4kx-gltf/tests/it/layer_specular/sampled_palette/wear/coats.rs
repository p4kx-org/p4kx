// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the contribution of both colour tiles on shaded and displaced surfaces.

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;

use super::macro_paint::{MACRO, WORN, check_palette};
use super::{DIFFUSE, NAME, PAINT, colour, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

const HEIGHT: &str = "objects/test/panel_displ.dds";
const BLEND: &str = "objects/test/wear_blend.dds";
const NORMAL: &str = "objects/test/panel_ddna.dds";
const SPECULAR: &str = "objects/test/wear_spec.dds";

fn tile(diffuse: &str) -> TestMtlMaterial {
    dielectric_layer("tile")
        .texture("TexSlot1", diffuse)
        .texture("TexSlot2", NORMAL)
        .texture("TexSlot8", BLEND)
}

fn shaded(extra: &str) -> TestMtlMaterial {
    shared_tile_panel("2", "0.5")
        .string_gen_mask(&format!(
            "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%MACRO_AO_MAP%MACRO_NORMAL_MAP{extra}"
        ))
        .texture("TexSlot1", MACRO)
        .texture("TexSlot3", NORMAL)
}

fn palette() -> TintPalette {
    let second = TintEntry {
        tint: [0.125; 3],
        ..PAINT
    };
    TintPalette::new("paint", [PAINT, second, PAINT], [1.0; 3])
}

#[test]
fn the_macro_multiplies_the_weighted_colours_from_both_bindings() -> TestResult {
    for parent in [
        shaded("%USE_DETAIL_MAPS%IRIDESCENCE"),
        shaded("%PARALLAX_OCCLUSION_MAPPING%MACRO_HEIGHT_MAP").texture("TexSlot6", HEIGHT),
        shaded("%PARALLAX_OCCLUSION_MAPPING%MACRO_HEIGHT_MAP%IRIDESCENCE")
            .texture("TexSlot6", HEIGHT)
            .texture("TexSlot10", "objects/test/iridescence.dds"),
    ] {
        let status = panel_status(parent, &tile(DIFFUSE), &tile(WORN));
        check_palette(&status, &palette(), [0.125, 0.0, 0.0625], 3)?;
    }
    Ok(())
}

#[test]
fn missing_or_competing_shading_maps_leave_the_palette_intact() -> TestResult {
    for parent in [
        shaded("%PARALLAX_OCCLUSION_MAPPING%MACRO_HEIGHT_MAP"),
        shaded("%PARALLAX_OCCLUSION_MAPPING%MACRO_HEIGHT_MAP").texture("TexSlot6", SPECULAR),
        shaded("%IRIDESCENCE").texture("TexSlot3", NORMAL),
        shaded("%IRIDESCENCE").texture("TexSlot8", BLEND),
        shaded("%USE_DETAIL_MAPS%IRIDESCENCE").opacity(0.5),
    ] {
        let status = panel_status(parent, &tile(DIFFUSE), &tile(WORN));
        let base = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let painted = palette().apply(base).ok_or("palette")?;
        assert!(!p4kx_gltf::preview_needs_sample(&painted));
    }
    Ok(())
}

#[test]
fn the_common_local_tile_is_shaded_once_after_blending() -> TestResult {
    let parent = super::panels::macro_panel("0", "0", "0.5");
    let status = panel_status(parent, &tile(DIFFUSE), &tile(DIFFUSE));
    let surface = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let image = layer_textures::uniform([255, 255, 255, 255])?;
    let macro_image = layer_textures::uniform([255, 0, 0, 255])?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &image)
        .with("objects/test/shading_diff.dds", &macro_image);
    let sample = p4kx_gltf::layered_base_texture(surface, &loader, 0)
        .and_then(|tile| tile.mean_colour())
        .ok_or("sample")?;
    assert!((sample[0] - 0.375).abs() < 0.005);
    assert_eq!(sample[1..], [0.0; 2]);
    Ok(())
}

#[test]
fn the_shared_tile_of_translucent_paint_preserves_surface_opacity() -> TestResult {
    let model = scene_support::read_cube()?;
    let parent = shaded("%USE_DETAIL_MAPS%IRIDESCENCE").opacity(0.8);
    let coat = tile(DIFFUSE).texture("TexSlot7", "objects/test/coat_detail.dds");
    let status = panel_status(parent, &coat, &coat);
    let base = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let colours = palette();
    let paint = colours.apply(base).ok_or("palette")?;
    assert!(p4kx_gltf::preview_needs_sample(&paint));
    let part = ScenePart::new(&model, &status).with_palette(&colours);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let tile = layer_textures::uniform([255, 255, 0, 255])?;
    let shade = layer_textures::uniform([255, 0, 255, 255])?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &tile)
        .with(MACRO, &shade);
    let (baked, _) = scene_support::write(&scene, &support::textured(), &loader)?;
    let preview = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("preview")?;
    let pixel = layer_textures::base_of(&baked, NAME)?.pixel(0, 0);
    assert_eq!(preview.image.pixels().first_chunk::<4>(), pixel.as_ref());
    let options = GlbOptions::default().with_colour_samples();
    let (flat, _) = scene_support::write(&scene, &options, &loader)?;
    let [red, green, blue] = colour(&flat, NAME)?;
    assert!(
        (red - 0.1875).abs() < 0.005 && green == 0.0 && blue == 0.0,
        "{red} {green} {blue}"
    );
    for export in [&flat, &baked] {
        let material = support::material(export, NAME)?;
        assert_eq!(
            material.alpha_mode(),
            p4kx_testkit::gltf::material::AlphaMode::Blend
        );
        assert_eq!(
            material.pbr_metallic_roughness().base_color_factor()[3].to_bits(),
            0.8_f32.to_bits()
        );
    }
    Ok(())
}

fn displaced(height: &str, weight: &str) -> MaterialStatus {
    let parent = shared_tile_panel("1", weight).string_gen_mask(
        "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%PARALLAX_OCCLUSION_MAPPING%USE_SPECULAR_MAPS",
    );
    let primary = tile(DIFFUSE).diffuse([0.75; 3]).texture("TexSlot3", HEIGHT);
    let wear = tile(WORN)
        .diffuse([0.75; 3])
        .texture("TexSlot3", height)
        .texture("TexSlot6", SPECULAR);
    panel_status(parent, &primary, &wear)
}

#[test]
fn displaced_local_tiles_share_relief_but_keep_their_own_colour() -> TestResult {
    let model = scene_support::read_cube()?;
    let status = displaced(HEIGHT, "0.25");
    let surface = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    assert!(p4kx_gltf::preview_needs_sample(surface));
    let part = ScenePart::new(&model, &status);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let red = layer_textures::uniform([255, 0, 0, 255])?;
    let blue = layer_textures::uniform([0, 0, 255, 255])?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &red)
        .with(WORN, &blue)
        .with(SPECULAR, &blue);
    let (baked, _) = scene_support::write(&scene, &support::textured(), &loader)?;
    let pixel = layer_textures::base_of(&baked, NAME)?.pixel(0, 0);
    let preview = p4kx_gltf::layered_base_texture(surface, &loader, 0).ok_or("preview")?;
    assert_eq!(preview.image.pixels().first_chunk::<4>(), pixel.as_ref());
    let (flat, _) = scene_support::write(
        &scene,
        &GlbOptions::default().with_colour_samples(),
        &loader,
    )?;
    let [red, green, blue] = colour(&flat, NAME)?;
    assert!(
        (red - 0.5625).abs() < 0.005 && green == 0.0 && (blue - 0.1875).abs() < 0.005,
        "{red} {green} {blue}"
    );
    for other in [
        displaced("objects/test/other_displ.dds", "0.25"),
        displaced(HEIGHT, "nan"),
    ] {
        let material = other
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        assert!(!p4kx_gltf::preview_needs_sample(material));
    }
    Ok(())
}
