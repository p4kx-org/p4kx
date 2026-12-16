// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the tint of a wear tile over paint with a shared reflectance image.

use super::{PAINT, colour, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_specular::{DIFFUSE, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};
use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart, ViewportTile, ViewportTiles};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;
use p4kx_texture::DdsTransfer;

const SPECULAR: &str = "objects/test/panel_spec.dds";
const FLAGS: &str = "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%USE_SPECULAR_MAPS%USE_DETAIL_MAPS";

fn status(binding: &str, weight: &str, reflection: &str, stencil: Option<&str>) -> MaterialStatus {
    let mut panel = shared_tile_panel(binding, weight).string_gen_mask(FLAGS);
    if let Some(tint) = stencil {
        panel = panel
            .string_gen_mask(&format!("{FLAGS}%STENCIL_MAP"))
            .texture("TexSlot7", "objects/test/pattern_mask.dds")
            .public_param("StencilTintOverride", "1")
            .public_param("StencilDiffuseColor", "1,1,1")
            .public_param("StencilDiffuseColor2", tint)
            .public_param("StencilDiffuseColor3", "1,1,1");
    }
    with_reflection(panel, reflection)
}

fn with_reflection(panel: TestMtlMaterial, reflection: &str) -> MaterialStatus {
    let coat = |name, base, spec| {
        dielectric_layer(name)
            .texture("TexSlot1", base)
            .texture("TexSlot2", "objects/test/coat_ddna.dds")
            .texture("TexSlot3", "objects/test/coat_displ.dds")
            .texture("TexSlot6", spec)
    };
    let paint = coat("base", SPECULAR, SPECULAR);
    let wear = coat("weathering", DIFFUSE, reflection).diffuse([0.75, 0.5, 0.25]);
    panel_status(panel, &paint, &wear)
}

#[test]
fn the_wear_image_modulates_only_its_tinted_share_of_the_paint() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let tile = layer_textures::uniform([0, 0, 255, 255])?;
    let reflection = layer_textures::uniform([0, 0, 0, 255])?;
    for stencil in [None, Some("1,1,1")] {
        let status = status("0", "0.5", SPECULAR, stencil);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("paint")?;
        assert!(p4kx_gltf::preview_needs_sample(&paint), "tinted wear");
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let options = GlbOptions::default().with_colour_samples();
        let loader = Stub::default()
            .sized()
            .with(DIFFUSE, &tile)
            .with(SPECULAR, &reflection);
        let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
        let value = colour(&sampled, NAME)?;
        for (actual, expected) in value.into_iter().zip([0.125, 0.25, 0.5]) {
            assert!((actual - expected).abs() < 0.005, "{value:?}");
        }
        let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
        let pixel = layer_textures::base_of(&textured, NAME)?.pixel(0, 0);
        let baked = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("paint")?;
        assert_eq!(
            baked.image.pixels().first_chunk::<4>(),
            pixel.as_ref(),
            "preview and texture export"
        );
    }
    Ok(())
}

#[test]
fn solid_paint_under_a_pattern_requires_neutral_stencil_tints() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let mut tiles = ViewportTiles::default();
    for (path, pixel) in [(DIFFUSE, [0, 0, 255, 255]), (SPECULAR, [0, 0, 0, 255])] {
        let tile = layer_textures::uniform(pixel)?;
        tiles.insert(
            path,
            ViewportTile::from_image(&tile.image, false, DdsTransfer::Linear)?,
        );
    }
    let options = GlbOptions::default().with_package_previews();
    for (tint, neutral) in [("1,1,1", true), ("1,0,0", false)] {
        let status = status("0", "0.5", SPECULAR, Some(tint));
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new().with_viewport_tiles(&tiles);
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let (package, _) = scene_support::write(&scene, &options, &Stub::default())?;
        let material = support::material(&package, NAME)?;
        let extras = material.extras().as_ref().ok_or("missing material index")?;
        let mut data: serde_json::Value = serde_json::from_str(extras.get())?;
        let sample = data.pointer_mut("/p4kx_solid/colour");
        assert_eq!(sample.is_some(), neutral, "stencil tint {tint}");
        if let Some(rgb) = sample {
            let colour: [f32; 3] = serde_json::from_value(rgb.take())?;
            for (actual, expected) in colour.into_iter().zip([0.125, 0.25, 0.5]) {
                assert!((actual - expected).abs() < 0.005, "wear colour {colour:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn shared_reflection_retains_the_hue_with_and_without_macro_shading() -> TestResult {
    const AO: &str = "objects/test/shading_diff.dds";
    let model = scene_support::read_cube()?;
    let entry = TintEntry {
        tint: [0.01; 3],
        specular: [0.12, 0.02, 0.02],
        ..PAINT
    };
    let palette = TintPalette::new("finish", [entry; 3], [1.0; 3]);
    let tile = layer_textures::uniform([0, 255, 255, 255])?;
    let parent = shared_tile_panel("0", "0").string_gen_mask(FLAGS);
    let shaded = parent
        .clone()
        .string_gen_mask(&format!("{FLAGS}%MACRO_AO_MAP"))
        .texture("TexSlot1", AO);
    for (panel, expected) in [(parent, entry.specular), (shaded, [0.0, 0.02, 0.02])] {
        let status = with_reflection(panel, SPECULAR);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default()
            .sized()
            .with(AO, &tile)
            .with("objects/test/coat_ddna.dds", &tile);
        let options = GlbOptions::default().with_colour_samples();
        let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
        let value = colour(&sampled, NAME)?;
        assert!(scene_support::close(value, expected), "{value:?}");
        let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
        let slot = support::material(&textured, NAME)?;
        let pbr = slot.pbr_metallic_roughness();
        assert_eq!(
            colour(&textured, NAME)?,
            entry.specular,
            "reflection factor"
        );
        assert_eq!(pbr.metallic_factor(), 1.0, "metallic paint");
    }
    Ok(())
}

#[test]
fn unresolved_or_independent_finishes_keep_their_palette_colour() -> TestResult {
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    for status in [
        status("2", "0.5", SPECULAR, None),
        status("0", "bad", SPECULAR, None),
        status("0", "0", SPECULAR, None),
        status("0", "0.5", SPECULAR, Some("1,0,0")),
        status("0", "0.5", "objects/test/other_spec.dds", None),
    ] {
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("palette")?;
        assert!(
            !p4kx_gltf::preview_needs_sample(&paint),
            "independent colour inputs"
        );
    }
    Ok(())
}
