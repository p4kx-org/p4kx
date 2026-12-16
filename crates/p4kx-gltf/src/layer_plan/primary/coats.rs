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
        || !inputs::finish_maps(material)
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

pub(super) fn active_pair(material: &Material) -> bool {
    if !flag(material, "USE_DAMAGE_MAP")
        || !flag(material, "VERTCOLORS")
        || !flag(material, "WEAR_LAYER")
        || material.glow != 0.0
        || !preview::black(material.emissive)
    {
        return false;
    }
    let Some((base, wear, weight)) = panels::panel_pair(material) else {
        return false;
    };
    weight > 0.0
        && weight < 1.0
        && (shaded_pair(material, base, wear) || displaced_pair(material, base, wear))
}
