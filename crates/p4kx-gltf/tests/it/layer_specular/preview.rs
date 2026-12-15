// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::PreviewLighting;
use p4kx_model::{TintEntry, TintPalette};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{
    DIFFUSE, DIFFUSE_PIXEL, FLAG, NAME, ORIGINAL_SPECULAR, REFLECTED_PIXEL, SPECULAR, files,
    parent, stub,
};
use crate::layer_textures::{status, uniform};
use crate::scene_support::TestResult;
use crate::textures::support::Stub;

#[test]
fn preview_draws_the_background_of_a_display_without_a_static_image() -> TestResult {
    let screen = TestMtlMaterial::new("panel")
        .shader("DisplayScreen")
        .diffuse([1.0; 3])
        .public_param("BackColour", "0.01,0.02,0.03");
    let display = screen.clone().texture("TexSlot9", "$RenderToTexture");
    let static_image = screen.clone().texture("TexSlot1", DIFFUSE);
    let lit = screen.clone().texture("TexSlot9", "panel_glow.tif");
    let decal = screen.clone().shader("Illum");
    let resolved = status(&[display, screen, static_image, decal, lit], Vec::new());
    let library = resolved.library().ok_or("screens")?;
    for (index, material) in library.materials.iter().enumerate() {
        for use_map in [true, false] {
            let (colour, image) = p4kx_gltf::preview_base(material, use_map);
            let expected = if index < 2 {
                [0.01, 0.02, 0.03]
            } else {
                [1.0; 3]
            };
            assert_eq!(colour, expected, "slot {index}");
            assert_eq!(image.is_some(), index == 2 && use_map);
        }
    }
    Ok(())
}

#[test]
fn preview_can_draw_a_layer_with_only_a_reflectance_map() -> TestResult {
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", ORIGINAL_SPECULAR);
    let resolved = status(
        &[parent("HardSurface", FLAG)],
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    let material = resolved
        .library()
        .and_then(|library| library.materials.first())
        .ok_or("metal layer")?;
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &uniform(REFLECTED_PIXEL)?);
    let image = p4kx_gltf::layered_base_texture(material, &loader, 0)
        .ok_or("missing specular-only preview")?;
    assert_eq!(
        image.image.pixels().first_chunk::<4>(),
        Some(&REFLECTED_PIXEL)
    );
    Ok(())
}

#[test]
fn preview_uses_the_long_specular_suffix_and_respects_disabled_reflectance() -> TestResult {
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(
            "objects/test/layer_specular.dds",
            &uniform(REFLECTED_PIXEL)?,
        );
    for (flags, expected) in [(FLAG, REFLECTED_PIXEL), ("", DIFFUSE_PIXEL)] {
        let resolved = status(
            &[parent("HardSurface", flags)],
            files("Layer", "TexSlot6", "Objects/Test/layer_specular.tif"),
        );
        let material = resolved
            .library()
            .and_then(|library| library.materials.first())
            .ok_or("layered material")?;
        let image = p4kx_gltf::layered_base_texture(material, &loader, 0).ok_or("preview image")?;
        assert_eq!(
            image.image.pixels().first_chunk::<4>(),
            Some(&expected),
            "{flags:?}"
        );
    }
    Ok(())
}

#[test]
fn preview_reads_the_coloured_specular_map_only_in_the_enabled_layer_slot() -> TestResult {
    let path = "Objects/Test/trim_SPEC_COLORED.tif";
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(
            "objects/test/trim_spec_colored.dds",
            &uniform(REFLECTED_PIXEL)?,
        );
    for (flags, slot, file, expected) in [
        (FLAG, "TexSlot6", path, REFLECTED_PIXEL),
        ("", "TexSlot6", path, DIFFUSE_PIXEL),
        (FLAG, "TexSlot7", path, DIFFUSE_PIXEL),
        (
            FLAG,
            "TexSlot6",
            "Objects/Test/trim_colored.tif",
            DIFFUSE_PIXEL,
        ),
    ] {
        let resolved = status(&[parent("HardSurface", flags)], files("Layer", slot, file));
        let material = resolved
            .library()
            .and_then(|library| library.materials.first())
            .ok_or("layered trim")?;
        let image = p4kx_gltf::layered_base_texture(material, &loader, 0).ok_or("trim image")?;
        assert_eq!(
            image.image.pixels().first_chunk::<4>(),
            Some(&expected),
            "{flags} {slot} {file}"
        );
    }
    Ok(())
}

