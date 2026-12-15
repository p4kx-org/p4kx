// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects colour maps for opaque palette coats and their weathering.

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

fn opaque_surface(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("HardSurface")
        && material.alpha_test <= 0.0
        && material.opacity >= 1.0
        && !crate::material_alpha::uses_alpha(material)
        && material.stencil().is_none()
        && !flag(material, "STENCIL_MAP")
}

fn coat(material: &Material) -> Option<Coat<'_>> {
    if !opaque_surface(material) {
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
    diffuse_path(surface)
}

fn diffuse_path(surface: &LayerSurface) -> Option<String> {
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

fn has_slots(surface: &LayerSurface, layout: &[(&str, TextureRole)]) -> bool {
    surface.textures.len() == layout.len()
        && layout.iter().all(|(name, role)| {
            surface.textures.iter().any(|slot| {
                slot.map.eq_ignore_ascii_case(name)
                    && !slot.file.trim().is_empty()
                    && !slot.file.trim_start().starts_with('$')
                    && match role {
                        TextureRole::Specular => slot.is_layer_reflectance(false),
                        _ => TextureRole::of(&slot.map, &slot.file) == *role,
                    }
            })
        })
}

const COLOUR: (&str, TextureRole) = (DIFFUSE_SLOT, TextureRole::Diffuse);
const NORMAL: (&str, TextureRole) = ("TexSlot2", TextureRole::Normal);
const REFLECTION: (&str, TextureRole) = ("TexSlot6", TextureRole::Specular);
const DISPLACEMENT: (&str, TextureRole) = ("TexSlot3", TextureRole::Displacement);

fn displaced_panel(material: &Material, primary: &LayerSurface, wear: &LayerSurface) -> bool {
    const PAINT: &[(&str, TextureRole)] = &[
        COLOUR,
        NORMAL,
        DISPLACEMENT,
        REFLECTION,
        ("TexSlot8", TextureRole::Blend),
    ];
    const WEAR: &[(&str, TextureRole)] = &[COLOUR, NORMAL, DISPLACEMENT, REFLECTION];
    let allowed = material.string_gen_mask.split('%').all(|value| {
        matches!(
            value,
            "" | "VERTCOLORS"
                | "WEAR_LAYER"
                | "USE_DAMAGE_MAP"
                | "USE_DETAIL_MAPS"
                | "PARALLAX_OCCLUSION_MAPPING"
        )
    });
    // The blend mask is local to the primary surface.
    allowed
        && flag(material, "USE_DETAIL_MAPS")
        && flag(material, "USE_DAMAGE_MAP")
        && preview::white(wear.diffuse)
        && has_slots(primary, PAINT)
        && has_slots(wear, WEAR)
        && shared_image(primary, wear, DISPLACEMENT.0) == Some(true)
        && shared_image(primary, wear, DIFFUSE_SLOT) == Some(false)
}

fn shared_image(primary: &LayerSurface, wear: &LayerSurface, name: &str) -> Option<bool> {
    fn path(surface: &LayerSurface, name: &str) -> Option<String> {
        if name == DIFFUSE_SLOT {
            return diffuse_path(surface);
        }
        let slot = surface
            .textures
            .iter()
            .find(|slot| slot.map.eq_ignore_ascii_case(name))?;
        crate::texture_roles::canonical(&slot.file)
    }

    Some(path(primary, name)?.eq_ignore_ascii_case(&path(wear, name)?))
}

fn black_panel_wear(material: &Material, primary: &LayerSurface, wear: &LayerSurface) -> bool {
    const AUXILIARY: (&str, TextureRole) = ("TexSlot8", TextureRole::Other);
    const PRIMARY: &[(&str, TextureRole)] =
        &[COLOUR, NORMAL, ("TexSlot7", TextureRole::Detail), AUXILIARY];
    const WEATHERING: &[(&str, TextureRole)] = &[NORMAL, REFLECTION, AUXILIARY];

    // These inactive, unbound wear layers supply no competing base colour.
    preview::black(wear.diffuse)
        && material.string_gen_mask.split('%').all(|value| {
            matches!(
                value,
                "" | "VERTCOLORS" | "WEAR_LAYER" | "USE_DAMAGE_MAP" | "USE_DETAIL_MAPS"
            )
        })
        && has_slots(primary, PRIMARY)
        && (has_slots(wear, &[NORMAL]) || has_slots(wear, WEATHERING))
}

/// Matches a paint and wear pair whose two colour tiles share one macro multiplier.
pub(crate) fn weathered_macro(material: &Material) -> bool {
    const FLAGS: &[&str] = &[
        "MACRO_AO_MAP",
        "MACRO_NORMAL_MAP",
        "VERTCOLORS",
        "WEAR_LAYER",
        "USE_DAMAGE_MAP",
        "USE_DETAIL_MAPS",
    ];
    const BASE: &[(&str, TextureRole)] = &[
        COLOUR,
        NORMAL,
        ("TexSlot7", TextureRole::Detail),
        ("TexSlot8", TextureRole::Blend),
    ];
    let [base, wear] = material.layers.as_slice() else {
        return false;
    };
    let (Some(primary), Some(worn)) = (&base.surface, &wear.surface) else {
        return false;
    };
    let weight = material.wear_blend();
    material.textures.len() == 2
        && weight > 0.0
        && weight < 1.0
        && opaque_surface(material)
        && material.glow == 0.0
        && preview::black(material.emissive)
        && exactly_flags(material, FLAGS)
        && material.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(DIFFUSE_SLOT)
                && p4kx_model::is_diffuse_map(&slot.map, &slot.file)
                && !crate::is_colour_atlas(&slot.file)
                && crate::texture_roles::canonical(&slot.file).is_some()
        })
        && material.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case("TexSlot3")
                && material.texture_role(&slot.map, &slot.file) == TextureRole::Normal
        })
        && base
            .attribute("Name")
            .is_some_and(|s| s.eq_ignore_ascii_case("Primary"))
        && preview::has_paint(base)
        && primary.is_layer_shader()
        && preview::white(primary.diffuse)
        && has_slots(primary, BASE)
        && diffuse_tile(primary).is_some()
        && wear
            .attribute("Name")
            .is_some_and(|s| s.eq_ignore_ascii_case("Wear"))
        && wear.palette_slot().is_none()
        && worn.is_layer_shader()
        && !preview::chromatic(worn.diffuse)
        && texture_pixels::metal_share(worn.specular) == 0.0
        && has_slots(worn, &[COLOUR, NORMAL])
        && diffuse_tile(worn).is_some()
}

