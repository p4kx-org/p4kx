// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks how wear strength and palette bindings affect diffuse sampling.

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{NEUTRAL, PAINT, check_diffuse_read, colour};
use crate::layer_specular::{DIFFUSE, NAME, cube_materials, preview};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

mod bindings;
mod coats;
mod macro_paint;
mod mixed;
mod panels;
mod parallax;
mod reflected_wear;
mod vertex_weights;

fn dielectric_layer(name: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(name)
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
}

fn shared_tile_panel(binding: &str, weight: &str) -> TestMtlMaterial {
    preview::painted_hull()
        .string_gen_mask("%VERTCOLORS%WEAR_LAYER")
        .public_param("WearBlendBase", weight)
        .layer_with(&[
            ("Name", "Wear"),
            ("Path", "layers/weathering.mtl"),
            ("PaletteTint", binding),
        ])
}

fn tiled_status(binding: &str, weight: &str, image_path: &str) -> MaterialStatus {
    let tile = dielectric_layer("base").texture("TexSlot1", DIFFUSE);
    let wear = dielectric_layer("weathering").texture("TexSlot1", image_path);
    panel_status(shared_tile_panel(binding, weight), &tile, &wear)
}

fn panel_status(
    parent: TestMtlMaterial,
    tile: &TestMtlMaterial,
    wear: &TestMtlMaterial,
) -> MaterialStatus {
    layer_textures::status(
        &cube_materials(parent),
        vec![
            ("layers/primary", TestMtl::single(tile).cryxml()),
            ("layers/weathering", TestMtl::single(wear).cryxml()),
        ],
    )
}

fn detail_coat() -> TestMtlMaterial {
    dielectric_layer("base")
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/base_ddna.dds")
        .texture("TexSlot7", "objects/test/base_detail.dds")
        .texture("TexSlot8", "objects/test/base_aux.dds")
}

fn wear_coat(diffuse: [f32; 3]) -> TestMtlMaterial {
    TestMtlMaterial::new("weathering")
        .shader("Layer")
        .diffuse(diffuse)
        .texture("TexSlot2", "objects/test/wear_ddna.dds")
}

#[test]
fn inactive_black_wear_leaves_the_primary_diffuse_as_the_only_colour_map() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let image = layer_textures::uniform([255, 0, 0, 255])?;
    for wear in [
        wear_coat([0.0; 3]),
        wear_coat([0.0; 3])
            .texture("TexSlot8", "objects/test/base_aux.dds")
            .texture("TexSlot6", super::REFLECTION),
    ] {
        let status = panel_status(shared_tile_panel("0", "0"), &detail_coat(), &wear);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("palette")?;
        assert!(p4kx_gltf::preview_needs_sample(&paint));
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(DIFFUSE, &image);
        let options = GlbOptions::default().with_colour_samples();
        let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
        check_diffuse_read(&loader);
        let [red, green, blue] = colour(&sampled, NAME)?;
        assert!((red - PAINT.tint[0]).abs() < 0.005);
        assert_eq!([green, blue], [0.0; 2]);
        let (missing, _) = scene_support::write(&scene, &options, &Stub::default())?;
        assert_eq!(colour(&missing, NAME)?, PAINT.tint);
        let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
        let pixel = layer_textures::base_of(&textured, NAME)?.pixel(0, 0);
        let baked = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("tile")?;
        assert_eq!(baked.image.pixels().first_chunk::<4>(), pixel.as_ref());
    }
    Ok(())
}

#[test]
fn ambiguous_wear_does_not_authorise_a_primary_only_sample() -> TestResult {
    let black = || wear_coat([0.0; 3]);
    let coloured = TintEntry {
        specular: [0.04, 0.02, 0.02],
        ..PAINT
    };
    for (binding, weight, tile, wear, entry) in [
        ("2", "0", detail_coat(), black(), PAINT),
        ("0", "invalid", detail_coat(), black(), PAINT),
        ("0", "0", detail_coat(), wear_coat([1.0; 3]), PAINT),
        ("0", "0", detail_coat(), black(), coloured),
        (
            "0",
            "0",
            detail_coat(),
            black().texture("TexSlot1", "other_diff.dds"),
            PAINT,
        ),
        (
            "0",
            "0",
            detail_coat(),
            black().texture("TexSlot2", "other_ddn.dds"),
            PAINT,
        ),
        (
            "0",
            "0",
            detail_coat().texture("TexSlot8", "other_aux.dds"),
            black(),
            PAINT,
        ),
        (
            "0",
            "0",
            dielectric_layer("base").texture("TexSlot1", DIFFUSE),
            black(),
            PAINT,
        ),
    ] {
        let status = panel_status(shared_tile_panel(binding, weight), &tile, &wear);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let palette = TintPalette::new("finish", [entry; 3], [1.0; 3]);
        let paint = palette.apply(material).ok_or("palette")?;
        assert!(
            !p4kx_gltf::preview_needs_sample(&paint),
            "{binding} {weight} {entry:?}"
        );
    }
    Ok(())
}

