// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the flat colours of primitives that share a diffuse atlas.

use std::error::Error;

use p4kx_gltf::{ATLAS_MIP, GlbOptions, TextureLoadError};
use p4kx_model::{Mesh, Model};
use p4kx_testkit::{CheckedGlb, TestModel, TestMtl, TestMtlMaterial};

use super::{NAME, colour_samples};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::Stub;

const ATLAS: &str = "objects/test/ship_atlas_diff.dds";
const FACE_VERTICES: usize = 4;
const CAP_VERTICES: usize = 2 * FACE_VERTICES;
const RED: [u8; 4] = [128, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const BLUE_UV: [f32; 2] = [-0.25, 0.25];
const BLUE_LINEAR: [f32; 3] = [0.0, 0.0, 1.0];

fn atlas() -> Result<Stub, Box<dyn Error>> {
    let unused = [0, 255, 0, 255];
    let image = layer_textures::image([RED, BLUE, unused, unused])?;
    Ok(Stub::default().sized().with(ATLAS, &image))
}

fn mesh_of(model: &mut Model) -> Result<&mut Mesh, Box<dyn Error>> {
    let lod = model.lods.first_mut().ok_or("missing cube level")?;
    Ok(lod.meshes.first_mut().ok_or("missing cube mesh")?)
}

fn panels(material: TestMtlMaterial) -> Result<Model, Box<dyn Error>> {
    shared_slot(colour_samples::unlayered(material)?)
}

fn layered_panels(parent: TestMtlMaterial) -> Result<Model, Box<dyn Error>> {
    let child = TestMtlMaterial::new("plate")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", ATLAS);
    let mut model = scene_support::read_cube()?;
    model.materials = layer_textures::status(
        &super::cube_materials(parent),
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    shared_slot(model)
}

fn primary(tiling: &str, tint: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("UVTiling", tiling),
            ("TintColor", tint),
        ])
}

fn shared_slot(mut model: Model) -> Result<Model, Box<dyn Error>> {
    let mesh = mesh_of(&mut model)?;
    let [caps, sides] = mesh.submeshes.as_mut_slice() else {
        return Err("expected two cube submeshes".into());
    };
    sides.material_id = caps.material_id;
    let (cap_uvs, side_uvs) = mesh
        .uvs
        .split_at_mut_checked(CAP_VERTICES)
        .ok_or("missing cap UVs")?;
    cap_uvs.fill([1.25, 0.25]);
    side_uvs.fill(BLUE_UV);
    Ok(model)
}

fn check_primitives(glb: &CheckedGlb, expected: [[f32; 3]; 2]) -> TestResult {
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    for colour in expected {
        let primitive = primitives.next().ok_or("missing panel primitive")?;
        let pbr = primitive.material().pbr_metallic_roughness();
        let [red, green, blue, alpha] = pbr.base_color_factor();
        assert!(
            scene_support::close([red, green, blue], colour),
            "primitive {} has {red}, {green}, {blue}, expected {colour:?}",
            primitive.index()
        );
        assert_eq!(alpha.to_bits(), 1.0_f32.to_bits(), "opaque panel");
    }
    assert!(primitives.next().is_none(), "unexpected extra primitive");
    Ok(())
}

fn check_islands(model: &Model) -> TestResult {
    let loader = atlas()?;
    let options = GlbOptions::default();
    let flat = colour_samples::colours(model, &options, &loader)?;
    check_primitives(&flat, [[1.0; 3]; 2])?;
    assert!(loader.calls().is_empty(), "ordinary colours read the atlas");
    let sampled = colour_samples::colours(model, &options.with_colour_samples(), &loader)?;
    let red = [p4kx_model::srgb8_to_linear(RED[0]), 0.0, 0.0];
    check_primitives(&sampled, [red, BLUE_LINEAR])?;
    assert_eq!(
        loader.calls(),
        [(ATLAS.to_owned(), ATLAS_MIP)],
        "one shared atlas"
    );
    Ok(())
}

