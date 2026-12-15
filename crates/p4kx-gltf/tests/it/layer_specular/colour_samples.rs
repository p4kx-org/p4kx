// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the optional colour samples of mapped GLB materials.

use std::error::Error;

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart, TextureLoadError};
use p4kx_model::{Model, TintEntry, TintPalette, Transform};
use p4kx_testkit::{CheckedGlb, TestMtl, TestMtlMaterial};

use super::{DIFFUSE, FLAG, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

const COLOURED: &str = "objects/test/trim_spec_colored.dds";
const SPECULAR: &str = "objects/test/trim_specular.dds";
const CYAN: [u8; 4] = [0, 255, 255, 255];

fn model_with(
    parent: TestMtlMaterial,
    diffuse: f32,
    reflection: &str,
) -> Result<Model, Box<dyn Error>> {
    let mut model = scene_support::read_cube()?;
    model.materials = layer_textures::status(
        &super::cube_materials(parent),
        super::layer_files("Layer", "TexSlot6", reflection, diffuse),
    );
    Ok(model)
}

fn mapped_metal(diffuse: f32, reflection: &str) -> Result<Model, Box<dyn Error>> {
    model_with(super::parent("HardSurface", FLAG), diffuse, reflection)
}

fn illum() -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("Illum")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .string_gen_mask("%SPECULAR_MAP")
}

pub(super) fn panel(diffuse: &str) -> TestMtlMaterial {
    illum()
        .texture("TexSlot1", diffuse)
        .texture("TexSlot4", super::SPECULAR)
}

pub(super) fn unlayered(material: TestMtlMaterial) -> Result<Model, Box<dyn Error>> {
    support::model_with(TestMtl::multi(&super::cube_materials(material)).cryxml())
}

fn maps(reflection: &str) -> Result<Stub, Box<dyn Error>> {
    let red = layer_textures::uniform([255, 0, 0, 255])?;
    let dark = layer_textures::grey(0);
    let tile = layer_textures::image([dark, CYAN, dark, dark])?;
    Ok(Stub::default()
        .sized()
        .with(DIFFUSE, &red)
        .with(reflection, &tile))
}

pub(super) fn colours(
    model: &Model,
    options: &GlbOptions,
    loader: &Stub,
) -> Result<CheckedGlb, Box<dyn Error>> {
    let mut bytes = Vec::new();
    let summary = p4kx_gltf::write_glb_with(model, options, loader, &mut bytes)?;
    let glb = p4kx_testkit::check_glb(&bytes)?;
    assert_eq!(summary.textures, 0, "colour export texture count");
    assert_eq!(glb.document.images().len(), 0, "no embedded images");
    assert_eq!(glb.document.textures().len(), 0, "no texture references");
    Ok(glb)
}

fn check_sample(original: &CheckedGlb, sampled: &CheckedGlb, expected: [f32; 3]) -> TestResult {
    let before = support::material(original, NAME)?.pbr_metallic_roughness();
    let after = support::material(sampled, NAME)?.pbr_metallic_roughness();
    let [red, green, blue, alpha] = after.base_color_factor();
    assert!(
        scene_support::close([red, green, blue], expected),
        "linear mean: {red} {green} {blue}, expected {expected:?}"
    );
    assert_eq!(alpha.to_bits(), 1.0_f32.to_bits(), "opaque surface");
    let metal = before.metallic_factor().to_bits();
    let roughness = before.roughness_factor().to_bits();
    assert_eq!(after.metallic_factor().to_bits(), metal, "metalness");
    assert_eq!(after.roughness_factor().to_bits(), roughness, "roughness");
    Ok(())
}

#[test]
fn the_linear_mean_of_the_layer_bake_only_changes_the_base_colour() -> TestResult {
    let plain = GlbOptions::default();
    for (reflection, diffuse) in [(COLOURED, p4kx_model::srgb8_to_linear(64)), (SPECULAR, 1.0)] {
        let model = mapped_metal(diffuse, reflection)?;
        let loader = maps(reflection)?;
        let original = colours(&model, &plain, &loader)?;
        assert!(loader.calls().is_empty(), "default export of {reflection}");
        let sampled = colours(&model, &plain.with_colour_samples(), &loader)?;
        let calls = loader.calls();
        assert_eq!(calls.len(), 2, "{calls:?}");
        for file in [DIFFUSE, reflection] {
            assert!(
                calls
                    .iter()
                    .any(|(path, mip)| path.eq_ignore_ascii_case(file) && *mip == 8),
                "mip 8 of {file}: {calls:?}"
            );
        }

        let before = support::material(&original, NAME)?.pbr_metallic_roughness();
        let [r, g, b, _] = before.base_color_factor();
        assert!(
            scene_support::close([r, g, b], [diffuse; 3]),
            "flat {reflection}"
        );
        check_sample(&original, &sampled, [0.75 * diffuse, 0.25, 0.25])?;
    }
    Ok(())
}