#[test]
fn shared_tiles_follow_the_previews_coloured_reflection() -> TestResult {
    let model = scene_support::read_cube()?;
    let image = layer_textures::uniform([255, 0, 0, 255])?;
    let tint = [0.2, 0.03, 0.03];
    for (specular, expected, sample) in [
        ([0.23, 0.02, 0.02], [0.2, 0.0, 0.0], true),
        ([0.26, 0.04, 0.04], [0.26, 0.04, 0.04], false),
    ] {
        let entry = TintEntry {
            tint,
            specular,
            ..PAINT
        };
        let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
        for binding in ["0", "1"] {
            let status = tiled_status(binding, "0", DIFFUSE);
            let material = status
                .library()
                .and_then(|lib| lib.material(1))
                .ok_or("tile")?;
            let paint = palette.apply(material).ok_or("palette")?;
            assert_eq!(p4kx_gltf::preview_needs_sample(&paint), sample);
            let part = ScenePart::new(&model, &status).with_palette(&palette);
            let mut scene = Scene::new();
            scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
            let loader = Stub::default().sized().with(DIFFUSE, &image);
            let options = GlbOptions::default().with_colour_samples();
            let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
            let actual = colour(&sampled, NAME)?;
            for (value, target) in actual.into_iter().zip(expected) {
                assert!((value - target).abs() < 0.005, "{actual:?} vs {expected:?}");
            }
            if sample {
                check_diffuse_read(&loader);
            } else {
                assert!(
                    loader.calls().is_empty(),
                    "metal uses the palette reflection"
                );
                assert_eq!(p4kx_gltf::preview_base(&paint, false).0, specular);
            }
            let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
            let pixel = layer_textures::base_of(&textured, NAME)?.pixel(0, 0);
            let baked = p4kx_gltf::layered_base_texture(&paint, &loader, 0).ok_or("tile")?;
            assert_eq!(baked.image.pixels().first_chunk::<4>(), pixel.as_ref());
        }
    }
    Ok(())
}

#[test]
fn chromatic_tiled_paint_requires_matching_images_and_compatible_bindings() -> TestResult {
    let model = scene_support::read_cube()?;
    for specular in [[0.23, 0.02, 0.02], [0.26, 0.04, 0.04]] {
        let entry = TintEntry {
            tint: [0.2, 0.03, 0.03],
            specular,
            ..PAINT
        };
        let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
        for (binding, image) in [("1", "objects/test/other_diff.dds"), ("2", DIFFUSE)] {
            let status = tiled_status(binding, "0", image);
            let part = ScenePart::new(&model, &status).with_palette(&palette);
            let mut scene = Scene::new();
            scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
            let options = GlbOptions::default().with_colour_samples();
            let loader = Stub::default();
            let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
            assert_eq!(colour(&sampled, NAME)?, entry.tint);
            assert!(loader.calls().is_empty(), "conflicting paint sources");
        }
    }
    Ok(())
}

