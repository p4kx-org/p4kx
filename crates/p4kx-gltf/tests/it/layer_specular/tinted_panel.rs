// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks authored tints on tiled panels without a palette binding.

use p4kx_gltf::GlbOptions;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::colour_samples::colours;
use super::{DIFFUSE, NAME, SPECULAR};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

#[test]
fn untinted_metal_with_black_diffuse_tint_uses_the_reflection_tile() -> TestResult {
    let child = TestMtlMaterial::new("metal")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([1.0; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", SPECULAR);
    let files = || vec![("layers/primary", TestMtl::single(&child).cryxml())];
    let reflection = [210, 208, 206, 255];
    let loader = Stub::default()
        .sized()
        .with(SPECULAR, &layer_textures::uniform(reflection)?)
        .with(DIFFUSE, &layer_textures::uniform([255; 4])?);
    let hull = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%VERTCOLORS%WEAR_LAYER%USE_DETAIL_MAPS%STENCIL_MAP")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("TintColor", "0,0,0"),
            ("PaletteTint", "0"),
        ]);
    let resolved = layer_textures::status(std::slice::from_ref(&hull), files());
    let surface = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("metal")?;
    let image = p4kx_gltf::layered_base_texture(surface, &loader, 0).ok_or("reflection")?;
    assert_eq!(image.image.pixels().first_chunk::<4>(), Some(&reflection));
    let (glb, _) = layer_textures::export(&super::cube_materials(hull), files(), &loader)?;
    assert_eq!(
        layer_textures::base_of(&glb, NAME)?.pixel(0, 0),
        Some(reflection)
    );
    Ok(())
}

fn panel(wear: Option<&str>, binding: &str) -> TestMtlMaterial {
    let mut panel = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("PaletteTint", binding),
            ("TintColor", "0.375,0.375,0.375"),
        ]);
    let flags = "%VERTCOLORS%USE_DAMAGE_MAP";
    if let Some(weight) = wear {
        panel = panel
            .public_param("WearBlendBase", weight)
            .layer_with(&[
                ("Name", "Wear"),
                ("Path", "layers/primary.mtl"),
                ("TintColor", "0.1,0.1,0.1"),
            ])
            .string_gen_mask(&format!("{flags}%WEAR_LAYER"));
    } else {
        panel = panel.string_gen_mask(flags);
    }
    panel
}

fn paint_tile() -> TestMtlMaterial {
    colour_tile(DIFFUSE)
}

fn colour_tile(path: &str) -> TestMtlMaterial {
    TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot1", path)
        .texture("TexSlot2", "objects/test/panel_ddna.tif")
}

#[test]
fn secondary_tiles_mix_two_local_tints_over_a_detailed_base() -> TestResult {
    const TOP: &str = "objects/test/top_diff.dds";
    let mut model = scene_support::read_cube()?;
    let base = paint_tile()
        .texture("TexSlot7", "objects/test/paint_detail.tif")
        .texture("TexSlot8", "objects/test/grime_a.tif");
    let top = colour_tile(TOP).texture("TexSlot8", "objects/test/rust_blend.tif");
    let red = layer_textures::uniform([255, 0, 0, 255])?;
    let blue = layer_textures::uniform([0, 0, 255, 255])?;
    for (binding, sampled) in [("0", true), ("2", false)] {
        let parent = panel(None, "0")
            .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER%USE_DETAIL_MAPS")
            .public_param("WearBlendBase", "0.25")
            .layer_with(&[
                ("Name", "Secondary"),
                ("Path", "layers/secondary.mtl"),
                ("PaletteTint", binding),
                ("TintColor", "0.125,0.125,0.125"),
            ]);
        model.materials = layer_textures::status(
            &super::cube_materials(parent),
            vec![
                ("layers/primary", TestMtl::single(&base).cryxml()),
                ("layers/secondary", TestMtl::single(&top).cryxml()),
            ],
        );
        let loader = Stub::default().sized().with(DIFFUSE, &red).with(TOP, &blue);
        let options = GlbOptions::default().with_colour_samples();
        let glb = colours(&model, &options, &loader)?;
        let slot = support::material(&glb, NAME)?;
        let [r, g, b, _] = slot.pbr_metallic_roughness().base_color_factor();
        if sampled {
            assert!(
                (r - 0.28125).abs() < 0.005 && g == 0.0 && (b - 0.03125).abs() < 0.005,
                "{r} {g} {b}"
            );
        } else {
            assert!(loader.calls().is_empty(), "unresolved overlay");
        }
    }
    Ok(())
}