#[test]
fn a_layered_atlas_combines_reflection_and_diffuse_at_the_same_uvs() -> TestResult {
    let parent = primary("1", "1,1,1").string_gen_mask(super::FLAG);
    let specular = "objects/test/ship_atlas_spec.dds";
    let child = TestMtlMaterial::new("tile")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", ATLAS)
        .texture("TexSlot6", specular);
    let mut cube = scene_support::read_cube()?;
    cube.materials = layer_textures::status(
        &super::cube_materials(parent),
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    let model = shared_slot(cube)?;
    let black = [0, 0, 0, 255];
    let reflection = layer_textures::image([[0, 255, 255, 255], black, black, black])?;
    let loader = atlas()?.with(specular, &reflection);
    let options = GlbOptions::default().with_colour_samples();
    let sampled = colour_samples::colours(&model, &options, &loader)?;
    check_primitives(&sampled, [[0.0, 1.0, 1.0], BLUE_LINEAR])?;
    let calls = loader.calls();
    assert_eq!(calls.len(), 2);
    assert!(calls.iter().all(|(_, mip)| *mip == ATLAS_MIP));
    Ok(())
}

#[test]
fn a_primary_layer_with_unit_tiling_preserves_the_atlas_islands() -> TestResult {
    check_islands(&layered_panels(primary("1", "1,1,1"))?)
}

#[test]
fn separate_uv_islands_of_one_slot_keep_their_own_linear_colours() -> TestResult {
    let dielectric = TestMtlMaterial::new(NAME)
        .shader("Illum")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot1", ATLAS);
    let metal = colour_samples::panel(ATLAS)
        .surface_type("metal_dense")
        .diffuse([0.434, 0.337, 0.235]);
    for material in [colour_samples::panel(ATLAS), dielectric, metal] {
        let model = panels(material)?;
        check_islands(&model)?;
    }
    Ok(())
}

#[test]
fn the_two_caps_contribute_by_model_area_within_their_primitive() -> TestResult {
    let mut model = panels(colour_samples::panel(ATLAS))?;
    let mesh = mesh_of(&mut model)?;
    let second = FACE_VERTICES..CAP_VERTICES;
    mesh.uvs
        .get_mut(second.clone())
        .ok_or("missing second cap UVs")?
        .fill(BLUE_UV);
    for [x, _, _] in mesh.positions.get_mut(second).ok_or("missing second cap")? {
        *x *= 3.0;
    }
    let options = GlbOptions::default().with_colour_samples();
    let sampled = colour_samples::colours(&model, &options, &atlas()?)?;
    let caps = [0.25 * p4kx_model::srgb8_to_linear(RED[0]), 0.0, 0.75];
    check_primitives(&sampled, [caps, BLUE_LINEAR])
}

fn check_flat(model: &Model) -> TestResult {
    let options = GlbOptions::default();
    let loader = atlas()?;
    let original = colour_samples::colours(model, &options, &loader)?;
    let sampled = colour_samples::colours(model, &options.with_colour_samples(), &loader)?;
    assert!(loader.calls().is_empty(), "ineligible atlas read");
    assert_eq!(
        scene_support::base_colours(&sampled),
        scene_support::base_colours(&original),
        "authored panel colour"
    );
    Ok(())
}

#[test]
fn transformed_tinted_or_masked_primary_layers_keep_their_flat_colour() -> TestResult {
    let neutral = || primary("1", "1,1,1");
    for parent in [
        primary("2", "1,1,1"),
        primary("1", "0.5,0.25,1"),
        neutral().alpha_test(0.5),
        neutral().opacity(0.5),
        neutral().texture("TexSlot8", "objects/test/hull_mask.tif"),
        neutral().string_gen_mask("%STENCIL_MAP"),
    ] {
        check_flat(&layered_panels(parent)?)?;
    }
    Ok(())
}

#[test]
fn tinted_and_alpha_tested_atlas_panels_keep_their_authored_material() -> TestResult {
    for material in [
        colour_samples::panel(ATLAS).diffuse([0.6, 0.2, 0.1]),
        colour_samples::panel(ATLAS)
            .surface_type("metal_dense")
            .specular([0.7, 0.8, 0.9]),
        colour_samples::panel(ATLAS).alpha_test(0.5),
        colour_samples::panel(ATLAS).opacity(0.5),
    ] {
        let model = panels(material)?;
        check_flat(&model)?;
    }
    Ok(())
}

#[test]
fn repaired_vertices_exclude_only_their_own_atlas_islands() -> TestResult {
    const CAP: usize = 0;
    const SIDE: usize = CAP_VERTICES;
    const FLAT: [f32; 3] = [1.0; 3];
    let red = [p4kx_model::srgb8_to_linear(RED[0]), 0.0, 0.0];
    let options = GlbOptions::default().with_colour_samples();
    for (repairs, expected) in [
        (&[CAP][..], [FLAT, BLUE_LINEAR]),
        (&[SIDE], [red, FLAT]),
        (&[CAP, SIDE], [FLAT, FLAT]),
    ] {
        let mut cube = TestModel::cube();
        for &vertex in repairs {
            cube = cube.with_uv(vertex, [f32::NAN, 0.0]);
        }
        let mut model = shared_slot(crate::rig::piece_model(&cube)?)?;
        model.materials = layer_textures::status(
            &super::cube_materials(colour_samples::panel(ATLAS)),
            Vec::new(),
        );
        let loader = atlas()?;
        let sampled = colour_samples::colours(&model, &options, &loader)?;
        check_primitives(&sampled, expected)?;
        if repairs.len() == 2 {
            assert!(loader.calls().is_empty(), "no eligible island");
        } else {
            assert_eq!(loader.calls(), [(ATLAS.to_owned(), ATLAS_MIP)]);
        }
    }
    Ok(())
}

#[test]
fn secondary_or_repaired_uvs_cannot_select_an_atlas_island() -> TestResult {
    let mut secondary = panels(colour_samples::panel(ATLAS))?;
    let mesh = mesh_of(&mut secondary)?;
    mesh.second_uvs = Some(std::mem::take(&mut mesh.uvs));
    let mut repaired = panels(colour_samples::panel(ATLAS))?;
    let mesh = mesh_of(&mut repaired)?;
    mesh.non_finite_primary_uvs = 1;
    mesh.non_finite_uvs = 1;
    for model in [secondary, repaired] {
        let loader = atlas()?;
        let options = GlbOptions::default().with_colour_samples();
        let glb = colour_samples::colours(&model, &options, &loader)?;
        check_primitives(&glb, [[1.0; 3]; 2])?;
        assert!(loader.calls().is_empty(), "no reliable primary UVs");
    }
    Ok(())
}

#[test]
fn an_unreadable_atlas_leaves_both_ranges_flat() -> TestResult {
    let model = panels(colour_samples::panel(ATLAS))?;
    let loader = Stub::default()
        .sized_as(ATLAS, (2, 2))
        .failing(ATLAS, TextureLoadError::Unreadable(ATLAS.into()));
    let options = GlbOptions::default().with_colour_samples();
    let glb = colour_samples::colours(&model, &options, &loader)?;
    assert_eq!(
        loader.calls(),
        [(ATLAS.to_owned(), ATLAS_MIP)],
        "attempted decode"
    );
    check_primitives(&glb, [[1.0; 3]; 2])
}