#[test]
fn shared_tiles_keep_the_primary_tint_and_active_wear_weight() -> TestResult {
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    let image = layer_textures::uniform([255, 0, 0, 255])?;
    let other = "objects/test/other_diff.dds";
    let primary = PAINT.tint;
    let mixed = primary.map(|channel| f32::midpoint(channel, 1.0));
    for (binding, weight, image_path, sampled_tint) in [
        ("1", "0", DIFFUSE, Some(primary)),
        ("2", "0", DIFFUSE, None),
        ("1", "0.5", DIFFUSE, None),
        ("1", "invalid", DIFFUSE, None),
        ("0", "0", DIFFUSE, Some(primary)),
        ("0", "0", other, None),
        ("0", "0.5", DIFFUSE, Some(mixed)),
        ("invalid", "0", DIFFUSE, None),
    ] {
        let status = tiled_status(binding, weight, image_path);
        let material = status
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("tile")?;
        let paint = palette.apply(material).ok_or("palette")?;
        assert_eq!(
            p4kx_gltf::preview_needs_sample(&paint),
            sampled_tint.is_some(),
            "{binding} {weight} {image_path}"
        );
        let mut scene = Scene::new();
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(DIFFUSE, &image);
        let options = GlbOptions::default().with_colour_samples();
        let (glb, _) = scene_support::write(&scene, &options, &loader)?;
        let actual = colour(&glb, NAME)?;
        if let Some([red, green, blue]) = sampled_tint {
            check_diffuse_read(&loader);
            assert!(
                (actual[0] - red).abs() < 0.005,
                "{binding} {weight}: {actual:?}"
            );
            assert_eq!([actual[1], actual[2]], [0.0; 2]);
            let (missing, _) = scene_support::write(&scene, &options, &Stub::default())?;
            assert_eq!(colour(&missing, NAME)?, [red, green, blue], "missing tile");
        } else {
            assert_eq!(actual, PAINT.tint);
            assert!(loader.calls().is_empty(), "ambiguous coat");
        }
    }
    Ok(())
}

#[test]
fn unpainted_wear_uses_its_texture_over_a_dark_palette() -> TestResult {
    let base = dielectric_layer("base").texture("TexSlot1", DIFFUSE);
    let wear = dielectric_layer("rust").texture("TexSlot1", "objects/test/rust_diff.dds");
    let model = scene_support::read_cube()?;
    let palette = TintPalette::new("finish", [PAINT; 3], [1.0; 3]);
    for (weight, expected) in [("0.75", [0.8125, 0.125, 0.1875]), ("0", PAINT.tint)] {
        let parent = preview::painted_hull()
            .string_gen_mask("%WEAR_LAYER")
            .public_param("WearBlendBase", weight)
            .layer_with(&[("Name", "Wear"), ("Path", "layers/wear.mtl")]);
        let status = layer_textures::status(
            &cube_materials(parent),
            vec![
                ("layers/primary", TestMtl::single(&base).cryxml()),
                ("layers/wear", TestMtl::single(&wear).cryxml()),
            ],
        );
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default()
            .sized()
            .with(DIFFUSE, &layer_textures::uniform([255; 4])?)
            .with(
                "objects/test/rust_diff.dds",
                &layer_textures::uniform([255, 0, 0, 255])?,
            );
        let options = GlbOptions::default().with_colour_samples();
        let (glb, _) = scene_support::write(&scene, &options, &loader)?;
        let actual = colour(&glb, NAME)?;
        for (value, target) in actual.into_iter().zip(expected) {
            assert!((value - target).abs() < 0.005, "wear {weight}: {actual:?}");
        }
        assert_eq!(loader.calls().is_empty(), weight == "0");
    }
    Ok(())
}

#[test]
fn a_white_constant_wear_layer_does_not_discard_the_primary_image() -> TestResult {
    let base = dielectric_layer("base").texture("TexSlot1", DIFFUSE);
    let wear = dielectric_layer("wear");
    let parent = preview::painted_hull()
        .string_gen_mask("%WEAR_LAYER")
        .public_param("WearBlendBase", "0.25")
        .layer_with(&[
            ("Name", "Wear"),
            ("Path", "layers/wear.mtl"),
            ("PaletteTint", "1"),
        ]);
    let model = scene_support::read_cube()?;
    let status = layer_textures::status(
        &cube_materials(parent),
        vec![
            ("layers/primary", TestMtl::single(&base).cryxml()),
            ("layers/wear", TestMtl::single(&wear).cryxml()),
        ],
    );
    let entry = TintEntry {
        specular: [0.04; 3],
        ..NEUTRAL
    };
    let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("panel", None, Transform::IDENTITY).with_part(part))?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &layer_textures::uniform([255, 0, 0, 255])?);
    let options = GlbOptions::default().with_colour_samples();
    let (glb, _) = scene_support::write(&scene, &options, &loader)?;
    let [red, green, blue] = colour(&glb, NAME)?;
    assert!((red - 1.0).abs() < 0.001 && (0.24..0.26).contains(&green));
    assert_eq!(blue.to_bits(), green.to_bits());
    check_diffuse_read(&loader);
    Ok(())
}
