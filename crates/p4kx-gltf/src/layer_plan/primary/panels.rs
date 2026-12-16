// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolves weathered panel colour tiles and the shading shared by both layers.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, MaterialLayer, TextureRole};

use super::{COLOUR, NORMAL, diffuse_tile, exactly_flags, has_slots, opaque_surface, shared_image};
use crate::layer_plan::LayerPlan;
use crate::shading::preview;
use crate::texture_pixels;

pub(super) const PANEL: &[(&str, TextureRole)] = &[
    COLOUR,
    NORMAL,
    ("TexSlot7", TextureRole::Detail),
    ("TexSlot8", TextureRole::Blend),
];

pub(super) const MATTE: &[(&str, TextureRole)] = &[
    COLOUR,
    NORMAL,
    ("TexSlot7", TextureRole::Detail),
    ("TexSlot8", TextureRole::Other),
];

pub(super) const COMPACT: &[(&str, TextureRole)] =
    &[COLOUR, NORMAL, ("TexSlot8", TextureRole::Blend)];

pub(super) fn panel_diffuse(surface: &LayerSurface) -> bool {
    const DETAILED: &[(&str, TextureRole)] = &[
        COLOUR,
        NORMAL,
        ("TexSlot7", TextureRole::Other),
        ("TexSlot8", TextureRole::Blend),
    ];
    [COMPACT, DETAILED, PANEL, MATTE]
        .iter()
        .any(|layout| has_slots(surface, layout))
        && diffuse_tile(surface).is_some()
}

pub(super) fn macro_layout(material: &Material, extra_flags: &[&str]) -> bool {
    let normal = super::flag(material, "MACRO_NORMAL_MAP");
    let height = super::flag(material, "MACRO_HEIGHT_MAP");
    if height
        && !(normal && super::inputs::mapped_as(material, "TexSlot6", TextureRole::Displacement))
    {
        return false;
    }
    material.string_gen_mask.split('%').all(|value| {
        super::panel_flag(value)
            || extra_flags.contains(&value)
            || matches!(
                value,
                "MACRO_AO_MAP" | "MACRO_NORMAL_MAP" | "USE_SPECULAR_MAPS" | "MACRO_HEIGHT_MAP"
            )
    }) && material.textures.len() == 1 + usize::from(normal) + usize::from(height)
        && normal == macro_normal(material)
        && (super::macro_source(material).is_some()
            || super::maps::dedicated_ao(material).is_some())
}

fn local_colour(material: &Material, surface: &LayerSurface) -> bool {
    const TERRAIN: &[&str] = &[
        "PARALLAX_OCCLUSION_MAPPING",
        "USE_DAMAGE_MAP",
        "WEAR_LAYER",
        "TERRAIN_BLENDING",
    ];
    if material.textures.is_empty() {
        if exactly_flags(material, TERRAIN) {
            return has_slots(surface, PANEL) && diffuse_tile(surface).is_some();
        }
        return super::flag(material, "VERTCOLORS")
            && material.string_gen_mask.split('%').all(super::panel_flag)
            && (super::inputs::single_tile(material, surface) || panel_diffuse(surface));
    }
    // A macro shading map does not replace the tiled colour of the active coat.
    macro_layout(material, &[])
        && (panel_diffuse(surface)
            || (has_slots(surface, super::AUXILIARY_PANEL) && diffuse_tile(surface).is_some()))
}

/// Matches a single colour tile scaled by a local tint with no palette binding.
fn tinted_panel(material: &Material) -> bool {
    let primary = match material.layers.as_slice() {
        [primary] if !super::flag(material, "WEAR_LAYER") => primary,
        [primary, wear] if super::disabled_wear(material, wear) => primary,
        _ => return false,
    };
    opaque_surface(material)
        && material.glow == 0.0
        && preview::black(material.emissive)
        && primary
            .attribute("Name")
            .is_some_and(|s| s.eq_ignore_ascii_case("Primary"))
        && primary.attribute("PaletteTint") == Some("0")
        && primary.palette_entry.is_none()
        && primary.surface.as_ref().is_some_and(|surface| {
            surface.is_layer_shader()
                && preview::white(surface.diffuse)
                && texture_pixels::metal_share(surface.specular) == 0.0
                && local_colour(material, surface)
        })
}

pub(super) fn inactive_weathering(
    material: &Material,
    paint: &LayerSurface,
    wear: &MaterialLayer,
) -> bool {
    const FLAGS: &[&str] = &[
        "VERTCOLORS",
        "WEAR_LAYER",
        "USE_DAMAGE_MAP",
        "PARALLAX_OCCLUSION_MAPPING",
    ];
    exactly_flags(material, FLAGS)
        && has_slots(paint, PANEL)
        && wear.palette_entry.is_some()
        && wear.surface.as_ref().is_some_and(|surface| {
            preview::white(surface.diffuse)
                && has_slots(surface, COMPACT)
                && diffuse_tile(surface).is_some()
        })
}

