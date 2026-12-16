// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks single-coat paint with auxiliary maps.

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{NEUTRAL, PAINT, REFLECTION, check_diffuse_read, colour};
use crate::layer_specular::{self, DIFFUSE, NAME, cube_materials, preview};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

const FLAGS: &str = "%VERTCOLORS%USE_DAMAGE_MAP%USE_DETAIL_MAPS";

fn check_missing_reflection(parent: TestMtlMaterial) -> TestResult {
    let model = scene_support::read_cube()?;
    let tint = p4kx_model::srgb8_to_linear(64);
    let status = layer_textures::status(
        &cube_materials(parent),
        layer_specular::layer_files("Layer", "TexSlot6", REFLECTION, tint),
    );
    let palette = TintPalette::new("finish", [NEUTRAL; 3], [1.0; 3]);
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let painted = palette.apply(material);
    let surface = painted.as_ref().unwrap_or(material);
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([255, 0, 0, 255])?);
    let mut scene = Scene::new();
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;

    let (glb, _) = scene_support::write(&scene, &support::textured(), &loader)?;
    let base = layer_textures::base_of(&glb, NAME)?;
    let red = [64, 0, 0, 255];
    assert!(
        support::near(base.pixel(0, 0), red),
        "textured GLB: {:?}",
        base.pixel(0, 0)
    );
    let image = p4kx_gltf::layered_base_texture(surface, &loader, 0).ok_or("preview")?;
    let pixel = image.image.pixels().first_chunk::<4>().copied();
    assert!(support::near(pixel, red), "preview pixel {pixel:?}");
    let factor = p4kx_gltf::preview_base(surface, false).0;
    assert!(
        scene_support::close(factor, [tint; 3]),
        "flat preview {factor:?}"
    );

    let flat = GlbOptions::default();
    let (glb, _) = scene_support::write(&scene, &flat, &loader)?;
    let base = colour(&glb, NAME)?;
    assert!(scene_support::close(base, [tint; 3]), "flat GLB {base:?}");
    let (sampled, _) = scene_support::write(&scene, &flat.with_colour_samples(), &loader)?;
    let sample = colour(&sampled, NAME)?;
    assert!(
        scene_support::close(sample, [tint, 0.0, 0.0]),
        "GLB sample {sample:?}"
    );
    Ok(())
}

#[test]
fn neutral_palette_preserves_dark_diffuse_on_missing_reflection() -> TestResult {
    check_missing_reflection(preview::painted_hull())
}

#[test]
fn disabled_wear_preserves_dark_diffuse_on_missing_reflection() -> TestResult {
    let parent = layer_specular::parent("HardSurface", "%USE_SPECULAR_MAPS%WEAR_LAYER")
        .public_param("WearBlendBase", "0")
        .layer_with(&[("Name", "Wear"), ("Path", "layers/primary.mtl")]);
    check_missing_reflection(parent)
}

fn panel() -> TestMtlMaterial {
    preview::painted_hull().string_gen_mask(FLAGS)
}

fn tile() -> TestMtlMaterial {
    panel_tile("objects/test/grime.dds")
}

fn base_tile() -> TestMtlMaterial {
    TestMtlMaterial::new("base")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.03; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds")
}

fn panel_tile(auxiliary: &str) -> TestMtlMaterial {
    base_tile()
        .texture("TexSlot7", "objects/test/weave_udm.dds")
        .texture("TexSlot8", auxiliary)
}

fn status(parent: TestMtlMaterial, layer: &TestMtlMaterial) -> MaterialStatus {
    layer_textures::status(
        &cube_materials(parent),
        vec![("layers/primary", TestMtl::single(layer).cryxml())],
    )
}

#[test]
fn single_paint_multiplies_only_the_active_image_by_its_palette() -> TestResult {
    check_single_paint(panel(), &tile())
}

#[test]
fn single_paint_ignores_a_blend_image_without_another_layer() -> TestResult {
    check_single_paint(panel(), &panel_tile("objects/test/dust_blend.dds"))
}

