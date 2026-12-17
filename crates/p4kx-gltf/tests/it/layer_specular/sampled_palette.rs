// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks sampled colours of shared textures with different material bindings.

use std::error::Error;

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{TintEntry, TintPalette, Transform};
use p4kx_testkit::{CheckedGlb, TestMtl, TestMtlMaterial};

use super::{DIFFUSE, FLAG, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

mod single;
mod wear;

const REFLECTION: &str = "objects/test/layer_specular.dds";
const NEUTRAL: TintEntry = TintEntry {
    tint: [1.0; 3],
    specular: [1.0; 3],
    glossiness: 255.0,
};
const PAINT: TintEntry = TintEntry {
    tint: [0.25, 0.5, 0.75],
    specular: [0.04; 3],
    glossiness: 110.0,
};

fn samples(
    other: TestMtlMaterial,
    reflection: &str,
    loader: &Stub,
) -> Result<CheckedGlb, Box<dyn Error>> {
    let model = scene_support::read_cube()?;
    let neutral = super::preview::painted_hull().attribute("Name", "neutral");
    let slots = [layer_textures::unused(), neutral, other];
    let status = layer_textures::status(&slots, super::files("Layer", "TexSlot6", reflection));
    let palette = TintPalette::new("finish", [NEUTRAL, PAINT, PAINT], [1.0; 3]);
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let options = GlbOptions::default().with_colour_samples();
    let (glb, summary) = scene_support::write(&scene, &options, loader)?;
    assert_eq!(summary.textures, 0, "colour export texture count");
    assert_eq!(glb.document.images().len(), 0, "no embedded images");
    Ok(glb)
}

fn colour(glb: &CheckedGlb, name: &str) -> Result<[f32; 3], Box<dyn Error>> {
    let pbr = support::material(glb, name)?.pbr_metallic_roughness();
    let [red, green, blue, _] = pbr.base_color_factor();
    Ok([red, green, blue])
}

fn check_diffuse_read(loader: &Stub) {
    let calls = loader.calls();
    assert!(
        matches!(calls.as_slice(), [(path, 8)] if path.eq_ignore_ascii_case(DIFFUSE)),
        "only the diffuse tile at mip 8: {calls:?}"
    );
}

#[test]
fn only_opaque_black_paint_can_take_its_colour_from_a_chromatic_reflection() -> TestResult {
    let model = scene_support::read_cube()?;
    let gold = [0.082, 0.058, 0.025];
    let black = [0.0; 3];
    let dark = [0.01; 3];
    let loader = Stub::default();
    for (tint, specular, cutoff, expected) in [
        (black, gold, 0.0, gold),
        (black, [0.04; 3], 0.0, black),
        (dark, gold, 0.0, dark),
        (black, gold, 0.5, black),
    ] {
        let panel = super::preview::painted_hull().alpha_test(cutoff);
        let status =
            layer_textures::status(&super::cube_materials(panel), super::files("Layer", "", ""));
        let entry = TintEntry {
            tint,
            specular,
            glossiness: 200.0,
        };
        let palette = TintPalette::new("finish", [entry; 3], [1.0; 3]);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let options = GlbOptions::default();
        let (plain, _) = scene_support::write(&scene, &options, &loader)?;
        assert_eq!(colour(&plain, NAME)?, tint, "standard colours");
        let (sampled, _) = scene_support::write(&scene, &options.with_colour_samples(), &loader)?;
        assert_eq!(
            colour(&sampled, NAME)?,
            expected,
            "{entry:?}, cutoff {cutoff}"
        );
    }
    assert!(loader.calls().is_empty(), "palette colours need no image");
    Ok(())
}

#[test]
fn textured_black_paint_uses_its_chromatic_reflection_for_unbaked_images() -> TestResult {
    let model = scene_support::read_cube()?;
    let normal = "objects/test/metal_ddna.dds";
    let tile = TestMtlMaterial::new("tile")
        .shader("Layer")
        .texture("TexSlot2", normal);
    let loader = Stub::default()
        .sized()
        .with(normal, &layer_textures::uniform([128, 128, 255, 255])?)
        .with(DIFFUSE, &layer_textures::uniform([196, 196, 196, 255])?);
    let bronze = [0.082, 0.058, 0.025];
    let black = [0.0; 3];
    for (parent_map, specular, cutoff, expected) in [
        (false, bronze, 0.0, bronze),
        (true, bronze, 0.0, bronze),
        (false, [0.04; 3], 0.0, black),
        (true, bronze, 0.5, black),
    ] {
        let mut panel = super::preview::painted_hull().alpha_test(cutoff);
        if parent_map {
            panel = panel.texture("TexSlot1", DIFFUSE);
        }
        let status = layer_textures::status(
            &super::cube_materials(panel),
            vec![("layers/primary", TestMtl::single(&tile).cryxml())],
        );
        let paint = TintEntry {
            tint: black,
            specular,
            glossiness: 160.0,
        };
        let palette = TintPalette::new("finish", [paint; 3], [1.0; 3]);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let (glb, _) = scene_support::write(&scene, &support::textured(), &loader)?;
        let pbr = support::material(&glb, NAME)?.pbr_metallic_roughness();
        assert_eq!(pbr.base_color_texture().is_some(), parent_map);
        assert_eq!(
            colour(&glb, NAME)?,
            expected,
            "paint {paint:?} with cutoff {cutoff}"
        );
        assert_eq!(
            pbr.metallic_factor().to_bits(),
            (if expected.map(f32::to_bits) == bronze.map(f32::to_bits) {
                1.0_f32
            } else {
                0.0_f32
            })
            .to_bits()
        );
    }
    Ok(())
}

#[test]
fn black_paint_keeps_the_full_hue_of_a_partial_metal_reflection() -> TestResult {
    let model = scene_support::read_cube()?;
    let status = layer_textures::status(
        &super::cube_materials(super::preview::painted_hull()),
        super::files("Layer", "TexSlot2", "objects/test/metal_ddna.tif"),
    );
    let bronze = TintEntry {
        tint: [0.0; 3],
        specular: [0.275, 0.209, 0.165],
        glossiness: 160.0,
    };
    let palette = TintPalette::new("bronze", [bronze; 3], [1.0; 3]);
    let panel = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let painted = palette.apply(panel).ok_or("paint")?;
    let (preview, map) = p4kx_gltf::preview_base(&painted, false);
    assert_eq!(preview, bronze.specular);
    assert!(map.is_none());
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let loader = Stub::default();
    let options = GlbOptions::default().with_colour_samples();
    let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
    assert_eq!(colour(&sampled, NAME)?, preview);
    assert!(loader.calls().is_empty(), "a normal map supplies no colour");
    Ok(())
}

#[test]
fn white_dielectric_paint_uses_diffuse_pixels_without_sampling_reflection() -> TestResult {
    let model = scene_support::read_cube()?;
    let status = layer_textures::status(
        &super::cube_materials(super::preview::painted_hull()),
        super::files("Layer", "TexSlot6", REFLECTION),
    );
    let entry = TintEntry {
        specular: [0.04; 3],
        ..NEUTRAL
    };
    let palette = TintPalette::new("porcelain", [entry; 3], [1.0; 3]);
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let paint = palette.apply(material).ok_or("coating")?;
    assert!(p4kx_gltf::preview_needs_sample(&paint));
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([255, 0, 0, 255])?);
    let mut scene = Scene::new();
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let options = GlbOptions::default().with_colour_samples();
    let (glb, _) = scene_support::write(&scene, &options, &loader)?;
    assert_eq!(colour(&glb, &material.name)?, [1.0, 0.0, 0.0]);
    check_diffuse_read(&loader);
    Ok(())
}

