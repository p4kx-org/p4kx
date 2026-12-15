// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects paint whose only active layer is the primary coat.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, MaterialLayer, TextureRole, TintEntry};

use super::maps;
use crate::shading::preview;
use crate::texture_pixels;

pub(super) fn flag(material: &Material, name: &str) -> bool {
    material
        .string_gen_mask
        .split('%')
        .any(|value| value == name)
}

pub(super) fn disabled_wear(material: &Material, wear: &MaterialLayer) -> bool {
    let mut weights = material
        .public_params
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("WearBlendBase"));
    // The usual zero default also covers unreadable values, which cannot prove sole coverage.
    material.opacity.to_bits() == 1.0_f32.to_bits()
        && flag(material, "WEAR_LAYER")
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

struct Coat<'material> {
    surface: &'material LayerSurface,
    paint: TintEntry,
}

fn coat(material: &Material) -> Option<Coat<'_>> {
    if !material.shader.eq_ignore_ascii_case("HardSurface")
        || material.alpha_test > 0.0
        || material.opacity < 1.0
        || crate::material_alpha::uses_alpha(material)
        || material.stencil().is_some()
        || flag(material, "STENCIL_MAP")
    {
        return None;
    }
    let primary = match material.layers.as_slice() {
        [primary] => primary,
        [primary, wear] if disabled_wear(material, wear) => primary,
        _ => return None,
    };
    let surface = primary.surface.as_ref()?;
    let paint = primary.palette_entry?;
    (primary.attribute("Name")?.eq_ignore_ascii_case("Primary")
        && preview::has_paint(primary)
        && !preview::black(paint.tint)
        && surface.is_layer_shader())
    .then_some(Coat { surface, paint })
}

/// Selects the sole colour multiplier of a solid palette coat.
pub(crate) fn macro_map(material: &Material) -> Option<String> {
    if !maps::uses_macro_ao(material) {
        return None;
    }
    let surface = coat(material)?.surface;
    if surface
        .textures
        .iter()
        .any(|slot| slot.map.eq_ignore_ascii_case(DIFFUSE_SLOT) || slot.is_layer_reflectance(false))
    {
        return None;
    }
    let mut diffuse = None;
    for slot in &material.textures {
        match material.texture_role(&slot.map, &slot.file) {
            TextureRole::Normal => {}
            TextureRole::Diffuse if diffuse.is_none() => diffuse = Some(&slot.file),
            _ => return None,
        }
    }
    let path = crate::texture_roles::canonical(diffuse?)?;
    (!crate::is_colour_atlas(&path)).then_some(path)
}

fn diffuse_tile(surface: &LayerSurface) -> Option<String> {
    if surface.textures.iter().any(|slot| {
        slot.is_layer_reflectance(false)
            || TextureRole::of(&slot.map, &slot.file) == TextureRole::Specular
    }) {
        return None;
    }
    let mut diffuse = surface
        .textures
        .iter()
        .filter(|slot| slot.map.eq_ignore_ascii_case(DIFFUSE_SLOT));
    let slot = diffuse.next()?;
    if diffuse.next().is_some()
        || !p4kx_model::is_diffuse_map(&slot.map, &slot.file)
        || crate::is_colour_atlas(&slot.file)
    {
        return None;
    }
    crate::texture_roles::canonical(&slot.file)
}

/// Returns whether a dielectric palette multiplies one unambiguous colour tile.
pub(crate) fn uses_painted_tile(material: &Material) -> bool {
    let [base, wear] = material.layers.as_slice() else {
        return false;
    };
    if !material.textures.is_empty() || !flag(material, "VERTCOLORS") {
        return false;
    }
    let Some(Coat { paint, surface }) = coat(material) else {
        return false;
    };
    if !preview::white(surface.diffuse)
        || preview::white(paint.tint)
        || preview::chromatic(paint.specular)
        || texture_pixels::metal_share(paint.specular) > 0.0
    {
        return false;
    }
    let Some(tile) = diffuse_tile(surface) else {
        return false;
    };
    if base.palette_slot() == wear.palette_slot() {
        return true;
    }
    // Unbound wear can confirm the same tile without contributing its own tint.
    wear.attribute("PaletteTint")
        .is_none_or(|value| value.trim() == "0")
        && wear
            .surface
            .as_ref()
            .and_then(diffuse_tile)
            .is_some_and(|path| path.eq_ignore_ascii_case(&tile))
}
