// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks flat GLB colours from texels passing the material's alpha test.

use std::error::Error;

use p4kx_gltf::{GlbOptions, LoadedTexture};
use p4kx_model::Model;
use p4kx_testkit::{TestMtl, TestMtlMaterial};
use p4kx_texture::{DdsAlphaAssociation, RgbaImage};

use super::{DIFFUSE, FLAG, NAME, SPECULAR, colour_samples};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

const SOLID: &str = "solid";
const UNSUPPORTED_REFLECTION: &str = "objects/test/foo_specular_alpha.dds";
const PIXELS: [[u8; 4]; 4] = [
    [128, 0, 0, 255],
    [0, 255, 0, 128],
    [0, 255, 0, 254],
    [0, 0, 255, 127],
];

fn thresholds(panel: impl Fn() -> TestMtlMaterial) -> [TestMtlMaterial; 3] {
    [
        layer_textures::unused(),
        panel().alpha_test(0.5),
        panel().attribute("Name", SOLID).alpha_test(1.0),
    ]
}

fn panels() -> Result<[Model; 4], Box<dyn Error>> {
    let mut illum = scene_support::read_cube()?;
    illum.materials =
        layer_textures::status(&thresholds(|| colour_samples::panel(DIFFUSE)), Vec::new());

    let slots = thresholds(|| super::parent("HardSurface", FLAG));
    let diffuse = layer_textures::layer_file("layer_diff", None);
    let mut plain = scene_support::read_cube()?;
    plain.materials = layer_textures::status(&slots, vec![("layers/primary", diffuse)]);
    let mut metal = scene_support::read_cube()?;
    metal.materials = layer_textures::status(&slots, super::files("Layer", "TexSlot6", SPECULAR));
    let mut grate = scene_support::read_cube()?;
    grate.materials = layer_textures::status(
        &slots,
        super::files("Layer", "TexSlot6", UNSUPPORTED_REFLECTION),
    );
    for model in [&plain, &metal, &grate] {
        let library = model.materials.library().ok_or("missing layer library")?;
        for material in library.materials.iter().skip(1) {
            assert!(p4kx_gltf::uses_layer_cutout(material), "primary layer mask");
        }
    }
    Ok([illum, plain, metal, grate])
}

pub(super) fn check_mask_samples(
    model: &Model,
    loader: &Stub,
    cases: &[(&str, [f32; 3])],
) -> TestResult {
    let options = GlbOptions::default();
    let flat = colour_samples::colours(model, &options, loader)?;
    assert!(loader.calls().is_empty(), "ordinary colours read a cutout");
    let sampled = colour_samples::colours(model, &options.with_colour_samples(), loader)?;
    for &(name, expected) in cases {
        let original = support::material(&flat, name)?;
        let panel = support::material(&sampled, name)?;
        assert_eq!(
            original.pbr_metallic_roughness().base_color_factor(),
            [1.0; 4],
            "plain colour of {name}"
        );
        assert_eq!(
            panel.alpha_mode(),
            original.alpha_mode(),
            "alpha mode of {name}"
        );
        assert_eq!(
            panel.alpha_cutoff().map(f32::to_bits),
            original.alpha_cutoff().map(f32::to_bits),
            "cutoff of {name}"
        );
        let [red, green, blue, alpha] = panel.pbr_metallic_roughness().base_color_factor();
        assert!(
            scene_support::close([red, green, blue], expected),
            "{name} has {red}, {green}, {blue}, expected {expected:?}"
        );
        assert_eq!(alpha.to_bits(), 1.0_f32.to_bits(), "flat opacity of {name}");
    }
    Ok(())
}

fn check_panels(source: &LoadedTexture, half: [f32; 3], solid: [f32; 3]) -> TestResult {
    let black = layer_textures::uniform(layer_textures::grey(0))?;
    for model in panels()? {
        let loader = Stub::default()
            .sized()
            .with(DIFFUSE, source)
            .with(UNSUPPORTED_REFLECTION, &black)
            .with(SPECULAR, &black);
        check_mask_samples(&model, &loader, &[(NAME, half), (SOLID, solid)])?;
        let calls = loader.calls();
        assert!(
            calls
                .iter()
                .all(|(path, _)| !path.eq_ignore_ascii_case(UNSUPPORTED_REFLECTION)),
            "an unrecognised reflection map cannot supply cutout colours"
        );
        assert!(
            calls
                .iter()
                .any(|(path, _)| path.eq_ignore_ascii_case(DIFFUSE))
                && calls.iter().all(|(_, mip)| *mip == 4),
            "cutout maps require mip 4, got {calls:?}"
        );
    }
    Ok(())
}

