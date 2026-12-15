// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks palette paint on opaque panels with a shared displacement map.

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;

use super::{
    DIFFUSE, NAME, PAINT, check_diffuse_read, colour, dielectric_layer, panel_status,
    shared_tile_panel,
};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::Stub;

const HEIGHT: &str = "objects/test/paint_displ.dds";
const FLAGS: &str = "%PARALLAX_OCCLUSION_MAPPING%USE_DAMAGE_MAP%WEAR_LAYER%USE_DETAIL_MAPS";

fn panel(diffuse: &str, height: &str) -> TestMtlMaterial {
    dielectric_layer("panel")
        .texture("TexSlot1", diffuse)
        .texture("TexSlot2", "objects/test/panel_ddna.dds")
        .texture("TexSlot3", height)
        .texture("TexSlot6", "objects/test/panel_spec.dds")
}

#[test]
fn displaced_paint_samples_only_the_primary_diffuse_with_inactive_wear() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let tile = panel(DIFFUSE, HEIGHT).texture("TexSlot8", "objects/test/panel_blend.dds");
    let image = layer_textures::uniform([0, 0, 255, 255])?;
    for (flags, binding, height, expected) in [
        (FLAGS, "1", HEIGHT, true),
        (FLAGS, "1", "Data/objects/test/PAINT_displ.tif", true),
        (&format!("{FLAGS}%VERTCOLORS"), "1", HEIGHT, true),
        (&format!("{FLAGS}%USE_SPECULAR_MAPS"), "1", HEIGHT, false),
        (FLAGS, "1", "objects/test/other_displ.dds", false),
        (FLAGS, "0", HEIGHT, false),
        (FLAGS, "2", HEIGHT, false),
        ("%VERTCOLORS%WEAR_LAYER", "1", HEIGHT, false),
    ] {
        let parent = shared_tile_panel(binding, "0").string_gen_mask(flags);
        let wear = panel("objects/test/wear_diff.dds", height);
        let status = panel_status(parent, &tile, &wear);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(DIFFUSE, &image);
        let options = GlbOptions::default().with_colour_samples();
        let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
        let result = colour(&sampled, NAME)?;
        if expected {
            check_diffuse_read(&loader);
            assert_eq!([result[0], result[1]], [0.0; 2]);
            assert!((result[2] - PAINT.tint[2]).abs() < 0.005);
        } else {
            assert_eq!(result, PAINT.tint);
            assert_eq!(loader.calls(), Vec::<(String, u32)>::new(), "{flags}");
        }
    }
    Ok(())
}
