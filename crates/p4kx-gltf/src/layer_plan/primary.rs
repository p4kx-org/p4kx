// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selects colour maps for opaque palette coats and their weathering.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, MaterialLayer, TextureRole, TintEntry};

use super::maps;
use crate::shading::preview;
use crate::texture_pixels;
use crate::texture_roles::{self, Source};

mod coats;
mod finishes;
mod inputs;
mod panels;
pub(crate) use finishes::{blended_reflection, composite, reflected_wear, translucent_tile};
pub(crate) use inputs::{flat_reflection, requests_stencil_uvs};
pub(crate) use panels::{blended_panel, shared_reflection, weathered_panel};

pub(super) fn flag(material: &Material, name: &str) -> bool {
    material
        .string_gen_mask
        .split('%')
        .any(|value| value == name)
}

/// Checks the authored wear pair independently of the images selected for the bake.
pub(crate) fn vertex_wear(material: &Material) -> bool {
    flag(material, "VERTCOLORS")
        && flag(material, "WEAR_LAYER")
        && material.shares_layers_by_vertex_colours()
        && panels::panel_pair(material).is_some_and(|(_, _, weight)| weight > 0.0 && weight < 1.0)
        && !competing_stencil(material)
        && material.glow == 0.0
        && preview::black(material.emissive)
}

pub(crate) fn competing_stencil(material: &Material) -> bool {
    flag(material, "STENCIL_MAP")
        && !(material.layers.len() == 2 && (weathered_panel(material) || reflected_wear(material)))
}

fn wear_weight(material: &Material, wear: &MaterialLayer) -> Option<f32> {
    if !flag(material, "WEAR_LAYER") || !wear.attribute("Name")?.eq_ignore_ascii_case("Wear") {
        return None;
    }
    blend_weight(material, wear)
}

fn blend_weight(material: &Material, overlay: &MaterialLayer) -> Option<f32> {
    if material.opacity.to_bits() != 1.0_f32.to_bits() {
        return None;
    }
    declared_weight(material, overlay)
}

fn declared_weight(material: &Material, overlay: &MaterialLayer) -> Option<f32> {
    let mut weights = material
        .public_params
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("WearBlendBase"));
    // The default weight also covers unreadable values, which cannot prove sole coverage.
    let weight = weights.next()?.1.trim().parse::<f32>().ok()?;
    (overlay
        .surface
        .as_ref()
        .is_some_and(LayerSurface::is_layer_shader)
        && weights.next().is_none()
        && (0.0..=1.0).contains(&weight))
    .then_some(weight)
}

pub(super) fn disabled_wear(material: &Material, wear: &MaterialLayer) -> bool {
    wear_weight(material, wear) == Some(0.0)
}

struct Coat<'material> {
    surface: &'material LayerSurface,
    paint: TintEntry,
}

fn opaque_surface(material: &Material) -> bool {
    opaque_coat(material) && !flag(material, "STENCIL_MAP")
}

fn opaque_coat(material: &Material) -> bool {
    material.shader.eq_ignore_ascii_case("HardSurface")
        && material.alpha_test <= 0.0
        && material.opacity >= 1.0
        && !crate::material_alpha::uses_alpha(material)
        && material.stencil().is_none()
}

/// Returns the sole layer, ignoring a wear overlay with an explicit zero weight.
pub(crate) fn sole_layer(material: &Material) -> Option<&MaterialLayer> {
    match material.layers.as_slice() {
        [primary] => Some(primary),
        [primary, wear] if disabled_wear(material, wear) => Some(primary),
        _ => None,
    }
}

fn coat(material: &Material) -> Option<Coat<'_>> {
    if !opaque_surface(material) {
        return None;
    }
    let primary = sole_layer(material)?;
    let surface = primary.surface.as_ref()?;
    let paint = primary.palette_entry?;
    (primary.attribute("Name")?.eq_ignore_ascii_case("Primary")
        && preview::has_paint(primary)
        && surface.is_layer_shader())
    .then_some(Coat { surface, paint })
}

/// Selects the sole colour multiplier of a solid palette coat.
pub(crate) fn macro_map(material: &Material) -> Option<(Source, f32)> {
    if !maps::uses_macro_ao(material) {
        return None;
    }
    let reflective = preview::primary_lighting(material) == preview::PreviewLighting::Metal;
    // Identical metallic paint on every active tile leaves only the parent's occlusion.
    if reflective && panels::tiled_palette(material) {
        return macro_source(material);
    }
    let Coat { paint, surface } = coat(material)?;
    if preview::black(paint.tint) && !reflective {
        return None;
    }
    let palette_only = inputs::palette_reflection(material, surface)
        || (flag(material, "USE_SPECULAR_MAPS") && finishes::reflected_panel(surface));
    if !palette_only
        && surface.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case(DIFFUSE_SLOT) || slot.is_layer_reflectance(false)
        })
    {
        return None;
    }
    macro_source(material)
}