fn exactly_flags(material: &Material, flags: &[&str]) -> bool {
    flags.iter().all(|value| flag(material, value))
        && material
            .string_gen_mask
            .split('%')
            .all(|value| value.is_empty() || flags.contains(&value))
}

fn single_tile(material: &Material, primary: &LayerSurface) -> bool {
    const SLOTS: &[(&str, TextureRole)] = &[
        COLOUR,
        NORMAL,
        ("TexSlot7", TextureRole::Other),
        ("TexSlot8", TextureRole::Other),
    ];
    // These auxiliary slots contribute neither base colour nor per-vertex coverage.
    !material.reads_vertex_colours()
        && material.glow == 0.0
        && preview::black(material.emissive)
        && exactly_flags(
            material,
            &["VERTCOLORS", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS"],
        )
        && has_slots(primary, SLOTS)
        && diffuse_tile(primary).is_some()
}

/// Identifies the colour source of a tiled primary coat with no active wear layer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TileColour {
    Diffuse,
    Reflection,
}

pub(crate) fn tile_colour(material: &Material) -> Option<TileColour> {
    if !material.textures.is_empty() {
        return None;
    }
    let Coat { paint, surface } = coat(material)?;
    if !preview::white(surface.diffuse)
        || preview::white(paint.tint)
        || texture_pixels::metal_share(paint.specular) > 0.0
    {
        return None;
    }
    let coloured = preview::chromatic(paint.specular);
    let [base, wear] = material.layers.as_slice() else {
        return (!coloured && single_tile(material, surface)).then_some(TileColour::Diffuse);
    };
    let same_slot = base.palette_slot() == wear.palette_slot();
    let wear_surface = wear.surface.as_ref()?;
    if flag(material, "PARALLAX_OCCLUSION_MAPPING")
        && same_slot
        && !coloured
        && displaced_panel(material, surface, wear_surface)
    {
        return Some(TileColour::Diffuse);
    }
    if !flag(material, "VERTCOLORS") {
        return None;
    }
    let tile = diffuse_tile(surface)?;
    if !same_slot
        && wear
            .attribute("PaletteTint")
            .is_some_and(|value| value.trim() != "0")
    {
        return None;
    }
    let needs_match =
        coloured || (!same_slot && !black_panel_wear(material, surface, wear_surface));
    if needs_match && !diffuse_tile(wear_surface)?.eq_ignore_ascii_case(&tile) {
        return None;
    }
    if preview::preview_lighting(material) == preview::PreviewLighting::Metal {
        Some(TileColour::Reflection)
    } else {
        Some(TileColour::Diffuse)
    }
}
