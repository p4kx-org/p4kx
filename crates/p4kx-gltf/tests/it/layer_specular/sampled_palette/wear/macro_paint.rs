// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests the macro colour multiplier over mixed paint and wear.

use super::{PAINT, colour, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_specular::{DIFFUSE, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};
use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::TestMtlMaterial;

pub(super) const MACRO: &str = "objects/test/macro_diff.dds";
pub(super) const OCCLUSION: &str = "objects/test/panel_ao.dds";
pub(super) const WORN: &str = "objects/test/wear_diff.dds";
const FLAGS: &str =
    "%MACRO_NORMAL_MAP%MACRO_AO_MAP%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%USE_DETAIL_MAPS";

fn status(binding: &str, weight: &str, flags: &str) -> MaterialStatus {
    let mut material = shared_tile_panel(binding, weight).string_gen_mask(flags);
    if flags.contains("%MACRO_AO_MAP") {
        material = material
            .texture("TexSlot1", MACRO)
            .public_param("MacroTiling", "0.5");
    }
    if flags.contains("%MACRO_NORMAL_MAP") {
        material = material.texture("TexSlot3", "objects/test/macro_ddn.dds");
    }
    let primary = dielectric_layer("base")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds")
        .texture("TexSlot7", "objects/test/base_detail.dds")
        .texture("TexSlot8", "objects/test/base_blend.dds");
    let wear = dielectric_layer("weathering")
        .diffuse([0.5; 3])
        .texture("TexSlot1", WORN)
        .texture("TexSlot2", "objects/test/wear_ddna.dds");
    panel_status(material, &primary, &wear)
}

#[test]
fn the_macro_image_modulates_the_complete_blend_once() -> TestResult {
    check_macro_paint("0", "0.25", PAINT, [0.1875, 0.125], 3)?;
    let metal = TintEntry {
        tint: [0.0; 3],
        specular: [0.325; 3],
        ..PAINT
    };
    check_macro_paint("0", "0.25", metal, [0.121_875, 0.246_875], 3)
}

#[test]
fn the_macro_image_shades_each_active_tile_of_one_palette() -> TestResult {
    check_macro_paint("1", "0", PAINT, [0.25, 0.0], 2)?;
    check_macro_paint("1", "0.25", PAINT, [0.1875, 0.09375], 3)
}

fn check_macro_paint(
    binding: &str,
    weight: &str,
    entry: TintEntry,
    [red, blue]: [f32; 2],
    calls: usize,
) -> TestResult {
    check_tiles(
        &status(binding, weight, FLAGS),
        entry,
        [red, 0.0, blue],
        calls,
    )
}

#[test]
fn a_palette_scales_the_active_tiles_with_or_without_parent_maps() -> TestResult {
    const LOCAL: &str = "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER";
    check_tiles(
        &status("1", "0.25", LOCAL),
        PAINT,
        [0.1875, 0.4375, 0.09375],
        2,
    )?;
    check_tiles(&status("2", "0", LOCAL), PAINT, [0.25, 0.5, 0.0], 1)?;
    check_tiles(
        &status("0", "0", "%MACRO_AO_MAP%WEAR_LAYER"),
        PAINT,
        [0.25, 0.0, 0.0],
        2,
    )
}

#[test]
fn a_single_palette_layer_samples_its_tile_and_macro_without_wear() -> TestResult {
    check_single_macro(MACRO)
}

#[test]
fn single_paint_samples_a_dedicated_occlusion_image() -> TestResult {
    check_single_macro(OCCLUSION)
}

fn check_single_macro(source: &str) -> TestResult {
    let parent = crate::layer_specular::preview::painted_hull()
        .string_gen_mask(
            "%MACRO_AO_MAP%MACRO_NORMAL_MAP%VERTCOLORS%USE_DAMAGE_MAP%USE_SPECULAR_MAPS",
        )
        .texture("TexSlot1", source)
        .texture("TexSlot3", "objects/test/macro_ddn.dds");
    let tile = dielectric_layer("base")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds")
        .texture("TexSlot6", "objects/test/paint_spec.dds");
    check_tiles(
        &panel_status(parent, &tile, &tile),
        PAINT,
        [0.25, 0.0, 0.0],
        2,
    )
}

#[test]
fn a_single_colour_image_modulates_only_its_share_of_a_painted_panel() -> TestResult {
    const LOCAL: &str = "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER";
    let parent = shared_tile_panel("1", "0.25").string_gen_mask(LOCAL);
    let base = dielectric_layer("base")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds");
    let dark = dielectric_layer("wear")
        .diffuse([0.0; 3])
        .texture("TexSlot2", "objects/test/wear_ddna.dds");
    check_tiles(
        &panel_status(parent, &base, &dark),
        PAINT,
        [0.1875, 0.375, 0.0],
        1,
    )
}

#[test]
fn a_single_colour_image_on_wear_keeps_the_solid_paint_underneath() -> TestResult {
    let parent = shared_tile_panel("0", "0.25")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%MACRO_AO_MAP")
        .texture("TexSlot1", MACRO);
    let base = dielectric_layer("base")
        .texture("TexSlot2", "objects/test/base_ddna.dds")
        .texture("TexSlot8", "objects/test/base_blend.dds");
    let worn = dielectric_layer("wear")
        .diffuse([0.5; 3])
        .texture("TexSlot1", WORN)
        .texture("TexSlot2", "objects/test/wear_ddna.dds")
        .texture("TexSlot6", "objects/test/dust_blend.dds")
        .texture("TexSlot8", "objects/test/wear_blend.dds");
    check_tiles(
        &panel_status(parent, &base, &worn),
        PAINT,
        [0.1875, 0.0, 0.6875],
        2,
    )
}

pub(super) fn check_tiles(
    status: &MaterialStatus,
    entry: TintEntry,
    expected: [f32; 3],
    calls: usize,
) -> TestResult {
    let palette = TintPalette::new("finish", [entry; 3], [1.0; 3]);
    check_palette(status, &palette, expected, calls)
}

pub(super) fn check_palette(
    status: &MaterialStatus,
    palette: &TintPalette,
    expected: [f32; 3],
    calls: usize,
) -> TestResult {
    let model = scene_support::read_cube()?;
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let macro_image = layer_textures::uniform([255, 0, 255, 255])?;
    let tile = layer_textures::uniform([255, 255, 0, 255])?;
    let wear = layer_textures::uniform([0, 255, 255, 255])?;
    let paint = palette.apply(material).ok_or("palette")?;
    assert!(
        p4kx_gltf::preview_needs_sample(&paint),
        "active tiles require a sample"
    );
    let part = ScenePart::new(&model, status).with_palette(palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let loader = Stub::default()
        .sized()
        .with(MACRO, &macro_image)
        .with(OCCLUSION, &macro_image)
        .with(DIFFUSE, &tile)
        .with(WORN, &wear);
    let options = GlbOptions::default().with_colour_samples();
    let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
    let value = colour(&sampled, NAME)?;
    assert!(
        value
            .into_iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.005),
        "{expected:?} {value:?}"
    );
    assert_eq!(
        loader.calls().len(),
        calls,
        "one read per active colour source"
    );
    let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
    let pixel = layer_textures::base_of(&textured, NAME)?.pixel(0, 0);
    let baked = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("paint")?;
    assert_eq!(
        baked.image.pixels().first_chunk::<4>(),
        pixel.as_ref(),
        "preview and texture export"
    );
    Ok(())
}

fn decorated_panel(parent: TestMtlMaterial) -> MaterialStatus {
    let primary = dielectric_layer("base")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds")
        .texture("TexSlot8", "objects/test/base_blend.dds");
    let weathering = dielectric_layer("wear")
        .texture("TexSlot1", WORN)
        .texture("TexSlot2", "objects/test/wear_ddna.dds")
        .texture("TexSlot8", "objects/test/wear_blend.dds");
    panel_status(parent, &primary, &weathering)
}

fn decorated(extra: &str) -> TestMtlMaterial {
    shared_tile_panel("1", "0")
        .string_gen_mask(&format!(
            "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%MACRO_AO_MAP{extra}"
        ))
        .texture("TexSlot1", MACRO)
}

#[test]
fn separate_uv_and_finish_inputs_leave_the_shaded_paint_underneath() -> TestResult {
    for parent in [
        decorated("%STENCIL_MAP%USE_SPECULAR_MAPS")
            .public_param("UseUV2ForStencil", "1")
            .texture("TexSlot7", "objects/test/stencil_mask.dds"),
        decorated("%IRIDESCENCE%USE_DETAIL_MAPS").texture("TexSlot10", "objects/test/gradient.dds"),
        decorated("%STENCIL_MAP%STENCIL_AS_STICKER")
            .texture("TexSlot7", "objects/test/pattern_displ.dds"),
    ] {
        check_tiles(&decorated_panel(parent), PAINT, [0.25, 0.0, 0.0], 2)?;
    }
    Ok(())
}

#[test]
fn unresolved_coverage_or_an_extra_image_cannot_authorise_sampling() -> TestResult {
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let stencil = || decorated("%STENCIL_MAP").texture("TexSlot7", "objects/test/camo_mask.dds");
    for parent in [
        stencil(),
        stencil().public_param("UseUV2ForStencil", "invalid"),
        stencil().public_param("UseUV2ForStencil", "0"),
        stencil()
            .public_param("UseUV2ForStencil", "1")
            .alpha_test(0.5),
        decorated("%STENCIL_MAP").public_param("UseUV2ForStencil", "1"),
        decorated("%STENCIL_MAP%STENCIL_AS_STICKER")
            .texture("TexSlot7", "objects/test/sticker_mask.dds"),
        decorated("%IRIDESCENCE").texture("TexSlot1", WORN),
        decorated("%IRIDESCENCE").texture("TexSlot10", "$runtime"),
        decorated("%IRIDESCENCE").texture("TexSlot10", "objects/test/extra_blend.dds"),
        decorated("%IRIDESCENCE").texture("TexSlot8", "objects/test/extra_blend.dds"),
    ] {
        let status = decorated_panel(parent);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("palette")?;
        assert!(!p4kx_gltf::preview_needs_sample(&paint), "{paint:?}");
    }
    Ok(())
}

#[test]
fn a_secondary_palette_or_an_unknown_blend_keeps_its_own_colour() -> TestResult {
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    for (binding, weight, flags) in [
        ("2", "0.25", FLAGS),
        ("0", "0.25", "%MACRO_AO_MAP%VERTCOLORS%WEAR_LAYER"),
        ("0", "0.25", &format!("{FLAGS}%STENCIL_MAP")),
        ("0", "broken", FLAGS),
    ] {
        let status = status(binding, weight, flags);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("palette")?;
        assert!(!p4kx_gltf::preview_needs_sample(&paint));
    }
    Ok(())
}
