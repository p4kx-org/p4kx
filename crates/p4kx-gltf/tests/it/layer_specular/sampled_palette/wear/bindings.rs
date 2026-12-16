// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks which image supplies the colour of a painted panel with paired texture slots.

use super::macro_paint::MACRO;
use super::{DIFFUSE, NAME, PAINT, colour, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::Stub;
use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{TintPalette, Transform};

const REFLECTION: &str = "objects/test/coat_spec.dds";

#[test]
fn the_palette_replaces_both_reflection_bindings_before_macro_shading() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("paint", [PAINT; 3], [1.0; 3]);
    let shade = layer_textures::uniform([255, 0, 0, 255])?;
    for (second, weight, expected) in [
        (REFLECTION, "0", true),
        (DIFFUSE, "0", false),
        (REFLECTION, "0.2", false),
    ] {
        let parent = shared_tile_panel("1", weight)
            .string_gen_mask(
                "%VERTCOLORS%MACRO_AO_MAP%USE_DAMAGE_MAP%WEAR_LAYER%PARALLAX_OCCLUSION_MAPPING",
            )
            .texture("TexSlot1", MACRO);
        let coat = dielectric_layer("base")
            .specular([1.0; 3])
            .texture("TexSlot2", "objects/test/tile_ddna.dds")
            .texture("TexSlot6", REFLECTION)
            .texture("TexSlot8", second);
        let status = panel_status(parent, &coat, &coat);
        let base = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(base).ok_or("palette")?;
        assert_eq!(p4kx_gltf::preview_needs_sample(&paint), expected);
        if !expected {
            continue;
        }
        let (factor, path) = p4kx_gltf::preview_base(&paint, true);
        assert_eq!(path.as_deref(), Some(MACRO));
        assert_eq!(factor, PAINT.tint);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(MACRO, &shade);
        let options = GlbOptions::default().with_colour_samples();
        let (glb, _) = scene_support::write(&scene, &options, &loader)?;
        let value = colour(&glb, NAME)?;
        assert!(scene_support::close(value, [0.25, 0.0, 0.0]));
        assert!(matches!(loader.calls().as_slice(), [(path,_)] if path==MACRO));
    }
    Ok(())
}