#[test]
fn shared_maps_average_only_the_texels_that_pass_each_threshold() -> TestResult {
    let source = layer_textures::image(PIXELS)?.with_dds_alpha(DdsAlphaAssociation::Straight, true);
    let red = p4kx_model::srgb8_to_linear(128);
    check_panels(&source, [red / 3.0, 2.0 / 3.0, 0.0], [red, 0.0, 0.0])
}

#[test]
fn an_rgb_only_panel_with_a_cutoff_keeps_its_diffuse_colour() -> TestResult {
    let model = colour_samples::unlayered(
        colour_samples::panel(DIFFUSE)
            .specular([0.423; 3])
            .alpha_test(0.02),
    )?;
    let blue = layer_textures::uniform([0, 0, 255, 255])?;
    let rgb = LoadedTexture::new(blue.image, false);
    let loader = Stub::default().sized().with(DIFFUSE, &rgb);
    check_mask_samples(&model, &loader, &[(NAME, [0.0, 0.0, 1.0])])
}

#[test]
fn neutral_wear_preserves_the_base_image_of_an_unpainted_metal() -> TestResult {
    let base = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", SPECULAR);
    let wear = TestMtlMaterial::new("rust")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.07; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", "objects/test/wear_spec.dds");
    let parent = super::parent("HardSurface", "%USE_SPECULAR_MAPS%WEAR_LAYER")
        .public_param("WearBlendBase", "0.12")
        .layer_with(&[("Name", "Wear"), ("Path", "layers/wear.mtl")]);
    let mut model = scene_support::read_cube()?;
    model.materials = layer_textures::status(
        &super::cube_materials(parent),
        vec![
            ("layers/primary", TestMtl::single(&base).cryxml()),
            ("layers/wear", TestMtl::single(&wear).cryxml()),
        ],
    );
    let blue = layer_textures::uniform([0, 0, 255, 255])?;
    let black = layer_textures::uniform([0, 0, 0, 255])?;
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &blue)
        .with(DIFFUSE, &blue)
        .with("objects/test/wear_spec.dds", &black);
    check_mask_samples(&model, &loader, &[(NAME, [0.0, 0.0, 1.0])])?;
    assert_eq!(loader.calls().len(), 3);
    Ok(())
}

#[test]
fn a_dark_unpainted_metal_can_get_its_only_colour_from_specular() -> TestResult {
    let panel = |diffuse, specular| {
        TestMtlMaterial::new(NAME)
            .shader("Illum")
            .string_gen_mask("%NORMAL_MAP%SPECULAR_MAP")
            .diffuse([diffuse; 3])
            .specular(specular)
            .texture("TexSlot4", SPECULAR)
    };
    let model = colour_samples::unlayered(panel(0.017, [1.0; 3]))?;
    let tile = layer_textures::uniform([0, 255, 0, 255])?;
    let loader = Stub::default().sized().with(SPECULAR, &tile);
    check_mask_samples(&model, &loader, &[(NAME, [0.0, 1.0, 0.0])])?;
    let options = GlbOptions::default().with_colour_samples();
    for control in [
        panel(0.45, [1.0; 3]),
        panel(0.017, [0.8, 0.6, 0.4]),
        panel(0.017, [1.0; 3]).alpha_test(0.4),
    ] {
        let model = colour_samples::unlayered(control)?;
        let loader = Stub::default().sized().with(SPECULAR, &tile);
        colour_samples::colours(&model, &options, &loader)?;
        assert_eq!(loader.calls().len(), 0, "protected surface read a map");
    }
    Ok(())
}

#[test]
fn rgb_only_primary_layers_keep_the_whole_diffuse_colour_at_each_cutoff() -> TestResult {
    let source = LoadedTexture::new(layer_textures::image(PIXELS)?.image, false);
    let mean = [p4kx_model::srgb8_to_linear(128) / 4.0, 0.5, 0.25];
    check_panels(&source, mean, mean)
}

#[test]
fn a_reflection_cannot_replace_missing_or_empty_primary_rgb() -> TestResult {
    let [_, _, metal, _] = panels()?;
    let reflection = layer_textures::uniform([0, 255, 0, 255])?;
    let empty = LoadedTexture::new(RgbaImage::new(0, 0, Vec::new())?, false);
    let loader = || Stub::default().sized().with(SPECULAR, &reflection);
    for source in [loader(), loader().with(DIFFUSE, &empty)] {
        check_mask_samples(&metal, &source, &[(NAME, [1.0; 3]), (SOLID, [1.0; 3])])?;
    }
    Ok(())
}