#[test]
fn preview_uses_dark_reflectance_when_a_metal_has_no_diffuse_source() -> TestResult {
    let child = TestMtlMaterial::new("plate")
        .shader("Layer")
        .diffuse([0.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot6", ORIGINAL_SPECULAR);
    let resolved = status(
        &[parent("HardSurface", "")],
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    let plate = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("plate")?;
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &uniform(DIFFUSE_PIXEL)?);
    let image = p4kx_gltf::layered_base_texture(plate, &loader, 0).ok_or("metal image")?;
    assert_eq!(
        image.image.pixels().first_chunk::<4>(),
        Some(&DIFFUSE_PIXEL)
    );
    Ok(())
}

#[test]
fn preview_uses_tiled_paint_under_a_macro_map_with_a_neutral_specular_scale() -> TestResult {
    let child = TestMtlMaterial::new("tile")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.91; 3])
        .texture("TexSlot1", "Objects/Test/layer_diff.tif")
        .texture("TexSlot6", ORIGINAL_SPECULAR);
    let macro_map = |flags| parent("HardSurface", flags).texture("TexSlot1", "macro_diff.tif");
    let resolved = status(
        &[
            macro_map("%MACRO_AO_MAP"),
            macro_map(""),
            parent("HardSurface", ""),
        ],
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    let materials = &resolved.library().ok_or("library")?.materials;
    let loader = stub()?;
    for (slot, tile) in materials.iter().enumerate() {
        let image = p4kx_gltf::layered_base_texture(tile, &loader, 0);
        if slot == 1 {
            assert!(image.is_none());
        } else {
            assert_eq!(
                image.ok_or("tile")?.image.pixels().first_chunk::<4>(),
                Some(&DIFFUSE_PIXEL)
            );
        }
    }
    Ok(())
}

#[test]
fn preview_distinguishes_a_unit_multiplier_from_white_paint() -> TestResult {
    let resolved = status(
        &[painted_hull()],
        files("Layer", "TexSlot6", ORIGINAL_SPECULAR),
    );
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("paint")?;
    let loader = stub()?;
    for (specular, expected) in [(1.0, REFLECTED_PIXEL), (0.04, DIFFUSE_PIXEL)] {
        let entry = TintEntry {
            tint: [1.0; 3],
            specular: [specular; 3],
            glossiness: 255.0,
        };
        let tinted = TintPalette::new("paint", [entry; 3], [1.0; 3])
            .apply(material)
            .ok_or("palette")?;
        let image = p4kx_gltf::layered_base_texture(&tinted, &loader, 0).ok_or("paint image")?;
        assert_eq!(image.image.pixels().get(4..8), Some(expected.as_slice()));
    }
    Ok(())
}

#[test]
fn bare_metal_and_coated_paint_reflect_light_differently() -> TestResult {
    let metal = TestMtlMaterial::new("sheet")
        .shader("Layer")
        .diffuse([0.008; 3])
        .specular([0.584; 3]);
    let resolved = status(
        &[painted_hull()],
        vec![("layers/primary", TestMtl::single(&metal).cryxml())],
    );
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("metal")?;
    assert_eq!(
        p4kx_gltf::preview_lighting(material),
        PreviewLighting::Metal
    );
    let entry = TintEntry {
        tint: [1.0; 3],
        specular: [0.04; 3],
        glossiness: 128.0,
    };
    let paint = TintPalette::new("paint", [entry; 3], [1.0; 3])
        .apply(material)
        .ok_or("paint")?;
    assert_eq!(
        p4kx_gltf::preview_lighting(&paint),
        PreviewLighting::Coated(0.04)
    );
    Ok(())
}

#[test]
fn flat_preview_samples_active_unpainted_wear_over_palette_paint() -> TestResult {
    let entry = TintEntry {
        tint: [0.1; 3],
        specular: [0.04; 3],
        glossiness: 128.0,
    };
    let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
    let child = TestMtlMaterial::new("rust")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot1", DIFFUSE);
    for (wear, expected) in [("0.79", true), ("0", false)] {
        let surface = painted_hull()
            .string_gen_mask("%VERTCOLORS%WEAR_LAYER")
            .public_param("WearBlendBase", wear)
            .layer_with(&[("Name", "Wear"), ("Path", "layers/wear.mtl")]);
        let mut sources = files("Layer", "TexSlot6", ORIGINAL_SPECULAR);
        sources.push(("layers/wear", TestMtl::single(&child).cryxml()));
        let resolved = status(&[surface], sources);
        let material = resolved
            .library()
            .and_then(|lib| lib.materials.first())
            .ok_or("surface")?;
        let tinted = palette.apply(material).ok_or("paint")?;
        assert_eq!(
            p4kx_gltf::preview_needs_sample(&tinted),
            expected,
            "wear {wear}"
        );
    }
    Ok(())
}

pub(super) fn painted_hull() -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask(FLAG)
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", "1"),
        ])
}

