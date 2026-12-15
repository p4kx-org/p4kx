// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks single-coat dielectric paint with auxiliary detail inputs.

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintPalette, Transform};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{PAINT, check_diffuse_read, colour};
use crate::layer_specular::{DIFFUSE, NAME, cube_materials, preview};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

const FLAGS: &str = "%VERTCOLORS%USE_DAMAGE_MAP%USE_DETAIL_MAPS";

fn panel() -> TestMtlMaterial {
    preview::painted_hull().string_gen_mask(FLAGS)
}

fn tile() -> TestMtlMaterial {
    TestMtlMaterial::new("base")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.03; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds")
        .texture("TexSlot7", "objects/test/weave_udm.dds")
        .texture("TexSlot8", "objects/test/grime.dds")
}

fn status(parent: TestMtlMaterial, layer: &TestMtlMaterial) -> MaterialStatus {
    layer_textures::status(
        &cube_materials(parent),
        vec![("layers/primary", TestMtl::single(layer).cryxml())],
    )
}

#[test]
fn single_paint_multiplies_only_the_active_image_by_its_palette() -> TestResult {
    let model = scene_support::read_cube()?;
    let status = status(panel(), &tile());
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let paint = palette.apply(material).ok_or("palette")?;
    assert!(!paint.reads_vertex_colours());
    assert!(p4kx_gltf::preview_needs_sample(&paint));
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([0, 255, 0, 255])?);
    let options = GlbOptions::default().with_colour_samples();
    let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
    check_diffuse_read(&loader);
    let [red, green, blue] = colour(&sampled, NAME)?;
    assert!((green - PAINT.tint[1]).abs() < 0.005);
    assert_eq!([red, blue], [0.0; 2]);
    let (missing, _) = scene_support::write(&scene, &options, &Stub::default())?;
    assert_eq!(colour(&missing, NAME)?, PAINT.tint);
    let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
    let pixel = layer_textures::base_of(&textured, NAME)?.pixel(0, 0);
    let baked = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("tile")?;
    assert_eq!(baked.image.pixels().first_chunk::<4>(), pixel.as_ref());
    Ok(())
}

#[test]
fn other_surface_inputs_keep_the_palette_fallback() -> TestResult {
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    for (parent, layer) in [
        (panel().alpha_test(0.25), tile()),
        (panel().texture("TexSlot1", DIFFUSE), tile()),
        (panel().string_gen_mask("%VERTCOLORS"), tile()),
        (
            panel().string_gen_mask(&format!("{FLAGS}%WEAR_LAYER")),
            tile(),
        ),
        (panel(), tile().texture("TexSlot6", super::REFLECTION)),
        (panel(), tile().diffuse([0.3; 3])),
    ] {
        let status = status(parent, &layer);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("palette")?;
        assert!(!p4kx_gltf::preview_needs_sample(&paint));
    }
    Ok(())
}
