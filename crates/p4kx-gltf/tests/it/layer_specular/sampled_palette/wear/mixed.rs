// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks distinct secondary paint and shading on textured and solid coats.

use super::macro_paint::{OCCLUSION, WORN, check_palette, check_tiles};
use super::{DIFFUSE, PAINT, dielectric_layer, panel_status, shared_tile_panel};
use crate::layer_specular::preview;
use crate::scene_support::TestResult;
use p4kx_model::{MaterialStatus, TintEntry, TintPalette};
use p4kx_testkit::TestMtlMaterial;

const NORMAL: &str = "objects/test/panel_ddna.dds";
const BLEND: &str = "objects/test/coating_blend.dds";
const AUXILIARY: &str = "objects/test/grime.dds";
const REFLECTION: &str = "objects/test/coat_spec.dds";
const DETAIL: &str = "objects/test/dust_detail.dds";

fn coat(image: &str, auxiliary: &str) -> TestMtlMaterial {
    dielectric_layer("panel")
        .texture("TexSlot1", image)
        .texture("TexSlot2", NORMAL)
        .texture("TexSlot8", auxiliary)
}

fn stencil(weight: &str) -> TestMtlMaterial {
    shared_tile_panel("1", weight)
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%STENCIL_MAP%USE_DETAIL_MAPS")
}

pub(super) fn check_fallback(status: &MaterialStatus) -> TestResult {
    let base = status
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("tile")?;
    let paint = palette().apply(base).ok_or("palette")?;
    assert!(
        !p4kx_gltf::preview_needs_sample(&paint),
        "ambiguous maps must keep the palette for {}",
        paint.string_gen_mask
    );
    Ok(())
}

pub(super) fn parallax_stencil() -> TestMtlMaterial {
    neutral(shared_tile_panel("1", "0.1"))
        .string_gen_mask("%PARALLAX_OCCLUSION_MAPPING%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%STENCIL_MAP%IRIDESCENCE")
        .texture("TexSlot7", "objects/test/motif_diff.dds")
}

fn neutral(parent: TestMtlMaterial) -> TestMtlMaterial {
    parent
        .public_param("StencilDiffuseColor", "1,1,1")
        .public_param("StencilDiffuseColor2", "1,1,1")
        .public_param("StencilDiffuseColor3", "1,1,1")
}

#[test]
fn the_stencil_inputs_on_a_separate_uv_set_leave_the_base_tile_visible() -> TestResult {
    let second = coat(DIFFUSE, AUXILIARY);
    let primary = second.clone().texture("TexSlot7", DETAIL);
    let parent = neutral(stencil("0"))
        .public_param("UseUV2ForStencil", "1")
        .texture("TexSlot7", "objects/test/stencil_pattern.dds");
    check_tiles(
        &panel_status(parent, &primary, &second),
        PAINT,
        [0.25, 0.5, 0.0],
        1,
    )?;
    let parent = stencil("0")
        .public_param("UseUV2ForStencil", "1")
        .texture("TexSlot7", "objects/test/stencil_mask.dds")
        .texture("TexSlot8", "objects/test/breakup_mask.dds");
    let primary = second.clone().texture("TexSlot6", REFLECTION);
    check_tiles(
        &panel_status(parent, &primary, &second),
        PAINT,
        [0.25, 0.5, 0.0],
        1,
    )
}

#[test]
fn the_neutral_stencil_keeps_the_constant_share_and_the_tile() -> TestResult {
    let primary = coat(DIFFUSE, AUXILIARY).texture("TexSlot7", DETAIL);
    let wear = dielectric_layer("wear")
        .diffuse([0.0; 3])
        .texture("TexSlot2", NORMAL)
        .texture("TexSlot6", REFLECTION)
        .texture("TexSlot8", AUXILIARY);
    let parent = stencil("0.25")
        .public_param("StencilTintOverride", "1")
        .texture("TexSlot7", "objects/test/stencil_mask.dds");
    let uncertain = panel_status(parent.clone(), &primary, &wear);
    check_fallback(&uncertain)?;
    check_tiles(
        &panel_status(neutral(parent), &primary, &wear),
        PAINT,
        [0.1875, 0.375, 0.0],
        1,
    )
}

#[test]
fn a_separate_neutral_finish_keeps_the_macro_shade_on_both_tiles() -> TestResult {
    const MASK: &str = "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%STENCIL_MAP%IRIDESCENCE%MACRO_AO_MAP%MACRO_NORMAL_MAP%USE_DETAIL_MAPS";
    let first = coat(DIFFUSE, BLEND).texture("TexSlot7", DETAIL);
    let second = dielectric_layer("wear")
        .texture("TexSlot1", WORN)
        .texture("TexSlot2", NORMAL);
    let stencil = |flags: &str| {
        neutral(shared_tile_panel("1", "0.25"))
            .string_gen_mask(flags)
            .texture("TexSlot7", "objects/test/motif_diff.dds")
    };
    let shaded = |flags: &str| {
        stencil(flags)
            .texture("TexSlot1", super::macro_paint::MACRO)
            .texture("TexSlot3", NORMAL)
    };
    for incomplete in [
        stencil(MASK),
        shaded(&format!("{MASK}%MACRO_HEIGHT_MAP")),
        shaded(&format!("{MASK}%PARALLAX_OCCLUSION_MAPPING")),
        shaded(&format!(
            "{MASK}%MACRO_HEIGHT_MAP%PARALLAX_OCCLUSION_MAPPING"
        )),
    ] {
        let status = panel_status(incomplete, &first, &second);
        check_fallback(&status)?;
    }
    let parent = shaded(MASK);
    check_tiles(
        &panel_status(parent, &first, &second),
        PAINT,
        [0.1875, 0.0, 0.1875],
        3,
    )
}