#[test]
fn unit_palette_factors_keep_the_unpainted_layer_sample() -> TestResult {
    let plain = super::parent("HardSurface", FLAG);
    let dark = layer_textures::grey(0);
    let cyan = [0, 255, 255, 255];
    let tile = layer_textures::image([dark, cyan, dark, cyan])?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([255, 0, 0, 255])?)
        .with(REFLECTION, &tile);
    let glb = samples(plain, "Objects/Test/layer_specular.tif", &loader)?;
    let unpainted = colour(&glb, NAME)?;
    assert!(
        scene_support::close(unpainted, [0.5; 3]),
        "red diffuse and cyan reflection"
    );
    assert_eq!(colour(&glb, "neutral")?, unpainted);
    Ok(())
}

#[test]
fn a_primary_diffuse_tile_only_replaces_the_neutral_palette_colour() -> TestResult {
    let painted = TestMtlMaterial::new("paint")
        .shader("HardSurface")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", "2"),
        ]);
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([255, 0, 0, 255])?);
    let glb = samples(painted, "", &loader)?;
    assert_eq!(colour(&glb, "neutral")?, [1.0, 0.0, 0.0]);
    assert_eq!(colour(&glb, "paint")?, PAINT.tint);
    check_diffuse_read(&loader);
    Ok(())
}

