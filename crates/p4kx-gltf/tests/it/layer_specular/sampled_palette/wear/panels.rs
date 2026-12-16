// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks palette interactions between tiled hull paint and weathering.

use super::{PAINT, check_diffuse_read, colour, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_specular::{DIFFUSE, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support;
use crate::textures::support::Stub;
use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;

const NORMAL: &str = "%MACRO_NORMAL_MAP%USE_DAMAGE_MAP%WEAR_LAYER";
const PARALLAX: &str = "%PARALLAX_OCCLUSION_MAPPING%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER";
const OTHER: &str = "objects/test/wear_diff.dds";

fn tile(image: &str) -> TestMtlMaterial {
    dielectric_layer("panel")
        .texture("TexSlot1", image)
        .texture("TexSlot2", "objects/test/coat_ddna.dds")
        .texture("TexSlot7", "objects/test/paint_detail.dds")
        .texture("TexSlot8", "objects/test/dust_blend.dds")
}

fn layered(slot: &str, image: &str) -> MaterialStatus {
    let parent = shared_tile_panel(slot, "0.1")
        .string_gen_mask(NORMAL)
        .texture("TexSlot3", "objects/test/macro_ddna.dds");
    panel_status(parent, &tile(DIFFUSE), &tile(image))
}

fn weathering(slot: &str, weight: &str) -> MaterialStatus {
    let parent = shared_tile_panel(slot, weight).string_gen_mask(PARALLAX);
    let wear = dielectric_layer("weathering")
        .texture("TexSlot1", OTHER)
        .texture("TexSlot2", "objects/test/wear_ddna.dds")
        .texture("TexSlot8", "objects/test/rust_blend.dds");
    panel_status(parent, &tile(DIFFUSE), &wear)
}

fn top_coat(name: &str, weight: &str, slot: &str) -> TestMtlMaterial {
    let flag = name.to_ascii_uppercase();
    crate::layer_specular::preview::painted_hull()
        .string_gen_mask(&format!(
            "%VERTCOLORS%USE_DAMAGE_MAP%{flag}_LAYER%USE_DETAIL_MAPS"
        ))
        .public_param("WearBlendBase", weight)
        .layer_with(&[
            ("Name", name),
            ("Path", "layers/weathering.mtl"),
            ("PaletteTint", slot),
        ])
}

fn overlay(panel: TestMtlMaterial, mapped: bool) -> MaterialStatus {
    let coat = |name| {
        dielectric_layer(name)
            .texture("TexSlot2", "objects/test/coat_ddna.dds")
            .texture("TexSlot8", "objects/test/wear_blend.dds")
    };
    let mut primary = coat("paint");
    if mapped {
        primary = primary.texture("TexSlot1", DIFFUSE);
    }
    let top = coat("secondary").texture("TexSlot1", OTHER);
    panel_status(panel, &primary, &top)
}

#[test]
fn overlays_keep_their_share_over_tiled_and_solid_paint() -> TestResult {
    let unbound = Some([0.1875, 0.375, 0.8125]);
    let tinted = Some([0.1875, 0.375, 0.75]);
    let secondary = |slot| top_coat("Secondary", "0.25", slot);
    let coat =
        |slot| secondary(slot).string_gen_mask("%VERTCOLORS%SECONDARY_LAYER%USE_DETAIL_MAPS");
    for (parent, mapped, expected) in [
        (secondary("0"), true, Some([0.1875, 0.0, 0.25])),
        (secondary("0"), false, unbound),
        (secondary("2"), false, tinted),
        (coat("1"), false, tinted),
        (coat("2"), false, None),
        (top_coat("Wear", "0.25", "0"), false, unbound),
        (top_coat("Secondary", "bad", "0"), true, None),
        (secondary("2"), true, None),
    ] {
        let status = overlay(parent, mapped);
        check_overlay(&status, mapped, expected)?;
    }
    Ok(())
}

const MACRO_FLAGS: &str =
    "%MACRO_NORMAL_MAP%MACRO_AO_MAP%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%USE_DETAIL_MAPS";

pub(super) fn macro_panel(base: &str, wear: &str, weight: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask(MACRO_FLAGS)
        .texture("TexSlot1", "objects/test/shading_diff.tif")
        .texture("TexSlot3", "objects/test/parent_ddna.tif")
        .public_param("WearBlendBase", weight)
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", base),
            ("TintColor", "0.5,0.5,0.5"),
        ])
        .layer_with(&[
            ("Name", "Wear"),
            ("Path", "layers/weathering.mtl"),
            ("PaletteTint", wear),
            ("TintColor", "0.25,0.25,0.25"),
        ])
}

