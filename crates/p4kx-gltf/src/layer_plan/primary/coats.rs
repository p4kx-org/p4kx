// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Validates the colour sources of two active coats.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, MaterialLayer, TextureRole};

use super::{flag, has_slots, inputs, panels, shared_image};
use crate::shading::preview;

fn displaced_pair(material: &Material, base: &MaterialLayer, wear: &MaterialLayer) -> bool {
    const FLAGS: &[&str] = &[
        "PARALLAX_OCCLUSION_MAPPING",
        "VERTCOLORS",
        "USE_DAMAGE_MAP",
        "WEAR_LAYER",
        "USE_SPECULAR_MAPS",
    ];
    const BLEND: (&str, TextureRole) = ("TexSlot8", TextureRole::Blend);
    const PAINT: &[(&str, TextureRole)] =
        &[super::COLOUR, super::NORMAL, super::DISPLACEMENT, BLEND];
    const WORN: &[(&str, TextureRole)] = &[
        super::COLOUR,
        super::NORMAL,
        super::DISPLACEMENT,
        super::REFLECTION,
        BLEND,
    ];
    let (Some(a), Some(b)) = (&base.surface, &wear.surface) else {
        return false;
    };
    material.textures.is_empty()
        && super::exactly_flags(material, FLAGS)
        && base.palette_entry.is_none()
        && wear.palette_entry.is_none()
        && base.palette_slot().is_some()
        && base.palette_slot() == wear.palette_slot()
        && a.is_layer_shader()
        && has_slots(a, PAINT)
        && has_slots(b, WORN)
        && shared_image(a, b, DIFFUSE_SLOT) == Some(false)
        && [super::NORMAL.0, super::DISPLACEMENT.0, BLEND.0]
            .iter()
            .all(|slot| shared_image(a, b, slot) == Some(true))
}

fn local_tile(layer: &MaterialLayer, surface: &LayerSurface) -> bool {
    layer.attribute("PaletteTint") == Some("0")
        && layer.palette_entry.is_none()
        && surface.is_layer_shader()
        && preview::white(surface.diffuse)
        && panels::panel_diffuse(surface)
}

fn shaded_pair(material: &Material, base: &MaterialLayer, wear: &MaterialLayer) -> bool {
    if !flag(material, "MACRO_AO_MAP")
        || !flag(material, "MACRO_NORMAL_MAP")
        || !material.string_gen_mask.split('%').all(|value| {
            super::panel_flag(value)
                || matches!(
                    value,
                    "MACRO_AO_MAP"
                        | "MACRO_NORMAL_MAP"
                        | "IRIDESCENCE"
                        | "MACRO_HEIGHT_MAP"
                        | "PARALLAX_OCCLUSION_MAPPING"
                        | "STENCIL_MAP"
                        | "STENCIL_AS_STICKER"
                )
        })
        || !(inputs::finish_maps(material)
            || (flag(material, "STENCIL_MAP") && super::finishes::reflection_maps(material)))
    {
        return false;
    }
    let (Some(a), Some(b)) = (&base.surface, &wear.surface) else {
        return false;
    };
    if local_tile(base, a) && local_tile(wear, b) {
        return shared_image(a, b, DIFFUSE_SLOT) == Some(true);
    }
    (flag(material, "IRIDESCENCE") || flag(material, "MACRO_HEIGHT_MAP"))
        && [base, wear].iter().all(|layer| {
            layer.palette_slot().is_some()
                && panels::painted_tile(layer)
                && panels::colour_tile(layer)
        })
}

const AUX: (&str, TextureRole) = ("TexSlot8", TextureRole::Other);
const WITH_AUX: &[(&str, TextureRole)] = &[super::COLOUR, super::NORMAL, AUX];
const REFLECTIVE: &[(&str, TextureRole)] = &[super::COLOUR, super::NORMAL, super::REFLECTION, AUX];

fn secondary(material: &Material, base: &MaterialLayer, top: &MaterialLayer) -> bool {
    let (Some(a), Some(b)) = (&base.surface, &top.surface) else {
        return false;
    };
    if !panels::painted_tile(base)
        || !panels::colour_tile(base)
        || !panels::colour_tile(top)
        || !has_slots(b, panels::COMPACT)
    {
        return false;
    }
    if flag(material, "MACRO_AO_MAP") {
        return panels::macro_layout(material, &["SECONDARY_LAYER"])
            && base.palette_slot() == top.palette_slot()
            && panels::painted_tile(top);
    }
    if !material.textures.is_empty()
        || !material
            .string_gen_mask
            .split('%')
            .all(|flag| super::panel_flag(flag) || flag == "SECONDARY_LAYER")
    {
        return false;
    }
    if top.attribute("PaletteTint") == Some("0") && top.palette_entry.is_none() {
        return has_slots(a, panels::COMPACT) && shared_image(a, b, AUX.0) == Some(true);
    }
    has_slots(a, WITH_AUX) && panels::painted_tile(top)
}

fn fixed_coat(surface: &LayerSurface) -> bool {
    surface.is_layer_shader()
        && preview::white(surface.diffuse)
        && has_slots(
            surface,
            &[
                super::NORMAL,
                ("TexSlot7", TextureRole::Detail),
                ("TexSlot8", TextureRole::Blend),
            ],
        )
}