#[test]
fn an_illum_blend_without_a_specular_map_samples_only_dielectric_paint() -> TestResult {
    let panel = |name: &str, specular| {
        TestMtlMaterial::new(name)
            .shader("Illum")
            .string_gen_mask("%BLENDLAYER")
            .diffuse([1.0; 3])
            .specular([specular; 3])
            .texture("TexSlot1", DIFFUSE)
    };
    let slots = [
        layer_textures::unused(),
        panel("dielectric", 0.025),
        panel("unit", 1.0),
    ];
    let model = support::model_with(TestMtl::multi(&slots).cryxml())?;
    let red = [255, 0, 0, 255];
    let blue = [0, 0, 128, 255];
    let tile = layer_textures::image([red, blue, blue, red])?;
    let loader = Stub::default().sized().with(DIFFUSE, &tile);
    let mut bytes = Vec::new();
    let options = GlbOptions::default().with_colour_samples();
    let summary = p4kx_gltf::write_glb_with(&model, &options, &loader, &mut bytes)?;
    let glb = p4kx_testkit::check_glb(&bytes)?;
    let mean = [0.5, 0.0, 0.5 * p4kx_model::srgb8_to_linear(128)];
    let sampled = colour(&glb, "dielectric")?;
    assert!(
        scene_support::close(sampled, mean),
        "linear mean {sampled:?}"
    );
    assert_eq!(colour(&glb, "unit")?, [1.0; 3]);
    assert_eq!(summary.textures, 0);
    assert_eq!(glb.document.images().len(), 0);
    check_diffuse_read(&loader);
    Ok(())
}

#[test]
fn the_diffuse_tile_of_an_illum_blend_survives_a_non_unit_specular_multiplier() -> TestResult {
    let panel = |name: &str, diffuse, specular| {
        TestMtlMaterial::new(name)
            .shader("Illum")
            .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%BLENDLAYER")
            .diffuse(diffuse)
            .specular(specular)
            .texture("TexSlot1", DIFFUSE)
            .texture("TexSlot4", super::SPECULAR)
            .texture("TexSlot9", "secondary_diff.tif")
            .texture("TexSlot12", "secondary_mix.tif")
    };
    let tint = [0.184, 0.147, 0.107];
    let slots = [
        layer_textures::unused(),
        panel("blend", [1.0; 3], tint),
        panel("painted", PAINT.tint, tint),
    ];
    let model = support::model_with(TestMtl::multi(&slots).cryxml())?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([0, 0, 128, 255])?);
    let mut bytes = Vec::new();
    let options = GlbOptions::default().with_colour_samples();
    p4kx_gltf::write_glb_with(&model, &options, &loader, &mut bytes)?;
    let glb = p4kx_testkit::check_glb(&bytes)?;
    let mean = [0.0, 0.0, p4kx_model::srgb8_to_linear(128)];
    assert!(
        scene_support::close(colour(&glb, "blend")?, mean),
        "diffuse tile"
    );
    assert_eq!(colour(&glb, "painted")?, PAINT.tint, "authored tint");
    check_diffuse_read(&loader);
    Ok(())
}
