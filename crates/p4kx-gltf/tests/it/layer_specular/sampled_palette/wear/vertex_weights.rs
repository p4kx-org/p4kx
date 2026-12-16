// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks sampled wear on opaque primitives sharing one paint slot.

use std::error::Error;

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart, VertexColours};
use p4kx_model::{Mesh, Model, TintPalette, Transform};
use p4kx_testkit::gltf::Semantic;

use super::PAINT;
use crate::layer_specular::DIFFUSE;
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::Stub;

const WEAR: &str = "objects/test/wear_diff.dds";
const PRIMARY: [f32; 3] = [0.25, 0.0, 0.0];
const MIXED: [f32; 3] = [0.125, 0.0, 0.5];
const FACE_VERTICES: usize = 4;

fn mesh_of(model: &mut Model) -> Result<&mut Mesh, Box<dyn Error>> {
    let level = model.lods.first_mut().ok_or("cube level")?;
    Ok(level.meshes.first_mut().ok_or("cube mesh")?)
}

fn panels(top: [u8; FACE_VERTICES], bottom: u8) -> Result<Model, Box<dyn Error>> {
    let mut model = scene_support::read_cube()?;
    let mesh = mesh_of(&mut model)?;
    let [caps, sides] = mesh.submeshes.as_mut_slice() else {
        return Err("expected two cube submeshes".into());
    };
    sides.material_id = caps.material_id;
    let upper = mesh
        .positions
        .first_chunk_mut::<FACE_VERTICES>()
        .ok_or("upper face")?;
    for [x, _, _] in upper {
        *x *= 3.0;
    }
    let mut colours = vec![[0, 255, 0, 255]; mesh.positions.len()];
    let cap_red = top.into_iter().chain([bottom; FACE_VERTICES]);
    for ([red, ..], value) in colours.iter_mut().zip(cap_red) {
        *red = value;
    }
    mesh.colours = Some(colours);
    Ok(model)
}

fn primary_tile() -> Result<Stub, Box<dyn Error>> {
    Ok(Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([255, 0, 0, 255])?))
}

fn tiles() -> Result<Stub, Box<dyn Error>> {
    Ok(primary_tile()?.with(WEAR, &layer_textures::uniform([0, 0, 255, 255])?))
}

fn samples(
    model: &Model,
    loader: &Stub,
    options: &GlbOptions,
) -> Result<[[f32; 3]; 2], Box<dyn Error>> {
    let status = super::tiled_status("0", "0.5", WEAR);
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let part = ScenePart::new(model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panels", None, Transform::IDENTITY).with_part(part))?;
    let (glb, _) = scene_support::write(&scene, options, loader)?;
    assert_eq!(
        glb.document.images().len(),
        0,
        "flat paint embeds no images"
    );
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    let mut colours = [[0.0; 3]; 2];
    for colour in &mut colours {
        let primitive = primitives.next().ok_or("missing paint primitive")?;
        assert_eq!(
            primitive.get(&Semantic::Colors(0)).is_some(),
            options.vertex_colours == VertexColours::TintsAndShares,
            "only a package may carry the raw layer shares"
        );
        let [red, green, blue, alpha] = primitive
            .material()
            .pbr_metallic_roughness()
            .base_color_factor();
        assert_eq!(alpha.to_bits(), 1.0_f32.to_bits(), "opaque paint");
        *colour = [red, green, blue];
    }
    assert!(primitives.next().is_none(), "extra paint primitive");
    Ok(colours)
}

fn check(actual: [[f32; 3]; 2], expected: [[f32; 3]; 2]) {
    for (colour, target) in actual.into_iter().zip(expected) {
        for (value, wanted) in colour.into_iter().zip(target) {
            assert!(
                (value - wanted).abs() < 0.005,
                "paint {colour:?} vs {target:?}"
            );
        }
    }
}

#[test]
fn shared_slot_keeps_intact_caps_and_worn_sides() -> TestResult {
    let model = panels([255; FACE_VERTICES], 255)?;
    let options = GlbOptions::default().with_colour_samples();
    check(samples(&model, &tiles()?, &options)?, [PRIMARY, MIXED]);
    Ok(())
}

#[test]
fn wear_uses_triangle_area_and_interpolated_vertex_red() -> TestResult {
    // Both upper triangles average 4/9 red. The upper face covers 3/4 of the cap area.
    let model = panels([255, 0, 85, 0], 0)?;
    let options = GlbOptions::default().with_colour_samples();
    let one_third_primary = [1.0 / 6.0, 0.0, 1.0 / 3.0];
    check(
        samples(&model, &tiles()?, &options)?,
        [one_third_primary, MIXED],
    );
    Ok(())
}

#[test]
fn vertex_wear_requires_a_complete_sample_and_enabled_colours() -> TestResult {
    let mut model = panels([255; FACE_VERTICES], 255)?;
    let options = GlbOptions::default().with_colour_samples();
    let complete = tiles()?;
    for mode in [
        options.without_vertex_colours(),
        options.with_layer_vertex_colours(),
    ] {
        check(samples(&model, &complete, &mode)?, [MIXED; 2]);
    }
    let missing = primary_tile()?;
    let fallback = samples(&model, &missing, &options)?;
    mesh_of(&mut model)?.colours = None;
    check(samples(&model, &complete, &options)?, [MIXED; 2]);
    check(fallback, samples(&model, &missing, &options)?);
    Ok(())
}
