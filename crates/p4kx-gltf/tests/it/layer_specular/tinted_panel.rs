// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks authored tints on tiled panels without a palette binding.

use p4kx_gltf::GlbOptions;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::colour_samples::colours;
use super::{DIFFUSE, NAME};
use crate::layer_textures;
use crate::scene_support::{self, TestResult};
use crate::textures::support::{self, Stub};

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

#[test]
fn the_unbound_panel_multiplies_its_tile_by_the_authored_tint() -> TestResult {
    let mut model = scene_support::read_cube()?;
    let tile = TestMtlMaterial::new("paint")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.04; 3])
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot2", "objects/test/panel_ddna.tif")
        .texture("TexSlot7", "objects/test/detail_b.tif")
        .texture("TexSlot8", "objects/test/dust_blend.tif");
    let image = layer_textures::uniform([0, 255, 0, 255])?;
    let options = GlbOptions::default().with_colour_samples();
    for (parent, sampled) in [
        (panel(None, "0"), true),
        (panel(Some("0"), "0"), true),
        (panel(Some("0.5"), "0"), false),
        (panel(None, "1"), false),
        (panel(None, "0").alpha_test(0.5), false),
    ] {
        model.materials = layer_textures::status(
            &super::cube_materials(parent),
            vec![("layers/primary", TestMtl::single(&tile).cryxml())],
        );
        let loader = Stub::default().sized().with(DIFFUSE, &image);
        let glb = colours(&model, &options, &loader)?;
        let slot = support::material(&glb, NAME)?;
        let [red, green, blue, _] = slot.pbr_metallic_roughness().base_color_factor();
        assert_eq!(!loader.calls().is_empty(), sampled);
        if sampled {
            assert!(red == 0.0 && blue == 0.0);
            assert!((green - 0.375).abs() < 0.003);
            let missing = colours(&model, &options, &Stub::default())?;
            let plain = support::material(&missing, NAME)?.pbr_metallic_roughness();
            assert_eq!(plain.base_color_factor()[..3], [0.375; 3]);
        }
    }
    Ok(())
}