#[test]
fn single_paint_without_detail_keeps_its_colour_tile() -> TestResult {
    let tile = base_tile().texture("TexSlot8", "objects/test/grime.dds");
    check_single_paint(panel().string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP"), &tile)
}

fn relief_panel() -> TestMtlMaterial {
    panel()
        .string_gen_mask(
            "%MACRO_NORMAL_MAP%VERTCOLORS%MACRO_HEIGHT_MAP%USE_DAMAGE_MAP%TERRAIN_BLENDING",
        )
        .texture("TexSlot3", "objects/test/panel_ddna.tif")
        .texture("TexSlot6", "objects/test/scratches_detail.tif")
}

#[test]
fn single_paint_keeps_the_tile_under_normal_and_height_maps() -> TestResult {
    let coat =
        panel_tile("objects/test/dust_blend.dds").texture("TexSlot6", "objects/test/grime.dds");
    check_single_paint(relief_panel(), &coat)
}

fn check_single_paint(parent: TestMtlMaterial, tile: &TestMtlMaterial) -> TestResult {
    check_single_entry(parent, tile, PAINT)
}

fn check_single_entry(
    parent: TestMtlMaterial,
    tile: &TestMtlMaterial,
    entry: TintEntry,
) -> TestResult {
    let model = scene_support::read_cube()?;
    let status = status(parent, tile);
    let palette = TintPalette::new("finish", [entry; 3], [1.0; 3]);
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let paint = palette.apply(material).ok_or("palette")?;
    assert!(
        !paint.reads_vertex_colours(),
        "a single coat has no vertex blend"
    );
    assert!(
        p4kx_gltf::preview_needs_sample(&paint),
        "single paint should read the colour tile"
    );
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
    assert!(
        (green - PAINT.tint[1]).abs() < 0.005,
        "unexpected tinted green {green}"
    );
    assert_eq!([red, blue], [0.0; 2], "only the green channel has coverage");
    let (missing, _) = scene_support::write(&scene, &options, &Stub::default())?;
    assert_eq!(
        colour(&missing, NAME)?,
        PAINT.tint,
        "an absent tile preserves the paint tint"
    );
    let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
    let pixel = layer_textures::base_of(&textured, NAME)?.pixel(0, 0);
    let baked = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("tile")?;
    assert_eq!(
        baked.image.pixels().first_chunk::<4>(),
        pixel.as_ref(),
        "the exported pixel should match the preview"
    );
    Ok(())
}

#[test]
fn the_single_diffuse_tile_survives_a_secondary_use_as_reflection() -> TestResult {
    let flags = "%VERTCOLORS%USE_DAMAGE_MAP%PARALLAX_OCCLUSION_MAPPING%USE_SPECULAR_MAPS";
    let surface = panel_tile("objects/test/coat_blend.dds")
        .texture("TexSlot3", "objects/test/coat_displ.dds")
        .texture("TexSlot6", DIFFUSE);
    check_single_paint(panel().string_gen_mask(flags), &surface)
}

#[test]
fn a_coloured_highlight_leaves_the_diffuse_tile_active() -> TestResult {
    let entry = TintEntry {
        specular: [0.33, 0.09, 0.0],
        ..PAINT
    };
    check_single_entry(panel(), &tile(), entry)
}

#[test]
fn other_surface_inputs_keep_the_palette_fallback() -> TestResult {
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    for (parent, layer) in [
        (relief_panel().texture("TexSlot1", DIFFUSE), tile()),
        (relief_panel(), tile().texture("TexSlot6", REFLECTION)),
        (panel().alpha_test(0.25), tile()),
        (panel().texture("TexSlot1", DIFFUSE), tile()),
        (panel().string_gen_mask("%VERTCOLORS"), tile()),
        (
            panel().string_gen_mask(&format!("{FLAGS}%WEAR_LAYER")),
            tile(),
        ),
        (panel(), tile().texture("TexSlot6", REFLECTION)),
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