#[test]
fn active_local_wear_preserves_both_tile_tints_and_their_weight() -> TestResult {
    let mut model = scene_support::read_cube()?;
    let tile = paint_tile().texture("TexSlot8", "objects/test/dust_blend.tif");
    let image = layer_textures::uniform([0, 255, 0, 255])?;
    for (binding, sampled) in [("0", true), ("2", false)] {
        let parent = panel(None, "0")
            .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER")
            .public_param("WearBlendBase", "0.5")
            .layer_with(&[
                ("Name", "Wear"),
                ("Path", "layers/primary.mtl"),
                ("PaletteTint", binding),
                ("TintColor", "0.125,0.125,0.125"),
            ]);
        model.materials = layer_textures::status(
            &super::cube_materials(parent),
            vec![("layers/primary", TestMtl::single(&tile).cryxml())],
        );
        let loader = Stub::default().sized().with(DIFFUSE, &image);
        let glb = colours(
            &model,
            &GlbOptions::default().with_colour_samples(),
            &loader,
        )?;
        let slot = support::material(&glb, NAME)?;
        let [red, green, blue, _] = slot.pbr_metallic_roughness().base_color_factor();
        assert_eq!(!loader.calls().is_empty(), sampled);
        if sampled {
            assert!(red == 0.0 && blue == 0.0);
            assert!((green - 0.25).abs() < 0.003);
        }
    }
    Ok(())
}

#[test]
fn the_unbound_panel_multiplies_its_tile_by_the_authored_tint() -> TestResult {
    let tile = paint_tile();
    let compact = tile
        .clone()
        .texture("TexSlot8", "objects/test/dust_blend.tif");
    let detailed = compact
        .clone()
        .texture("TexSlot7", "objects/test/detail_b.tif");
    let auxiliary = tile
        .clone()
        .texture("TexSlot7", "objects/test/detail_b.tif")
        .texture("TexSlot8", "objects/test/grime_b.tif");
    let matte = tile
        .clone()
        .texture("TexSlot7", "objects/test/paint_detail.tif")
        .texture("TexSlot8", "objects/test/grime_a.tif");
    let chipped = compact
        .clone()
        .texture("TexSlot7", "objects/test/paint_detail.tif");
    let masked = tile.texture("TexSlot8", "objects/test/panel_mask.tif");
    let masked_aux = masked
        .clone()
        .texture("TexSlot7", "objects/test/detail_b.tif");
    let aux_panel =
        || panel(None, "0").string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%USE_DETAIL_MAPS");
    check_panels([
        (panel(None, "0"), &detailed, true),
        (panel(Some("0"), "0"), &matte, true),
        (panel(Some("0"), "0"), &chipped, true),
        (panel(Some("0"), "1"), &matte, false),
        (panel(Some("0"), "0").alpha_test(0.5), &chipped, false),
        (panel(Some("0"), "0"), &detailed, true),
        (panel(Some("0"), "0"), &compact, true),
        (aux_panel(), &auxiliary, true),
        (aux_panel(), &masked_aux, false),
        (panel(None, "0"), &masked, false),
        (panel(Some("0.5"), "0"), &detailed, false),
        (panel(None, "1"), &detailed, false),
        (panel(None, "0").alpha_test(0.5), &detailed, false),
    ])
}