#[test]
fn a_layer_tint_scales_the_diffuse_texels_but_authored_reflectance_stays_flat() -> TestResult {
    let panel = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask(FLAG)
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("TintColor", "0.701102,0.701102,0.701102"),
        ]);
    let slots = super::cube_materials(panel);
    let options = GlbOptions::default();
    let authored = [0.6, 0.7, 0.9];
    let mean = [0.75 * p4kx_model::srgb8_to_linear(218), 0.25, 0.25];
    for (specular, expected, reads) in [([1.0; 3], mean, 2), (authored, authored, 0)] {
        let child = TestMtlMaterial::new("metal")
            .shader("Layer")
            .diffuse([1.0; 3])
            .specular(specular)
            .texture("TexSlot1", DIFFUSE)
            .texture("TexSlot6", COLOURED);
        let mut model = scene_support::read_cube()?;
        let files = vec![("layers/primary", TestMtl::single(&child).cryxml())];
        model.materials = layer_textures::status(&slots, files);
        let loader = maps(COLOURED)?;
        let original = colours(&model, &options, &loader)?;
        let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
        check_sample(&original, &sampled, expected)?;
        assert_eq!(loader.calls().len(), reads, "specular {specular:?}");
    }
    Ok(())
}

#[test]
fn an_opaque_illum_pair_uses_the_linear_mean_of_the_diffuse_image() -> TestResult {
    let model = unlayered(panel(DIFFUSE))?;
    let red = [128, 0, 0, 255];
    let image = layer_textures::image([red, red, red, CYAN])?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &image)
        .with(super::SPECULAR, &layer_textures::uniform([255; 4])?);
    let plain = GlbOptions::default();
    let original = colours(&model, &plain, &loader)?;
    assert!(loader.calls().is_empty(), "ordinary colours export");
    let sampled = colours(&model, &plain.with_colour_samples(), &loader)?;
    assert_eq!(loader.calls(), [(DIFFUSE.to_owned(), 8)]);
    let before = support::material(&original, NAME)?.pbr_metallic_roughness();
    assert_eq!(before.base_color_factor(), [1.0; 4]);
    let missing = Stub::default().failing(DIFFUSE, TextureLoadError::NotFound);
    let fallback = colours(&model, &plain.with_colour_samples(), &missing)?;
    check_sample(&original, &fallback, [1.0; 3])?;
    let mean = [0.75 * p4kx_model::srgb8_to_linear(128), 0.25, 0.25];
    check_sample(&original, &sampled, mean)
}

#[test]
fn illum_pair_rejects_tints_transparency_and_ambiguous_maps() -> TestResult {
    let options = GlbOptions::default();
    for material in [
        illum()
            .texture("TexSlot1", DIFFUSE)
            .texture("TexSlot4", "ship_atlas_spec.tif"),
        panel("objects/test/layer_mask.dds"),
        panel(DIFFUSE).opacity(0.5),
        panel(DIFFUSE).diffuse([0.6, 0.2, 0.1]),
        panel(DIFFUSE).specular([0.7, 0.8, 0.9]),
        panel(DIFFUSE).string_gen_mask(""),
        illum().texture("TexSlot1", DIFFUSE),
        illum().texture("TexSlot4", super::SPECULAR),
    ] {
        let model = unlayered(material)?;
        let loader = maps(super::SPECULAR)?;
        let original = colours(&model, &options, &loader)?;
        let sampled = colours(&model, &options.with_colour_samples(), &loader)?;
        assert!(
            loader.calls().is_empty(),
            "unexpected reads: {:?}",
            loader.calls()
        );
        assert_eq!(
            scene_support::base_colours(&sampled),
            scene_support::base_colours(&original)
        );
    }
    Ok(())
}

#[test]
fn a_scene_keeps_paint_separate_from_samples_of_the_same_layer() -> TestResult {
    let model = scene_support::read_cube()?;
    let painted = super::preview::painted_hull().attribute("Name", "paint");
    let slots = [
        layer_textures::unused(),
        super::parent("HardSurface", FLAG),
        painted,
    ];
    let status = layer_textures::status(&slots, super::files("Layer", "TexSlot6", SPECULAR));
    let entry = TintEntry {
        tint: [0.25, 0.5, 0.75],
        specular: [0.04; 3],
        glossiness: 100.0,
    };
    let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("hull", None, Transform::IDENTITY).with_part(part))?;
    let options = GlbOptions::default().with_colour_samples();
    let (glb, summary) = scene_support::write(&scene, &options, &maps(SPECULAR)?)?;
    assert_eq!(summary.textures, 0);
    assert_eq!(glb.document.images().len(), 0);
    for (name, expected) in [(NAME, [0.75, 0.25, 0.25]), ("paint", entry.tint)] {
        let pbr = support::material(&glb, name)?.pbr_metallic_roughness();
        let [red, green, blue, _] = pbr.base_color_factor();
        assert!(
            scene_support::close([red, green, blue], expected),
            "slot {name}"
        );
    }
    Ok(())
}