pub(super) fn panel_pair(material: &Material) -> Option<(&MaterialLayer, &MaterialLayer, f32)> {
    let [base, top] = material.layers.as_slice() else {
        return None;
    };
    let secondary = super::flag(material, "SECONDARY_LAYER");
    let name = if secondary { "Secondary" } else { "Wear" };
    if secondary == super::flag(material, "WEAR_LAYER")
        || !base.attribute("Name")?.eq_ignore_ascii_case("Primary")
        || !top.attribute("Name")?.eq_ignore_ascii_case(name)
        || !super::opaque_coat(material)
    {
        return None;
    }
    Some((base, top, super::blend_weight(material, top)?))
}

fn tiled_wear(material: &Material) -> bool {
    let Some((base, wear, weight)) = panel_pair(material) else {
        return false;
    };
    weight > 0.0
        && weight < 1.0
        && material
            .string_gen_mask
            .split('%')
            .all(|flag| super::panel_flag(flag) || flag == "USE_SPECULAR_MAPS")
        && (wear.palette_slot().is_none() || base.palette_slot() == wear.palette_slot())
        && material.layers.iter().all(colour_tile)
}

pub(super) fn colour_tile(layer: &MaterialLayer) -> bool {
    (layer.attribute("PaletteTint") == Some("0") || layer.palette_entry.is_some())
        && layer.surface.as_ref().is_some_and(|surface| {
            surface.is_layer_shader()
                && super::diffuse_path(surface).is_some()
                && surface.textures.iter().all(|slot| {
                    !matches!(
                        TextureRole::of(&slot.map, &slot.file),
                        TextureRole::Mask | TextureRole::Stencil
                    )
                })
        })
}

fn palette_maps(material: &Material, wear: &MaterialLayer, weight: f32) -> bool {
    if super::flag(material, "MACRO_AO_MAP") {
        return (weight == 0.0 || super::flag(material, "USE_DAMAGE_MAP"))
            && macro_layout(
                material,
                &["USE_UV2_FOR_MACRO_MAPS", "PARALLAX_OCCLUSION_MAPPING"],
            );
    }
    // A displaced base with inactive wear needs the dedicated height and palette checks.
    if weight == 0.0
        && material.layers.iter().any(|layer| {
            layer.surface.as_ref().is_some_and(|s| {
                s.textures
                    .iter()
                    .any(|slot| TextureRole::of(&slot.map, &slot.file) == TextureRole::Displacement)
            })
        })
    {
        return false;
    }
    // A uniform metallic reflection has no diffuse contribution to sample.
    material.textures.is_empty()
        && super::flag(material, "USE_DAMAGE_MAP")
        && preview::primary_lighting(material) != preview::PreviewLighting::Metal
        && material.string_gen_mask.split('%').all(|value| {
            super::panel_flag(value)
                || matches!(
                    value,
                    "USE_SPECULAR_MAPS" | "PARALLAX_OCCLUSION_MAPPING" | "TERRAIN_BLENDING"
                )
        })
        && (wear.palette_entry.is_some()
            || (weight == 0.0
                && wear.attribute("PaletteTint") == Some("0")
                && wear.surface.as_ref().is_some_and(|surface| {
                    !surface
                        .textures
                        .iter()
                        .any(|slot| slot.map.eq_ignore_ascii_case(DIFFUSE_SLOT))
                })))
}

pub(super) fn tiled_palette(material: &Material) -> bool {
    if let [base] = material.layers.as_slice() {
        return opaque_surface(material)
            && material.glow == 0.0
            && preview::black(material.emissive)
            && !super::flag(material, "WEAR_LAYER")
            && super::flag(material, "USE_DAMAGE_MAP")
            && base
                .attribute("Name")
                .is_some_and(|s| s.eq_ignore_ascii_case("Primary"))
            && base.palette_slot().is_some()
            && painted_tile(base)
            && colour_tile(base)
            && ((super::flag(material, "MACRO_AO_MAP")
                && macro_layout(material, &["PARALLAX_OCCLUSION_MAPPING"]))
                || (macro_normal(material)
                    && super::relief_panel(material)
                    && base.surface.as_ref().and_then(diffuse_tile).is_some()));
    }
    if !super::flag(material, "WEAR_LAYER") {
        return false;
    }
    let Some((base, wear, weight)) = panel_pair(material) else {
        return false;
    };
    material.glow == 0.0
        && preview::black(material.emissive)
        && palette_maps(material, wear, weight)
        && base.palette_slot().is_some()
        && painted_tile(base)
        && palette_tiles(material, base, wear, weight)
}

fn palette_tiles(
    material: &Material,
    base: &MaterialLayer,
    wear: &MaterialLayer,
    weight: f32,
) -> bool {
    if weight == 0.0 {
        return colour_tile(base);
    }
    if weight >= 1.0 {
        return false;
    }
    if !colour_tile(base) {
        return super::finishes::wear_over_solid(base, wear);
    }
    // Without a parent map, the resolved paint alone modulates both colour tiles.
    let same_paint = base.palette_slot() == wear.palette_slot()
        || (material.textures.is_empty() && base.palette_entry == wear.palette_entry);
    same_paint && ((painted_tile(wear) && colour_tile(wear)) || super::finishes::dark_wear(wear))
}

