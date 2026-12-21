// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_settings::ModelMaterials;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{materials, piece, resolve};

#[test]
fn empty_livery_slots_do_not_cover_the_underlying_paint() {
    let placeholder = |name| {
        TestMtlMaterial::new(name)
            .shader("Illum")
            .diffuse([1.0; 3])
            .specular([0.0; 3])
            .emissive([0.0; 3])
    };
    let flags = "%DECAL%DECAL_OPACITY_MAP";
    let library = materials(&TestMtl::multi(&[
        placeholder("custom").string_gen_mask(flags),
        placeholder("decal_shell"),
        placeholder("blank")
            .specular([1.0; 3])
            .string_gen_mask("%USE_DAMAGE_MAP%VERTCOLORS%DECAL"),
        placeholder("custom")
            .string_gen_mask(flags)
            .texture("TexSlot1", "logo_diff.tif"),
        placeholder("paint"),
        placeholder("decal")
            .string_gen_mask(flags)
            .diffuse([0.3; 3]),
    ]));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        for id in 0..6 {
            let surface = resolve(&piece(&library), id, mode);
            assert_eq!(surface.surface.is_some(), id >= 3, "{id} {mode:?}");
        }
    }
}

#[test]
fn unused_ship_slots_leave_the_hull_visible_in_both_modes() {
    let slot = |name| {
        TestMtlMaterial::new(name)
            .flags(0x0300_0080)
            .shader("Illum")
            .diffuse([1.0; 3])
            .specular([0.0; 3])
            .emissive([0.0; 3])
            .public_param("AlphaGlowCutoff", "0")
    };
    let library = materials(&TestMtl::multi(&[
        slot("free_slot04"),
        slot("free_slot04").texture("TexSlot1", "marking_diff.tif"),
        slot("free_slot04").glow(1.0),
        slot("free_slot04").diffuse([0.5; 3]),
        slot("free_slot04").surface_type("metal"),
        slot("white_paint"),
    ]));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        for id in 0..6 {
            let surface = resolve(&piece(&library), id, mode);
            assert_eq!(surface.surface.is_some(), id != 0, "slot {id} in {mode:?}");
        }
    }
}