#[test]
fn bare_metal_with_only_a_reflection_tile_can_supply_its_own_colour() -> TestResult {
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", COLOURED);
    let mut model = scene_support::read_cube()?;
    model.materials = layer_textures::status(
        &super::cube_materials(super::parent("HardSurface", "")),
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
fn unreadable_tiles_leave_the_original_metal_colour() -> TestResult {
    let model = mapped_metal(p4kx_model::srgb8_to_linear(64), COLOURED)?;
    let mut loader = Stub::default().sized();
    for path in [DIFFUSE, COLOURED] {
        loader = loader
            .sized_as(path, (2, 2))
            .failing(path, TextureLoadError::Unreadable(path.into()));
    }
    let plain = GlbOptions::default();
    let original = colours(&model, &plain, &loader)?;
    let sampled = colours(&model, &plain.with_colour_samples(), &loader)?;
    assert!(
        !loader.calls().is_empty(),
        "read the tiles after the size checks"
    );
    assert_eq!(
        scene_support::base_colours(&sampled),
        scene_support::base_colours(&original)
    );
    Ok(())
}

#[test]
fn samples_require_uvs_on_the_materials_own_mesh() -> TestResult {
    let options = GlbOptions::default().with_colour_samples();
    for mut model in [
        mapped_metal(1.0, super::SPECULAR)?,
        unlayered(panel(DIFFUSE))?,
    ] {
        for lod in &mut model.lods {
            for mesh in &mut lod.meshes {
                mesh.second_uvs = Some(std::mem::take(&mut mesh.uvs));
            }
        }
        let loader = maps(super::SPECULAR)?;
        let glb = colours(&model, &options, &loader)?;
        assert!(
            loader.calls().is_empty(),
            "secondary UVs cannot supply the primary layer"
        );
        let pbr = support::material(&glb, NAME)?.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_factor(), [1.0; 4]);
    }
    Ok(())
}

#[test]
fn a_shared_slot_keeps_its_flat_colour_on_primitives_without_uvs() -> TestResult {
    use std::collections::BTreeSet;

    use p4kx_testkit::gltf::Semantic;

    let mut model = mapped_metal(1.0, SPECULAR)?;
    support::add_uvless_mesh(&mut model)?;
    let options = GlbOptions::default().with_colour_samples();
    let glb = colours(&model, &options, &maps(SPECULAR)?)?;
    let mut bindings = BTreeSet::new();
    let primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    for primitive in primitives {
        let material = primitive.material();
        if material.name() != Some(NAME) {
            continue;
        }
        let mapped = primitive.get(&Semantic::TexCoords(0)).is_some();
        let expected = if mapped { [0.75, 0.25, 0.25] } else { [1.0; 3] };
        let [red, green, blue, _] = material.pbr_metallic_roughness().base_color_factor();
        assert!(
            scene_support::close([red, green, blue], expected),
            "UV binding {mapped}"
        );
        bindings.insert(mapped);
    }
    assert_eq!(bindings, BTreeSet::from([false, true]));
    Ok(())
}

#[test]
fn disabling_specular_maps_still_samples_the_diffuse_layer() -> TestResult {
    let model = model_with(super::parent("HardSurface", ""), 1.0, SPECULAR)?;
    let loader = maps(SPECULAR)?;
    let plain = GlbOptions::default();
    let original = colours(&model, &plain, &loader)?;
    let sampled = colours(&model, &plain.with_colour_samples(), &loader)?;
    assert!(matches!(loader.calls().as_slice(), [(path, 8)] if path.eq_ignore_ascii_case(DIFFUSE)));
    check_sample(&original, &sampled, [1.0, 0.0, 0.0])
}

#[test]
fn transparent_surfaces_and_unpaired_reflection_atlases_skip_sampling() -> TestResult {
    let panel = || super::parent("HardSurface", FLAG);
    for (parent, reflection) in [
        (panel().opacity(0.5), SPECULAR),
        (panel(), "objects/test/trim_atlas_specular.dds"),
    ] {
        let model = model_with(parent, 1.0, reflection)?;
        let loader = maps(reflection)?;
        let options = GlbOptions::default().with_colour_samples();
        colours(&model, &options, &loader)?;
        assert!(
            loader.calls().is_empty(),
            "unexpected reads: {:?}",
            loader.calls()
        );
    }
    Ok(())
}

#[test]
fn texture_mode_ignores_the_colour_sampling_option() -> TestResult {
    let options = support::textured().with_texture_mip(2);
    let export = |model: &Model, options: &GlbOptions| -> Result<Vec<u8>, Box<dyn Error>> {
        let loader = maps(super::SPECULAR)?;
        let mut bytes = Vec::new();
        let summary = p4kx_gltf::write_glb_with(model, options, &loader, &mut bytes)?;
        assert!(summary.textures > 0, "embedded layer maps");
        assert!(
            loader.calls().iter().all(|(_, mip)| *mip == 2),
            "only the requested mip"
        );
        Ok(bytes)
    };
    for model in [
        mapped_metal(1.0, super::SPECULAR)?,
        unlayered(panel(DIFFUSE))?,
    ] {
        assert!(
            export(&model, &options)? == export(&model, &options.with_colour_samples())?,
            "identical textured GLBs"
        );
    }
    Ok(())
}