#[test]
fn two_palette_coats_keep_the_reflection_and_the_surface_opacity() -> TestResult {
    let model = scene_support::read_cube()?;
    let bright = TintEntry {
        tint: [0.02; 3],
        specular: [0.09, 0.06, 0.03],
        ..PAINT
    };
    let dark = TintEntry {
        tint: [0.01; 3],
        specular: [0.04; 3],
        ..PAINT
    };
    let palette = TintPalette::new("paint", [bright, dark, PAINT], [1.0; 3]);
    for (slot, weight, resolved) in [
        ("2", "0.5", true),
        ("0", "0.5", false),
        ("2", "invalid", false),
    ] {
        let panel = macro_panel("1", slot, weight)
            .string_gen_mask(&format!("{MACRO_FLAGS}%IRIDESCENCE"))
            .opacity(0.8);
        let status = panel_status(panel, &tile(DIFFUSE), &tile(OTHER));
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("paint", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default();
        let options = GlbOptions::default();
        let (original, _) = scene_support::write(&scene, &options, &loader)?;
        let (sampled, _) = scene_support::write(&scene, &options.with_colour_samples(), &loader)?;
        let before = colour(&original, NAME)?;
        let expected = if resolved {
            [0.05, 0.035, 0.02]
        } else {
            before
        };
        let actual = colour(&sampled, NAME)?;
        assert!(
            scene_support::close(actual, expected),
            "{actual:?} expected {expected:?}"
        );
        let after = support::material(&sampled, NAME)?;
        assert_eq!(
            after.alpha_mode(),
            support::material(&original, NAME)?.alpha_mode()
        );
        assert_eq!(
            after.pbr_metallic_roughness().base_color_factor()[3].to_bits(),
            0.8_f32.to_bits()
        );
        assert!(loader.calls().is_empty(), "palette colour needs no images");
    }
    Ok(())
}

#[test]
fn matched_and_local_finishes_keep_both_colour_tiles() -> TestResult {
    check_overlay(&weathering("2", "0.5"), true, Some([0.125, 0.0, 0.375]))?;
    let macro_pair = macro_panel("1", "0", "0.5");
    let three = |slot| {
        top_coat("Secondary", "0.5", slot)
            .string_gen_mask(
                "%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER%WEAR_LAYER%USE_DETAIL_MAPS",
            )
            .layer_with(&[
                ("Name", "Wear"),
                ("Path", "layers/weathering.mtl"),
                ("PaletteTint", "0"),
            ])
    };
    for (panel, expected) in [
        (macro_pair.clone(), Some([0.125, 0.0, 0.125])),
        (macro_panel("0", "0", "0.5"), Some([0.25, 0.0, 0.125])),
        (macro_panel("invalid", "0", "0.5"), None),
        (macro_pair.alpha_test(0.5), None),
        (three("1"), Some([0.125, 0.0, 0.4375])),
        (three("2"), None),
    ] {
        let status = panel_status(panel, &tile(DIFFUSE), &tile(OTHER));
        check_overlay(&status, true, expected)?;
    }
    Ok(())
}

fn check_overlay(status: &MaterialStatus, mapped: bool, expected: Option<[f32; 3]>) -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = palette();
    let red = layer_textures::uniform([255, 0, 0, 255])?;
    let blue = layer_textures::uniform([0, 0, 255, 255])?;
    let part = ScenePart::new(&model, status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &red)
        .with(OTHER, &blue);
    let options = GlbOptions::default().with_colour_samples();
    let (glb, summary) = scene_support::write(&scene, &options, &loader)?;
    assert_eq!(summary.textures, 0, "colour export");
    if let Some(expected) = expected {
        let actual = colour(&glb, NAME)?;
        assert!(
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() < 0.005),
            "{mapped}: {actual:?}"
        );
        assert_eq!(
            loader.calls().len(),
            1 + usize::from(mapped),
            "unique images"
        );
    } else {
        assert!(loader.calls().is_empty(), "ambiguous overlay");
    }
    Ok(())
}

fn palette() -> TintPalette {
    let dark = TintEntry {
        tint: [0.02; 3],
        ..PAINT
    };
    TintPalette::new("paint", [PAINT, PAINT, dark], [1.0; 3])
}

fn shaded_stencil() -> TestMtlMaterial {
    stencil("1,1,1")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER%STENCIL_MAP%IRIDESCENCE%MACRO_AO_MAP%MACRO_NORMAL_MAP")
        .texture("TexSlot1", "objects/test/shading_diff.tif")
        .texture("TexSlot3", "objects/test/shading_ddna.tif")
}

fn stencil(colour: &str) -> TestMtlMaterial {
    top_coat("Secondary", "0", "2")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER%STENCIL_MAP%IRIDESCENCE")
        .texture("TexSlot7", "objects/test/finish_diff.dds")
        .public_param("StencilDiffuseColor", "1,1,1")
        .public_param("StencilDiffuseColor2", colour)
        .public_param("StencilDiffuseColor3", "1,1,1")
}

