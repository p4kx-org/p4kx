// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{GlbOptions, GlbSummary, Scene, SceneNode, ScenePart};
use p4kx_model::{MaterialStatus, TintEntry, TintPalette, Transform};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{DIFFUSE, DIFFUSE_PIXEL, NAME, cube_materials, parent};
use crate::layer_textures::{self, base_of, export, uniform};
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub, near};

const AO: &str = "objects/test/macro_diff.dds";
const MACRO: &str = "%MACRO_AO_MAP%VERTCOLORS";

#[test]
fn plain_paint_repeats_its_macro_map_independently_of_material_order() -> TestResult {
    let black = [0, 0, 0, 255];
    let white = [255; 4];
    let pattern = super::image([black, white, black, white])?;
    let loader = Stub::default().sized().with(AO, &pattern);
    let coat = TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([0.3; 3])
        .specular([0.04; 3]);
    let panel = |name, tiling| {
        TestMtlMaterial::new(name)
            .shader("HardSurface")
            .string_gen_mask(MACRO)
            .texture("TexSlot1", AO)
            .public_param("MacroTiling", tiling)
            .layer_with(&[("Name", "Primary"), ("Path", "layers/primary.mtl")])
    };
    let mut hull = [super::unused(), panel("once", "1"), panel("twice", "2")];
    for _ in 0..2 {
        let files = vec![("layers/primary", TestMtl::single(&coat).cryxml())];
        let (glb, summary) = export(&hull, files, &loader)?;
        assert_eq!(
            summary.texture_fallbacks,
            [] as [p4kx_gltf::TextureFallback; 0]
        );
        assert_eq!(base_of(&glb, "once")?.pixel(0, 0), Some(black));
        let twice = base_of(&glb, "twice")?;
        for x in 0..2 {
            assert!(
                near(twice.pixel(x, 0), [188, 188, 188, 255]),
                "averaged in linear light"
            );
        }
        hull.swap(1, 2);
    }
    Ok(())
}

fn flat_coats(blue: &str, grey: &str) -> MaterialStatus {
    let coat = TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot2", "objects/test/coat_ddna.tif");
    let panel = |name, palette, scale, path: &str| {
        TestMtlMaterial::new(name)
            .shader("HardSurface")
            .string_gen_mask("%MACRO_AO_MAP%WEAR_LAYER")
            .public_param("WearBlendBase", "0")
            .public_param("MacroTiling", scale)
            .texture("TexSlot1", path)
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/primary.mtl"),
                ("PaletteTint", palette),
            ])
            .layer_with(&[("Name", "Wear"), ("Path", "layers/wear.mtl")])
    };
    let slots = [
        super::unused(),
        panel("blue", "1", blue, AO),
        panel("grey", "2", grey, &format!(" {AO} ")),
    ];
    let files = vec![
        ("layers/primary", TestMtl::single(&coat).cryxml()),
        (
            "layers/wear",
            TestMtl::single(&coat.texture("TexSlot1", DIFFUSE)).cryxml(),
        ),
    ];
    layer_textures::status(&slots, files)
}

#[test]
fn flat_paints_share_the_macro_sample_and_keep_their_own_tint() -> TestResult {
    let model = scene_support::read_cube()?;
    let status = flat_coats("1", "1");
    let blue = TintEntry {
        tint: [0.25, 0.5, 0.75],
        specular: [0.04; 3],
        glossiness: 160.0,
    };
    let grey = TintEntry {
        tint: [0.8; 3],
        ..blue
    };
    let palette = TintPalette::new("paint", [blue, grey, blue], [1.0; 3]);
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("hull", None, Transform::IDENTITY).with_part(part))?;
    let black = [0, 0, 0, 255];
    let white = [255; 4];
    let image = super::image([black, white, black, white])?;
    let loader = Stub::default().sized().with(AO, &image);
    let options = GlbOptions::default();
    let (plain, _) = scene_support::write(&scene, &options, &loader)?;
    assert!(loader.calls().is_empty(), "plain colours need no maps");
    let sampled = options.with_colour_samples();
    let (glb, summary) = scene_support::write(&scene, &sampled, &loader)?;
    let (missing, _) = scene_support::write(&scene, &sampled, &Stub::default())?;
    for (name, paint) in [("blue", blue), ("grey", grey)] {
        let factor = |file| -> Result<_, Box<dyn std::error::Error>> {
            Ok(support::material(file, name)?
                .pbr_metallic_roughness()
                .base_color_factor())
        };
        let [r, g, b] = paint.tint;
        assert_eq!(factor(&plain)?, [r, g, b, 1.0]);
        assert_eq!(factor(&missing)?, factor(&plain)?);
        assert_eq!(factor(&glb)?, [r * 0.5, g * 0.5, b * 0.5, 1.0]);
    }
    assert_eq!(summary.textures, 0);
    assert!(matches!(loader.calls().as_slice(), [(path, 8)] if path.eq_ignore_ascii_case(AO)));
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("panel")?;
    let paint = palette.apply(material).ok_or("paint")?;
    assert!(p4kx_gltf::preview_needs_sample(&paint));
    assert!(p4kx_gltf::layered_base_key(&paint).is_none());
    Ok(())
}