#[test]
fn a_black_palette_with_coloured_reflectance_shows_its_hue_in_the_viewer() -> TestResult {
    let resolved = status(&[painted_hull()], files("Layer", "", ""));
    let paint = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("paint")?;
    let bronze = [0.082, 0.058, 0.025];
    let loader = stub()?;
    for (specular, expected, lighting) in [
        (bronze, bronze, PreviewLighting::Metal),
        ([0.04; 3], [0.0; 3], PreviewLighting::Coated(0.04)),
    ] {
        let entry = TintEntry {
            tint: [0.0; 3],
            specular,
            glossiness: 200.0,
        };
        let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
        let tinted = palette.apply(paint).ok_or("palette")?;
        assert_eq!(p4kx_gltf::preview_lighting(&tinted), lighting);
        assert_eq!(p4kx_gltf::base_colour_factor(&tinted), [0.0; 3]);
        assert_eq!(p4kx_gltf::preview_base(&tinted, false).0, expected);
        let image = p4kx_gltf::layered_base_texture(&tinted, &loader, 0).ok_or("paint image")?;
        let colour = image.mean_colour().ok_or("empty paint image")?;
        for (value, wanted) in colour.into_iter().zip(expected) {
            assert!((value - wanted).abs() < 0.002, "paint {colour:?}");
        }
    }
    Ok(())
}

#[test]
fn layer_paint_separates_coloured_reflections_from_neutral_scales() -> TestResult {
    let child = TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([1.0; 3]);
    let resolved = status(
        &[painted_hull()],
        vec![("layers/primary", TestMtl::single(&child).cryxml())],
    );
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("paint")?;
    let blue = [0.031, 0.133, 0.386];
    let bronze = [0.23, 0.15, 0.09];
    for (tint, specular, expected) in [
        ([0.001, 0.002, 0.004], blue, blue),
        (bronze, [0.79; 3], bronze),
        ([0.0; 3], [0.79; 3], [0.79; 3]),
    ] {
        let entry = TintEntry {
            tint,
            specular,
            glossiness: 150.0,
        };
        let paint = TintPalette::new("paint", [entry; 3], [1.0; 3])
            .apply(material)
            .ok_or("palette")?;
        assert_eq!(p4kx_gltf::preview_base(&paint, false).0, expected);
    }
    Ok(())
}

#[test]
fn a_selected_palette_keeps_its_authored_base_colour_projection() -> TestResult {
    let hard = painted_hull();
    let entry = TintEntry {
        tint: [0.2, 0.3, 0.4],
        specular: [0.05; 3],
        glossiness: 102.0,
    };
    let palette = TintPalette::new("fixture", [entry; 3], [1.0; 3]);
    let selected = |path| {
        let resolved = status(
            std::slice::from_ref(&hard),
            files("Layer", "TexSlot6", path),
        );
        let authored = resolved.library()?.materials.first()?;
        palette.apply(authored)
    };
    let with_map = selected(ORIGINAL_SPECULAR).ok_or("painted layer with authored map")?;
    let without_map = selected("").ok_or("painted layer without authored map")?;
    let loader = stub()?;
    let render = |material| {
        p4kx_gltf::layered_base_texture(material, &loader, 0)
            .map(|loaded| loaded.image)
            .ok_or("the painted base colour image")
    };
    assert_eq!(
        render(&with_map)?,
        render(&without_map)?,
        "the palette's existing base projection ignores the separate specular lobe"
    );
    assert!(
        loader
            .calls()
            .iter()
            .all(|(path, _)| !path.eq_ignore_ascii_case(SPECULAR)),
        "the painted layer does not sample this specular map into base colour"
    );
    Ok(())
}
