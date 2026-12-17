// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks plain and sampled colours for shared iridescent paint.

use super::{
    DIFFUSE, NAME, OTHER, REFLECTIVE, colour, panel_status, shaded_stencil, tile, top_coat,
};
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};
use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{TintEntry, TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;

pub(super) fn panel(base: &str, second: &str) -> TestMtlMaterial {
    top_coat("Secondary", "0", "2")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER%STENCIL_MAP%IRIDESCENCE")
        .texture("TexSlot7", "objects/test/finish_diff.dds")
        .public_param("StencilDiffuseColor", base)
        .public_param("StencilDiffuseColor2", second)
        .public_param("StencilDiffuseColor3", base)
}

#[test]
fn plain_panels_preserve_the_single_reflected_colour() -> TestResult {
    const WHITE: &str = "1,1,1";
    const GREY: &str = "0.205,0.205,0.205";
    const GOLD: TintEntry = TintEntry {
        tint: [0.0; 3],
        specular: [0.082, 0.058, 0.025],
        ..REFLECTIVE
    };
    let model = scene_support::read_cube()?;
    for (parent, paint, reflected) in [
        (panel(WHITE, WHITE), REFLECTIVE, true),
        (panel(GREY, GREY), GOLD, true),
        (shaded_stencil(), REFLECTIVE, true),
        (super::super::mixed::parallax_stencil(), REFLECTIVE, true),
        (panel(GREY, GREY), REFLECTIVE, false),
        (panel(WHITE, GREY), GOLD, false),
        (panel(WHITE, "1,0,0"), REFLECTIVE, false),
        (
            panel(WHITE, WHITE).texture("TexSlot7", "other_diff.tif"),
            REFLECTIVE,
            false,
        ),
        (panel(WHITE, WHITE).opacity(0.5), REFLECTIVE, false),
    ] {
        let palette = TintPalette::new("paint", [paint; 3], [1.0; 3]);
        let status = panel_status(parent, &tile(DIFFUSE), &tile(OTHER));
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let options = GlbOptions::default();
        let loader = Stub::default();
        let (glb, _) = scene_support::write(&scene, &options, &loader)?;
        let base = colour(&glb, NAME)?;
        assert_eq!(
            scene_support::close(base, paint.specular),
            reflected,
            "{base:?}"
        );
        if reflected {
            let pbr = support::material(&glb, NAME)?.pbr_metallic_roughness();
            assert_eq!(pbr.metallic_factor().to_bits(), 1.0_f32.to_bits());
            let (sampled, _) =
                scene_support::write(&scene, &options.with_colour_samples(), &loader)?;
            assert!(scene_support::close(colour(&sampled, NAME)?, base));
        }
    }
    Ok(())
}