#[test]
fn solid_macro_coats_keep_the_reflection_colour_of_dark_metallic_paint() -> TestResult {
    check_macro_reflection([0.01; 3], [255; 4], [0.12, 0.02, 0.02])?;
    check_macro_reflection([0.0; 3], [0, 255, 255, 255], [0.0, 0.02, 0.02])
}

fn check_macro_reflection(tint: [f32; 3], pixel: [u8; 4], sampled: [f32; 3]) -> TestResult {
    let model = scene_support::read_cube()?;
    let status = flat_coats("1", "0.5");
    let paint = TintEntry {
        tint,
        specular: [0.12, 0.02, 0.02],
        glossiness: 160.0,
    };
    let palette = TintPalette::new("paint", [paint; 3], [1.0; 3]);
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("hull", None, Transform::IDENTITY).with_part(part))?;
    let material = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("coat")?;
    let panel = palette.apply(material).ok_or("paint")?;
    assert_eq!(
        p4kx_gltf::base_colour_factor(&panel),
        paint.specular,
        "unshaded reflection"
    );
    let image = super::image([pixel; 4])?;
    let loader = Stub::default().sized().with(AO, &image);
    for (options, expected_colour, textured) in [
        (support::textured(), paint.specular, true),
        (GlbOptions::default().with_colour_samples(), sampled, false),
        (GlbOptions::default(), paint.specular, false),
    ] {
        let (glb, _) = scene_support::write(&scene, &options, &loader)?;
        for name in ["blue", "grey"] {
            let slot = support::material(&glb, name)?;
            let pbr = slot.pbr_metallic_roughness();
            assert_eq!(
                pbr.base_color_texture().is_some(),
                textured,
                "{name} occlusion image"
            );
            if textured {
                assert_eq!(
                    base_of(&glb, name)?.pixel(0, 0),
                    Some(pixel),
                    "{name} occlusion value"
                );
            }
            for (actual, expected) in pbr.base_color_factor().into_iter().zip(expected_colour) {
                assert!((actual - expected).abs() < 0.001, "{name}: {actual}");
            }
            assert_eq!(pbr.metallic_factor(), 1.0, "{name}");
        }
    }
    Ok(())
}

#[test]
fn flat_paints_respect_their_macro_scale_in_samples_and_preview() -> TestResult {
    let model = scene_support::read_cube()?;
    let black = [0, 0, 0, 255];
    let white = [255; 4];
    let image = super::image([black, white, black, white])?;
    let paint = TintEntry {
        tint: [0.25, 0.5, 0.75],
        specular: [0.04; 3],
        glossiness: 160.0,
    };
    let palette = TintPalette::new("paint", [paint; 3], [1.0; 3]);
    for (blue, grey) in [("1", "0.5"), ("0.5", "1")] {
        let status = flat_coats(blue, grey);
        let part = ScenePart::new(&model, &status).with_palette(&palette);
        let mut scene = Scene::new();
        scene.push(SceneNode::new("hull", None, Transform::IDENTITY).with_part(part))?;
        let loader = Stub::default().sized().with(AO, &image);
        let options = GlbOptions::default().with_colour_samples();
        let (sampled, _) = scene_support::write(&scene, &options, &loader)?;
        let (textured, _) = scene_support::write(&scene, &support::textured(), &loader)?;
        for (index, name, scale) in [(1, "blue", blue), (2, "grey", grey)] {
            let image = base_of(&textured, name)?;
            let mean = |x| -> Result<_, Box<dyn std::error::Error>> {
                let red = image.pixel(x, 0).ok_or("macro pixel")?[0];
                Ok(p4kx_model::srgb8_to_linear(red))
            };
            let light = f32::midpoint(mean(0)?, mean(1)?);
            let expected = if scale == "1" { 0.5 } else { 0.25 };
            assert!((light - expected).abs() < 0.002, "macro intensity {light}");
            let slot = support::material(&sampled, name)?;
            let factor = slot.pbr_metallic_roughness().base_color_factor();
            for (sample, tint) in factor.into_iter().zip(paint.tint) {
                assert!(
                    light.mul_add(-tint, sample).abs() < 0.003,
                    "{name} {scale} {factor:?}"
                );
            }
            if scale != "1" {
                let layer = status
                    .library()
                    .and_then(|lib| lib.material(index))
                    .ok_or("panel")?;
                let panel = palette.apply(layer).ok_or("paint")?;
                let tiled =
                    p4kx_gltf::layered_base_texture(&panel, &loader, 4).ok_or("scaled panel")?;
                let rgb = tiled.mean_colour().ok_or("colour")?;
                assert_eq!(factor[..3], rgb);
            }
        }
    }
    Ok(())
}