fn secondary(slot: &str) -> TestMtlMaterial {
    preview::painted_hull()
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER")
        .public_param("WearBlendBase", "0.5")
        .layer_with(&[
            ("Name", "Secondary"),
            ("Path", "layers/weathering.mtl"),
            ("PaletteTint", slot),
        ])
}

fn palette() -> TintPalette {
    TintPalette::new(
        "finish",
        [
            PAINT,
            TintEntry {
                tint: [0.125; 3],
                ..PAINT
            },
            PAINT,
        ],
        [1.0; 3],
    )
}

#[test]
fn secondary_paint_keeps_both_tints_and_the_shared_shading_image() -> TestResult {
    let second = coat(WORN, BLEND);
    let primary = coat(DIFFUSE, AUXILIARY);
    let status = panel_status(secondary("2"), &primary, &second);
    check_palette(&status, &palette(), [0.125, 0.3125, 0.0625], 2)?;
    let parent = secondary("1")
        .string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%SECONDARY_LAYER%MACRO_AO_MAP%MACRO_NORMAL_MAP%USE_DETAIL_MAPS%USE_SPECULAR_MAPS")
        .texture("TexSlot1", OCCLUSION)
        .texture("TexSlot3", NORMAL);
    let status = panel_status(parent, &primary, &second);
    check_tiles(&status, PAINT, [0.125, 0.0, 0.375], 3)
}

#[test]
fn a_common_blend_image_keeps_the_local_secondary_colour() -> TestResult {
    let primary = coat(DIFFUSE, BLEND);
    let worn = coat(WORN, BLEND).diffuse([0.25, 0.5, 0.75]);
    let status = panel_status(secondary("0"), &primary, &worn);
    check_tiles(&status, PAINT, [0.125, 0.5, 0.375], 2)
}

#[test]
fn a_shared_normal_and_auxiliary_image_allow_two_wear_colours() -> TestResult {
    let parent =
        shared_tile_panel("2", "0.5").string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER");
    let primary = coat(DIFFUSE, AUXILIARY).texture("TexSlot6", REFLECTION);
    let worn = coat(WORN, AUXILIARY);
    let status = panel_status(parent, &primary, &worn);
    check_palette(&status, &palette(), [0.125, 0.3125, 0.0625], 2)
}

#[test]
fn either_coat_can_supply_the_single_tile_of_a_mixed_finish() -> TestResult {
    let parent =
        shared_tile_panel("1", "0.25").string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER");
    let bare = dielectric_layer("plain").texture("TexSlot2", NORMAL);
    let primary = bare
        .clone()
        .texture("TexSlot6", REFLECTION)
        .texture("TexSlot8", AUXILIARY);
    let wear = coat(WORN, BLEND).texture("TexSlot6", REFLECTION);
    let status = panel_status(parent.clone(), &primary, &wear);
    check_tiles(&status, PAINT, [0.1875, 0.5, 0.75], 1)?;
    let primary = coat(DIFFUSE, AUXILIARY).texture("TexSlot6", REFLECTION);
    let wear = bare.texture("TexSlot7", DETAIL).texture("TexSlot8", BLEND);
    check_tiles(
        &panel_status(parent, &primary, &wear),
        PAINT,
        [0.25, 0.5, 0.1875],
        1,
    )
}

#[test]
fn an_inactive_local_overlay_leaves_the_detailed_palette_active() -> TestResult {
    let parent =
        shared_tile_panel("0", "0").string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER");
    let primary = coat(DIFFUSE, BLEND).texture("TexSlot7", "objects/test/grit.dds");
    let worn = coat(WORN, AUXILIARY);
    check_tiles(
        &panel_status(parent, &primary, &worn),
        PAINT,
        [0.25, 0.5, 0.0],
        1,
    )
}

#[test]
fn an_unknown_or_conflicting_input_keeps_the_palette_fallback() -> TestResult {
    let primary = coat(DIFFUSE, AUXILIARY).texture("TexSlot6", REFLECTION);
    let secondary_tile = coat(WORN, BLEND);
    let parent =
        shared_tile_panel("2", "0.5").string_gen_mask("%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER");
    for status in [
        panel_status(
            parent.clone(),
            &primary,
            &coat(WORN, "objects/test/other.dds"),
        ),
        panel_status(parent, &primary, &secondary_tile),
        panel_status(
            secondary("2").alpha_test(0.5),
            &coat(DIFFUSE, AUXILIARY),
            &secondary_tile,
        ),
        panel_status(
            secondary("2").texture("TexSlot8", BLEND),
            &coat(DIFFUSE, AUXILIARY),
            &secondary_tile,
        ),
    ] {
        check_fallback(&status)?;
    }
    Ok(())
}

#[test]
fn a_dedicated_occlusion_image_survives_a_height_input() -> TestResult {
    let flags = "%VERTCOLORS%USE_DAMAGE_MAP%WEAR_LAYER%USE_SPECULAR_MAPS%USE_DETAIL_MAPS%MACRO_AO_MAP%MACRO_NORMAL_MAP%MACRO_HEIGHT_MAP";
    let parent = shared_tile_panel("1", "0")
        .string_gen_mask(flags)
        .texture("TexSlot1", OCCLUSION)
        .texture("TexSlot3", NORMAL)
        .texture("TexSlot6", "objects/test/panel_displ.dds");
    let primary = coat(DIFFUSE, BLEND).texture("TexSlot7", DETAIL);
    check_tiles(
        &panel_status(parent, &primary, &primary),
        PAINT,
        [0.25, 0.0, 0.0],
        2,
    )
}