#[test]
fn local_paint_keeps_macro_shading_when_wear_is_off() -> TestResult {
    const FLAGS: &str = "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%MACRO_AO_MAP";
    const PARALLAX: &str = "%PARALLAX_OCCLUSION_MAPPING%USE_DAMAGE_MAP%WEAR_LAYER%TERRAIN_BLENDING";
    let compact = paint_tile().texture("TexSlot8", "dust_blend.tif");
    let chipped = compact.clone().texture("TexSlot7", "paint_detail.tif");
    let auxiliary = paint_tile()
        .texture("TexSlot7", "detail_b.tif")
        .texture("TexSlot8", "grime_b.tif");
    let macro_panel = |weight| {
        panel(Some(weight), "0")
            .string_gen_mask(FLAGS)
            .texture("TexSlot1", "objects/test/shading_diff.tif")
    };
    let shaded = macro_panel("0")
        .string_gen_mask(&format!("{FLAGS}%MACRO_NORMAL_MAP%USE_SPECULAR_MAPS"))
        .texture("TexSlot3", "objects/test/panel_ddna.tif");
    let terrain = panel(Some("0"), "0").string_gen_mask(PARALLAX);
    check_panels([
        (
            panel(None, "0")
                .string_gen_mask("%MACRO_AO_MAP")
                .texture("TexSlot1", "objects/test/shading_diff.tif"),
            &compact,
            true,
        ),
        (macro_panel("0"), &compact, true),
        (macro_panel("0"), &auxiliary, true),
        (
            macro_panel("0").string_gen_mask("%MACRO_AO_MAP%WEAR_LAYER%USE_SPECULAR_MAPS"),
            &compact,
            true,
        ),
        (shaded, &compact, true),
        (terrain.clone(), &chipped, true),
        (terrain, &compact, false),
        (macro_panel("0.3"), &compact, false),
        (macro_panel("bad"), &compact, false),
        (
            macro_panel("0").texture("TexSlot1", "extra_diff.tif"),
            &compact,
            false,
        ),
        (
            macro_panel("0").texture("TexSlot3", "extra_ddna.tif"),
            &compact,
            false,
        ),
        (macro_panel("0").alpha_test(0.25), &compact, false),
    ])
}

#[test]
fn the_base_tile_keeps_its_tint_under_a_separate_sticker() -> TestResult {
    const FLAGS: &str = "%PARALLAX_OCCLUSION_MAPPING%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%STENCIL_AS_STICKER%IRIDESCENCE";
    let tile = paint_tile().texture("TexSlot8", "objects/test/panel_diff.tif");
    let plain = panel(Some("0"), "0")
        .string_gen_mask(FLAGS)
        .texture("TexSlot10", "objects/test/iridescence_diff.tif");
    let sticker = plain
        .clone()
        .string_gen_mask(&format!("{FLAGS}%STENCIL_MAP"))
        .texture("TexSlot7", "objects/test/camo_breakup.tif")
        .texture("TexSlot8", "objects/test/camo_breakup.tif");
    check_panels([
        (plain.clone(), &tile, true),
        (sticker.clone(), &tile, true),
        (plain.texture("TexSlot1", DIFFUSE), &tile, false),
        (sticker.alpha_test(0.25), &tile, false),
    ])
}

const MACRO: &str = "objects/test/shading_diff.dds";

fn check_panels<'a>(
    cases: impl IntoIterator<Item = (TestMtlMaterial, &'a TestMtlMaterial, bool)>,
) -> TestResult {
    let mut model = scene_support::read_cube()?;
    let image = layer_textures::uniform([0, 255, 0, 255])?;
    let options = GlbOptions::default().with_colour_samples();
    let shading = layer_textures::uniform([128, 128, 128, 255])?;
    for (parent, layer, sampled) in cases {
        model.materials = layer_textures::status(
            &super::cube_materials(parent),
            vec![("layers/primary", TestMtl::single(layer).cryxml())],
        );
        let loader = Stub::default()
            .sized()
            .with(DIFFUSE, &image)
            .with(MACRO, &shading);
        let glb = colours(&model, &options, &loader)?;
        let slot = support::material(&glb, NAME)?;
        let [red, green, blue, _] = slot.pbr_metallic_roughness().base_color_factor();
        if sampled {
            let material = model
                .materials
                .library()
                .and_then(|lib| lib.material(1))
                .ok_or("tile")?;
            let shaded = material.string_gen_mask.contains("%MACRO_AO_MAP");
            let calls = loader.calls();
            assert_eq!(calls.len(), 1 + usize::from(shaded), "{calls:?}");
            assert!(calls.contains(&(DIFFUSE.to_owned(), 8)), "primary tile");
            assert_eq!(
                calls.contains(&(MACRO.to_owned(), 8)),
                shaded,
                "parent shading"
            );
            let scale = if shaded {
                p4kx_model::srgb8_to_linear(128)
            } else {
                1.0
            };
            assert!(red == 0.0 && blue == 0.0, "green tile");
            assert!(
                (-0.375_f32).mul_add(scale, green).abs() < 0.003,
                "local tint and shading applied once: {green}"
            );
            let missing = colours(&model, &options, &Stub::default())?;
            let plain = support::material(&missing, NAME)?.pbr_metallic_roughness();
            assert_eq!(
                plain.base_color_factor()[..3],
                [0.375; 3],
                "authored tint on read failure"
            );
        } else {
            assert!(loader.calls().is_empty(), "ambiguous panel");
        }
    }
    Ok(())
}