fn tiles() -> Vec<(&'static str, Vec<u8>)> {
    let child = TestMtlMaterial::new("tile")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot1", DIFFUSE);
    vec![("layers/primary", TestMtl::single(&child).cryxml())]
}

#[test]
fn the_colour_factor_uses_paint_when_the_reflection_map_has_a_unit_multiplier() -> TestResult {
    let hull = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask(MACRO)
        .texture("TexSlot1", AO)
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("TintColor", "0.025,0.025,0.025"),
        ]);
    let status = layer_textures::status(
        &[hull],
        super::files("Layer", "TexSlot6", super::ORIGINAL_SPECULAR),
    );
    let plate = status
        .library()
        .and_then(|library| library.materials.first())
        .ok_or("plate")?;
    assert_eq!(p4kx_gltf::base_colour_factor(plate), [0.025; 3]);
    assert!(!p4kx_gltf::shading(plate).metal);
    Ok(())
}

#[test]
fn macro_occlusion_modulates_the_paint_and_an_ordinary_diffuse_map_replaces_it() -> TestResult {
    let filter = [0, 255, 255, 255];
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(AO, &uniform(filter)?);
    let [_, green, blue, alpha] = DIFFUSE_PIXEL;
    for (flags, expected) in [(MACRO, [0, green, blue, alpha]), ("", filter)] {
        let hull = parent("HardSurface", flags).texture("TexSlot1", AO);
        let (glb, summary) = export(&cube_materials(hull), tiles(), &loader)?;
        let base = base_of(&glb, NAME)?;
        assert!(
            near(base.pixel(0, 0), expected),
            "{flags} {:?}",
            base.pixel(0, 0)
        );
        assert_eq!(summary.texture_fallbacks.len(), 0);
    }
    Ok(())
}

#[test]
fn absent_macro_map_keeps_the_paint_and_reports_the_path() -> TestResult {
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?);
    let hull = parent("HardSurface", MACRO).texture("TexSlot1", AO);
    let (glb, summary) = export(&cube_materials(hull), tiles(), &loader)?;
    let base = base_of(&glb, NAME)?;
    assert!(near(base.pixel(0, 0), DIFFUSE_PIXEL));
    assert_eq!(summary.texture_fallbacks.len(), 1);
    assert_eq!(
        summary
            .texture_fallbacks
            .first()
            .ok_or("missing warning")?
            .file,
        AO
    );
    Ok(())
}

fn check_skipped_macro(summary: &GlbSummary, loader: &Stub) -> TestResult {
    let [warning] = summary.texture_fallbacks.as_slice() else {
        return Err("expected only the macro map to be omitted".into());
    };
    assert_eq!(warning.file, AO, "the omitted map must be the macro map");
    assert!(
        loader.calls().iter().all(|(path, _)| path != AO),
        "the omitted macro map must not be decoded"
    );
    Ok(())
}

#[test]
fn unknown_dimensions_keep_the_paint_without_decoding_the_macro_map() -> TestResult {
    let loader = Stub::default()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(AO, &uniform([0, 255, 255, 255])?);
    let hull = parent("HardSurface", MACRO).texture("TexSlot1", AO);
    let (glb, summary) = export(&cube_materials(hull), tiles(), &loader)?;
    let base = base_of(&glb, NAME)?;
    assert!(
        near(base.pixel(0, 0), DIFFUSE_PIXEL),
        "the primary tile must survive without header dimensions"
    );
    check_skipped_macro(&summary, &loader)
}

#[test]
fn the_only_reflection_tile_takes_priority_over_macro_occlusion() -> TestResult {
    let metal = TestMtlMaterial::new("sheet")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", super::SPECULAR);
    let hull = parent("HardSurface", "%MACRO_AO_MAP%USE_SPECULAR_MAPS").texture("TexSlot1", AO);
    let materials = cube_materials(hull);
    let reflected = uniform(super::REFLECTED_PIXEL)?;
    let macro_map = uniform([0, 255, 255, 255])?;
    let loader = || {
        Stub::default()
            .sized()
            .with(super::SPECULAR, &reflected)
            .with(AO, &macro_map)
    };
    let [_, green, blue, alpha] = super::REFLECTED_PIXEL;
    let constrained = loader().sized_as(AO, (super::LAYER_DECODE_PIXELS - 1, 1));
    let full = loader();
    for (source, expected) in [
        (&full, [0, green, blue, alpha]),
        (&constrained, super::REFLECTED_PIXEL),
    ] {
        let files = vec![("layers/primary", TestMtl::single(&metal).cryxml())];
        let (glb, summary) = export(&materials, files, source)?;
        let base = base_of(&glb, NAME)?;
        assert!(
            near(base.pixel(0, 0), expected),
            "the macro map must modulate the reflection only when both maps fit"
        );
        if expected == super::REFLECTED_PIXEL {
            check_skipped_macro(&summary, source)?;
        } else {
            assert!(summary.texture_fallbacks.is_empty(), "both maps fit");
        }
    }
    Ok(())
}