fn plain_pair(base: &MaterialLayer, wear: &MaterialLayer, weight: f32) -> bool {
    let (Some(a), Some(b)) = (&base.surface, &wear.surface) else {
        return false;
    };
    if !panels::painted_tile(base) {
        return false;
    }
    if weight == 0.0 {
        return wear.attribute("PaletteTint") == Some("0")
            && wear.palette_entry.is_none()
            && has_slots(b, WITH_AUX)
            && panels::colour_tile(wear)
            && panels::panel_diffuse(a);
    }
    if !preview::has_paint(wear) {
        return false;
    }
    let same_paint = base.palette_slot() == wear.palette_slot();
    if has_slots(a, REFLECTIVE) && panels::colour_tile(base) {
        if fixed_coat(b) {
            return same_paint;
        }
        // A shared auxiliary image and normal identify the same surface on both coats.
        return has_slots(b, WITH_AUX)
            && panels::colour_tile(wear)
            && [super::NORMAL.0, AUX.0]
                .iter()
                .all(|slot| shared_image(a, b, slot) == Some(true));
    }
    same_paint
        && has_slots(a, super::AUXILIARY_METAL)
        && has_slots(
            b,
            &[
                super::COLOUR,
                super::NORMAL,
                super::REFLECTION,
                ("TexSlot8", TextureRole::Blend),
            ],
        )
        && panels::painted_tile(wear)
        && panels::colour_tile(wear)
}

// A neutral pattern on UV2 leaves vertex red available to mix the two painted tiles.
fn patterned_pair(material: &Material, base: &MaterialLayer, wear: &MaterialLayer) -> bool {
    const DETAIL: (&str, TextureRole) = ("TexSlot7", TextureRole::Detail);
    let Some((paint, worn)) = base.surface.as_ref().zip(wear.surface.as_ref()) else {
        return false;
    };
    inputs::requests_stencil_uvs(material)
        && material.string_gen_mask.split('%').all(|value| {
            super::panel_flag(value) || matches!(value, "STENCIL_MAP" | "USE_SPECULAR_MAPS")
        })
        && super::finishes::neutral_overlay(material, TextureRole::Other)
        && has_slots(paint, panels::PANEL)
        && has_slots(
            worn,
            &[super::COLOUR, super::NORMAL, super::REFLECTION, DETAIL],
        )
        && shared_image(paint, worn, DETAIL.0) == Some(true)
        && [base, wear]
            .iter()
            .all(|coat| panels::painted_tile(coat) && panels::colour_tile(coat))
}

fn stencil_coat(
    material: &Material,
    base: &MaterialLayer,
    wear: &MaterialLayer,
    weight: f32,
) -> bool {
    if !flag(material, "STENCIL_MAP")
        || !material
            .string_gen_mask
            .split('%')
            .all(|flag| super::panel_flag(flag) || flag == "STENCIL_MAP")
        || base.palette_slot() != wear.palette_slot()
        || !panels::painted_tile(base)
        || !panels::colour_tile(base)
        || !preview::has_paint(wear)
    {
        return false;
    }
    let (Some(a), Some(b)) = (&base.surface, &wear.surface) else {
        return false;
    };
    if shared_image(a, b, AUX.0) != Some(true) {
        return false;
    }
    if weight > 0.0 {
        return has_slots(a, panels::MATTE)
            && has_slots(b, super::AUXILIARY_METAL)
            && preview::black(b.diffuse)
            && super::finishes::wear_inputs(material);
    }
    if !inputs::requests_stencil_uvs(material)
        || shared_image(a, b, DIFFUSE_SLOT) != Some(true)
        || shared_image(a, b, super::NORMAL.0) != Some(true)
    {
        return false;
    }
    // A second mask breaks up the pattern on the separate coordinate set.
    match material.textures.len() {
        1 => {
            super::finishes::neutral_stencil(material)
                && inputs::mapped_as(material, p4kx_model::STENCIL_SLOT, TextureRole::Other)
        }
        2 => {
            inputs::mapped_as(material, p4kx_model::STENCIL_SLOT, TextureRole::Mask)
                && inputs::mapped_as(material, AUX.0, TextureRole::Mask)
        }
        _ => false,
    }
}

pub(super) fn mixed_panel(material: &Material) -> bool {
    if !flag(material, "USE_DAMAGE_MAP")
        || !flag(material, "VERTCOLORS")
        || material.glow != 0.0
        || !preview::black(material.emissive)
    {
        return false;
    }
    let Some((base, wear, weight)) = panels::panel_pair(material) else {
        return false;
    };
    if weight >= 1.0 {
        return false;
    }
    if flag(material, "SECONDARY_LAYER") {
        return weight > 0.0 && secondary(material, base, wear);
    }
    if material.textures.is_empty() && material.string_gen_mask.split('%').all(super::panel_flag) {
        return plain_pair(base, wear, weight);
    }
    stencil_coat(material, base, wear, weight)
        || (weight > 0.0
            && (patterned_pair(material, base, wear)
                || shaded_pair(material, base, wear)
                || displaced_pair(material, base, wear)))
}