#[test]
fn a_channel_without_declared_opacity_keeps_the_flat_colour() -> TestResult {
    let source =
        layer_textures::image(PIXELS)?.with_dds_alpha(DdsAlphaAssociation::Straight, false);
    check_panels(&source, [1.0; 3], [1.0; 3])
}

#[test]
fn no_covered_texels_leave_the_plain_colour_for_that_slot() -> TestResult {
    let source = layer_textures::uniform([0, 255, 0, 254])?
        .with_dds_alpha(DdsAlphaAssociation::Straight, true);
    check_panels(&source, [0.0, 1.0, 0.0], [1.0; 3])
}

fn masked_layer(parent: TestMtlMaterial, child: &TestMtlMaterial) -> Result<Model, Box<dyn Error>> {
    let mut model = scene_support::read_cube()?;
    let files = vec![("layers/primary", TestMtl::single(child).cryxml())];
    model.materials =
        layer_textures::status(&super::cube_materials(parent.alpha_test(0.01)), files);
    Ok(model)
}

#[test]
fn cutout_with_neutral_reflection_samples_the_masked_layer_bake() -> TestResult {
    let child = TestMtlMaterial::new("crosshatch")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.51; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    let model = masked_layer(super::parent("HardSurface", FLAG), &child)?;
    let transparent = [255, 0, 0, 0];
    let blue = [0, 0, 255, 255];
    let image = layer_textures::image([transparent, blue, transparent, blue])?
        .with_dds_alpha(DdsAlphaAssociation::Straight, true);
    let dark = layer_textures::uniform(layer_textures::grey(0))?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &image)
        .with(SPECULAR, &dark);
    check_mask_samples(&model, &loader, &[(NAME, [0.0, 0.0, 1.0])])?;
    assert_eq!(loader.calls().len(), 2);
    Ok(())
}

#[test]
fn masked_diffuse_uses_the_effective_neutral_metal_fallback() -> TestResult {
    let panel = super::parent("HardSurface", "%PARALLAX_OCCLUSION_MAPPING");
    let child = TestMtlMaterial::new("girder")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.82; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    let model = masked_layer(panel, &child)?;
    let covered = [0, 0, 255, 255];
    let hole = [255, 0, 0, 0];
    let image = layer_textures::image([covered, hole, hole, covered])?
        .with_dds_alpha(DdsAlphaAssociation::Straight, true);
    let loader = Stub::default().sized().with(DIFFUSE, &image);
    check_mask_samples(&model, &loader, &[(NAME, [0.0, 0.0, 1.0])])?;
    assert_eq!(loader.calls(), [(DIFFUSE.to_owned(), 4)]);
    Ok(())
}

#[test]
fn bare_metal_with_an_alpha_test_uses_reflection_rgb_without_cutting_it_out() -> TestResult {
    let child = TestMtlMaterial::new("trim")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", SPECULAR);
    let image = layer_textures::uniform([0, 255, 0, 0])?
        .with_dds_alpha(DdsAlphaAssociation::Straight, false);
    let hard = super::parent("HardSurface", FLAG);
    let masked = super::parent("HardSurface", FLAG).texture("TexSlot8", "hull_blend.dds");
    for (parent, expected) in [(hard, [0.0, 1.0, 0.0]), (masked, [1.0; 3])] {
        let model = masked_layer(parent, &child)?;
        let loader = Stub::default().sized().with(SPECULAR, &image);
        check_mask_samples(&model, &loader, &[(NAME, expected)])?;
    }
    Ok(())
}

#[test]
fn an_explicitly_unmasked_diffuse_uses_rgb_unless_opacity_is_declared() -> TestResult {
    let path = "objects/test/internal_diff-no-mask.dds";
    let panel = colour_samples::panel(path).alpha_test(0.5);
    let model = colour_samples::unlayered(panel)?;
    let visible = [255, 0, 0, 255];
    let hidden = [0, 0, 255, 0];
    for (opacity, expected) in [(true, [1.0, 0.0, 0.0]), (false, [0.5, 0.0, 0.5])] {
        let image = layer_textures::image([visible, hidden, hidden, visible])?
            .with_dds_alpha(DdsAlphaAssociation::Straight, opacity);
        let loader = Stub::default().sized().with(path, &image);
        check_mask_samples(&model, &loader, &[(NAME, expected)])?;
    }
    Ok(())
}
