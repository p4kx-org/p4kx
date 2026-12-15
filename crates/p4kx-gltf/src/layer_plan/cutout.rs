// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolves the sole candidate for cutout coverage before loading the images.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, MaterialLayer, TextureRole, TextureSlot};

use super::maps;
use crate::texture_roles;

fn flag(material: &Material, name: &str) -> bool {
    material
        .string_gen_mask
        .split('%')
        .any(|value| value == name)
}

fn diffuse_slot(slot: &TextureSlot) -> bool {
    slot.map == DIFFUSE_SLOT && p4kx_model::is_diffuse_map(&slot.map, &slot.file)
}

fn competing_map(material: &Material) -> bool {
    material.textures.iter().any(|slot| {
        matches!(
            material.texture_role(&slot.map, &slot.file),
            TextureRole::Diffuse | TextureRole::Mask | TextureRole::Stencil | TextureRole::Blend
        )
    })
}

fn disabled_wear(material: &Material, wear: &MaterialLayer) -> bool {
    let mut weights = material
        .public_params
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("WearBlendBase"));
    // The usual zero default also covers unreadable values, which cannot prove sole coverage.
    material.opacity.to_bits() == 1.0_f32.to_bits()
        && flag(material, "WEAR_LAYER")
        && flag(material, "PARALLAX_OCCLUSION_MAPPING")
        && wear
            .attribute("Name")
            .is_some_and(|name| name.eq_ignore_ascii_case("Wear"))
        && wear
            .surface
            .as_ref()
            .is_some_and(LayerSurface::is_layer_shader)
        && weights
            .next()
            .is_some_and(|(_, value)| value.trim().parse::<f32>() == Ok(0.0))
        && weights.next().is_none()
}

fn compatible_parent(material: &Material) -> bool {
    match material.textures.as_slice() {
        [] => !maps::uses_macro_ao(material),
        [slot] => {
            maps::uses_macro_ao(material)
                && diffuse_slot(slot)
                && texture_roles::canonical(&slot.file).is_some()
        }
        _ => false,
    }
}

/// Returns whether a primary layer can supply a hard surface's cutout mask.
///
/// The diffuse image also needs a decoded opacity channel. A macro map must load without one.
#[must_use]
pub fn uses_layer_cutout(material: &Material) -> bool {
    if !(material.alpha_test > 0.0
        && material.alpha_test <= 1.0
        && material.shader.eq_ignore_ascii_case("HardSurface"))
        || material.stencil().is_some()
        || flag(material, "STENCIL_MAP")
    {
        return false;
    }
    let primary = match material.layers.as_slice() {
        [layer] if !competing_map(material) => layer,
        [layer, wear] if disabled_wear(material, wear) && compatible_parent(material) => layer,
        _ => return false,
    };
    if !primary
        .attribute("Name")
        .is_some_and(|name| name.eq_ignore_ascii_case("Primary"))
    {
        return false;
    }
    let Some(surface) = primary.surface.as_ref().filter(|s| s.is_layer_shader()) else {
        return false;
    };
    let mut diffuse = surface.textures.iter().filter(|slot| {
        slot.map == DIFFUSE_SLOT || p4kx_model::is_diffuse_map(&slot.map, &slot.file)
    });
    diffuse.next().is_some_and(diffuse_slot) && diffuse.next().is_none()
}