/// Matches an active secondary finish or wear over solid or textured paint.
pub(crate) fn blended_panel(material: &Material, tiles: &[LayerPlan]) -> bool {
    material.textures.is_empty()
        && !super::flag(material, "STENCIL_MAP")
        && tiles.len() == 2
        && tiles
            .iter()
            .all(|tile| !tile.cutout && tile.normal.is_some() && tile.specular_map.is_none())
        && material.glow == 0.0
        && preview::black(material.emissive)
        && super::flag(material, "USE_DAMAGE_MAP")
        && tiles.iter().all(|tile| tile.diffuse.is_some())
        && tiled_wear(material)
        && preview::preview_needs_sample(material)
}

pub(super) fn painted_tile(layer: &MaterialLayer) -> bool {
    preview::has_paint(layer)
        && layer.surface.as_ref().is_some_and(|surface| {
            surface.is_layer_shader()
                && !preview::black(surface.diffuse)
                && !preview::chromatic(surface.diffuse)
                && surface.textures.iter().any(|slot| {
                    slot.map.eq_ignore_ascii_case(NORMAL.0)
                        && TextureRole::of(&slot.map, &slot.file) == NORMAL.1
                        && crate::texture_roles::canonical(&slot.file).is_some()
                })
        })
}

/// Checks that every contributing layer uses the same palette reflection.
pub(crate) fn shared_reflection(material: &Material) -> bool {
    let Some((base, top, weight)) = panel_pair(material) else {
        return false;
    };
    if base.palette_slot().is_none()
        || !painted_tile(base)
        || !super::finishes::reflection_maps(material)
    {
        return false;
    }
    let same_paint = base.palette_slot() == top.palette_slot() && preview::has_paint(top);
    if weight == 0.0 {
        return same_paint
            || (super::flag(material, "USE_DAMAGE_MAP")
                && (top.attribute("PaletteTint") == Some("0") || top.palette_entry.is_some()));
    }
    same_paint && painted_tile(top)
}

fn macro_normal(material: &Material) -> bool {
    material.textures.iter().any(|slot| {
        slot.map.eq_ignore_ascii_case("TexSlot3")
            && material.texture_role(&slot.map, &slot.file) == TextureRole::Normal
    })
}

/// Matches layered paint whose contributing tiles have unambiguous colour sources.
pub(crate) fn weathered_panel(material: &Material) -> bool {
    super::translucent_tile(material)
        || tinted_panel(material)
        || tiled_palette(material)
        || macro_normal_pair(material)
        || super::finishes::tiled_overlay(material)
        || super::inputs::decorated_panel(material)
        || super::coats::mixed_panel(material)
}

fn macro_normal_pair(material: &Material) -> bool {
    const NORMAL_ONLY: &[&str] = &["MACRO_NORMAL_MAP", "USE_DAMAGE_MAP", "WEAR_LAYER"];
    const SHADED: &[&str] = &[
        "MACRO_AO_MAP",
        "MACRO_NORMAL_MAP",
        "VERTCOLORS",
        "WEAR_LAYER",
        "USE_DAMAGE_MAP",
        "USE_DETAIL_MAPS",
    ];
    let [base, wear] = material.layers.as_slice() else {
        return false;
    };
    let (Some(primary), Some(worn)) = (&base.surface, &wear.surface) else {
        return false;
    };
    let weight = material.wear_blend();
    if !(weight > 0.0
        && weight < 1.0
        && macro_normal(material)
        && opaque_surface(material)
        && material.glow == 0.0
        && preview::black(material.emissive)
        && base
            .attribute("Name")
            .is_some_and(|s| s.eq_ignore_ascii_case("Primary"))
        && preview::has_paint(base)
        && primary.is_layer_shader()
        && preview::white(primary.diffuse)
        && has_slots(primary, PANEL)
        && wear
            .attribute("Name")
            .is_some_and(|s| s.eq_ignore_ascii_case("Wear"))
        && worn.is_layer_shader())
    {
        return false;
    }
    if material.textures.len() == 1 {
        return exactly_flags(material, NORMAL_ONLY)
            && base.palette_slot() == wear.palette_slot()
            && wear.palette_entry.is_some()
            && preview::white(worn.diffuse)
            && has_slots(worn, PANEL)
            && shared_image(primary, worn, DIFFUSE_SLOT) == Some(true);
    }
    material.textures.len() == 2
        && exactly_flags(material, SHADED)
        && material.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(DIFFUSE_SLOT)
                && p4kx_model::is_diffuse_map(&slot.map, &slot.file)
                && !crate::is_colour_atlas(&slot.file)
                && crate::texture_roles::canonical(&slot.file).is_some()
        })
        && wear.palette_slot().is_none()
        && !preview::chromatic(worn.diffuse)
        && texture_pixels::metal_share(worn.specular) == 0.0
        && has_slots(worn, &[COLOUR, NORMAL])
        && diffuse_tile(primary).is_some()
        && diffuse_tile(worn).is_some()
}