const REFLECTIVE: TintEntry = TintEntry {
    tint: [0.107; 3],
    specular: [0.195, 0.305, 0.242],
    ..PAINT
};

const SHADING: &str = "objects/test/shading_diff.dds";

fn occluded_reflection(slot: &str) -> TestMtlMaterial {
    shared_tile_panel(slot, "0.25")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%MACRO_AO_MAP")
        .texture("TexSlot1", SHADING)
}

#[test]
fn shared_reflection_uses_only_the_macro_image_and_survives_its_absence() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("paint", [REFLECTIVE; 3], [1.0; 3]);
    let status = panel_status(
        occluded_reflection("1"),
        &tile(DIFFUSE),
        &tile(OTHER).diffuse([0.75; 3]),
    );
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let image = layer_textures::uniform([0, 255, 255, 255])?;
    let options = GlbOptions::default().with_colour_samples();
    for (loader, expected) in [
        (Stub::default(), REFLECTIVE.specular),
        (
            Stub::default().sized().with(SHADING, &image),
            [0.0, 0.305, 0.242],
        ),
    ] {
        let (glb, _) = scene_support::write(&scene, &options, &loader)?;
        let value = colour(&glb, NAME)?;
        assert!(scene_support::close(value, expected), "{value:?}");
        assert!(matches!(loader.calls().as_slice(), [(path, 8)] if path == SHADING));
    }
    Ok(())
}

#[test]
fn matching_palette_reflections_survive_weathering_with_different_tiles() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("paint", [REFLECTIVE; 3], [1.0; 3]);
    let plain = top_coat("Secondary", "0", "2");
    let duplicate = stencil("1,1,1").texture("TexSlot7", "other_diff.tif");
    for (parent, reflected) in [
        (shared_tile_panel("1", "0.18"), true),
        (shared_tile_panel("1", "0"), true),
        (shared_tile_panel("1", "bad"), false),
        (shared_tile_panel("2", "0.18"), false),
        (plain.clone(), true),
        (top_coat("Wear", "0", "0"), true),
        (top_coat("Secondary", "invalid", "2"), false),
        (top_coat("Wear", "0", "invalid"), false),
        (plain.clone().opacity(0.5), false),
        (plain.texture("TexSlot1", "unrelated_diff.dds"), false),
        (occluded_reflection("2"), false),
        (stencil("1,1,1"), true),
        (shaded_stencil(), true),
        (stencil("1,0,0"), false),
        (duplicate, false),
        (super::mixed::parallax_stencil(), true),
    ] {
        let wear = tile(OTHER).diffuse([0.75; 3]);
        let status = panel_status(parent, &tile(DIFFUSE), &wear);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default();
        let options = GlbOptions::default();
        let (original, _) = scene_support::write(&scene, &options, &loader)?;
        let (sampled, _) = scene_support::write(&scene, &options.with_colour_samples(), &loader)?;
        let expected = if reflected {
            REFLECTIVE.specular
        } else {
            colour(&original, NAME)?
        };
        let actual = colour(&sampled, NAME)?;
        assert!(
            scene_support::close(actual, expected),
            "reflection {reflected}: {actual:?}"
        );
        assert!(loader.calls().is_empty(), "constant palette reflection");
    }
    Ok(())
}

#[test]
fn identical_active_colours_or_zero_wear_need_one_diffuse_image() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = palette();
    let red = layer_textures::uniform([255, 0, 0, 255])?;
    for status in [layered("1", DIFFUSE), weathering("3", "0")] {
        let base = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(base).ok_or("paint")?;
        assert!(p4kx_gltf::preview_needs_sample(&paint));
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(DIFFUSE, &red);
        let (glb, _) = scene_support::write(
            &scene,
            &GlbOptions::default().with_colour_samples(),
            &loader,
        )?;
        check_diffuse_read(&loader);
        let [red, green, blue] = colour(&glb, NAME)?;
        assert!((red - PAINT.tint[0]).abs() < 0.005);
        assert_eq!([green, blue], [0.0; 2]);
    }
    Ok(())
}

#[test]
fn active_conflicting_bindings_and_malformed_weights_are_not_flattened() -> TestResult {
    for status in [
        layered("2", DIFFUSE),
        layered("1", OTHER),
        weathering("3", "0.1"),
        weathering("3", "invalid"),
        weathering("0", "0"),
    ] {
        let base = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette().apply(base).ok_or("paint")?;
        assert!(!p4kx_gltf::preview_needs_sample(&paint));
    }
    Ok(())
}