fn macro_source(material: &Material) -> Option<(Source, f32)> {
    let mut diffuse = None;
    for slot in &material.textures {
        match material.texture_role(&slot.map, &slot.file) {
            TextureRole::Normal => {}
            TextureRole::Diffuse if diffuse.is_none() => diffuse = Some(&slot.file),
            _ => return None,
        }
    }
    let source = texture_roles::sources(material).diffuse?;
    if source.file != diffuse?.as_str() || crate::is_colour_atlas(&source.path) {
        return None;
    }
    let scale = maps::macro_scale(material, &source)?;
    Some((source, scale))
}

/// Matches a bare metallic finish whose only colour source is a reflection tile.
pub(crate) fn polished_panel(material: &Material) -> bool {
    let Some(coat) = sole_layer(material) else {
        return false;
    };
    let Some(surface) = &coat.surface else {
        return false;
    };
    opaque_surface(material)
        && material.glow == 0.0
        && preview::black(material.emissive)
        && coat
            .attribute("Name")
            .is_some_and(|s| s.eq_ignore_ascii_case("Primary"))
        && coat.attribute("PaletteTint") == Some("0")
        && coat.palette_entry.is_none()
        && surface.is_layer_shader()
        && preview::black(surface.diffuse)
        && ((finishes::reflection_layout(material, surface) && macro_source(material).is_some())
            || (material.layers.len() == 1
                && material.textures.is_empty()
                && exactly_flags(material, &["USE_DETAIL_MAPS"])
                && has_slots(surface, AUXILIARY_METAL)))
}

pub(crate) fn polished(material: &Material, layers: &[super::LayerPlan]) -> bool {
    let [tile] = layers else {
        return false;
    };
    tile.at == 0
        && !tile.cutout
        && tile.forces_metallic_reflectance()
        && tile
            .specular_map
            .as_ref()
            .is_some_and(|(image, _)| !crate::is_colour_atlas(&image.path))
        && polished_panel(material)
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
    texture_roles::canonical(&slot.file)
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
const AUXILIARY_METAL: &[(&str, TextureRole)] =
    &[NORMAL, REFLECTION, ("TexSlot8", TextureRole::Other)];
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
        texture_roles::canonical(&slot.file)
    }

    Some(path(primary, name)?.eq_ignore_ascii_case(&path(wear, name)?))
}

fn panel_flag(value: &str) -> bool {
    matches!(
        value,
        "" | "VERTCOLORS" | "WEAR_LAYER" | "USE_DAMAGE_MAP" | "USE_DETAIL_MAPS"
    )
}

fn black_panel_wear(material: &Material, primary: &LayerSurface, wear: &LayerSurface) -> bool {
    // These inactive, unbound wear layers supply no competing base colour.
    preview::black(wear.diffuse)
        && material.string_gen_mask.split('%').all(panel_flag)
        && has_slots(primary, panels::MATTE)
        && (has_slots(wear, &[NORMAL]) || has_slots(wear, AUXILIARY_METAL))
}

fn exactly_flags(material: &Material, flags: &[&str]) -> bool {
    flags.iter().all(|value| flag(material, value))
        && material
            .string_gen_mask
            .split('%')
            .all(|value| value.is_empty() || flags.contains(&value))
}

const AUXILIARY_PANEL: &[(&str, TextureRole)] = &[
    COLOUR,
    NORMAL,
    ("TexSlot7", TextureRole::Other),
    ("TexSlot8", TextureRole::Other),
];

fn relief_panel(material: &Material) -> bool {
    const FLAGS: &[&str] = &[
        "MACRO_NORMAL_MAP",
        "VERTCOLORS",
        "MACRO_HEIGHT_MAP",
        "USE_DAMAGE_MAP",
        "TERRAIN_BLENDING",
    ];
    exactly_flags(material, FLAGS)
        && material.textures.len() == 2
        && material.textures.iter().any(|slot| {
            slot.map.eq_ignore_ascii_case("TexSlot6")
                && matches!(
                    material.texture_role(&slot.map, &slot.file),
                    TextureRole::Detail | TextureRole::Displacement
                )
        })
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
        || preview::black(paint.tint)
        || preview::white(paint.tint)
        || texture_pixels::metal_share(paint.specular) > 0.0
    {
        return None;
    }
    let coloured = preview::chromatic(paint.specular);
    let [base, wear] = material.layers.as_slice() else {
        return (preview::primary_lighting(material) != preview::PreviewLighting::Metal
            && inputs::single_tile(material, surface))
        .then_some(TileColour::Diffuse);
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
    if !same_slot && !coloured && panels::inactive_weathering(material, surface, wear) {
        return Some(TileColour::Diffuse);
    }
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
    if preview::primary_lighting(material) == preview::PreviewLighting::Metal {
        Some(TileColour::Reflection)
    } else {
        Some(TileColour::Diffuse)
    }
}
