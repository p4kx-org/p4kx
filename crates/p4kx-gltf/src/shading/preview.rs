// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{Material, MaterialLayer};

use super::{Layer, Shaded, is_dark_metal, mix_layers, plain, shaded_layers, unit};
use crate::layer_plan::primary as primary_paint;
use crate::texture_pixels::metal_share;
use crate::texture_roles;

pub(crate) fn chromatic([red, green, blue]: [f32; 3]) -> bool {
    red.max(green).max(blue) - red.min(green).min(blue) > f32::EPSILON
}

pub(crate) fn white(rgb: [f32; 3]) -> bool {
    rgb.into_iter().all(|channel| channel >= 1.0)
}

pub(crate) fn black(rgb: [f32; 3]) -> bool {
    rgb.into_iter().all(|channel| channel <= 0.0)
}

pub(crate) fn has_paint(layer: &MaterialLayer) -> bool {
    layer.palette_entry.is_some_and(|paint| {
        // Unit multipliers leave both colour maps unchanged.
        !white(paint.tint) || !white(paint.specular)
    })
}

/// Returns whether flat preview colours need a sample from the material's maps.
#[must_use]
pub fn preview_needs_sample(material: &Material) -> bool {
    if material.is_glass() || crate::runtime_effects::uses_animated_noise(material) {
        return false;
    }
    let Some(primary) = material.layers.first() else {
        return !material.tinted;
    };
    if needs_map(primary)
        || primary_paint::polished_panel(material)
        || primary_paint::macro_map(material).is_some()
        || primary_paint::weathered_panel(material)
        || primary_paint::reflected_wear(material)
        || primary_paint::tile_colour(material) == Some(primary_paint::TileColour::Diffuse)
    {
        return true;
    }
    // A masked or worn layer can contribute its own maps over a painted base.
    material.layers.iter().skip(1).any(needs_map)
        && crate::layer_plan::preview_layers(material).is_some_and(|plan| {
            plan.layers.iter().any(|layer| {
                layer.at > 0
                    && (layer.diffuse.is_some() || layer.specular_map.is_some())
                    && material.layers.get(layer.at).is_some_and(needs_map)
            })
        })
}

pub(crate) fn allows_colour_sample(layer: &MaterialLayer) -> bool {
    !has_paint(layer)
        || (layer.palette_entry.is_some_and(|paint| {
            white(paint.tint) && !chromatic(paint.specular) && metal_share(paint.specular) == 0.0
        }) && layer.surface.as_ref().is_some_and(|surface| {
            surface
                .textures
                .iter()
                .any(|map| p4kx_model::is_diffuse_map(&map.map, &map.file))
        }))
}

fn needs_map(layer: &MaterialLayer) -> bool {
    allows_colour_sample(layer)
        && layer.surface.as_ref().is_some_and(|surface| {
            white(surface.diffuse)
                || metal_share(surface.specular) >= 1.0
                || layer.palette_entry.is_some()
        })
}

/// The reflection model of the primary layer in the assembly preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PreviewLighting {
    /// The base colour describes diffusely reflected light.
    Diffuse,
    /// The base colour describes bare metal reflectance.
    Metal,
    /// A dielectric finish adds its neutral normal-incidence reflectance to the paint.
    Coated(f32),
}

fn coating(specular: [f32; 3]) -> Option<PreviewLighting> {
    (!chromatic(specular) && specular[0] > 0.0 && metal_share(specular) <= 0.0)
        .then_some(PreviewLighting::Coated(specular[0]))
}

fn coloured_reflection(tint: [f32; 3], reflectance: [f32; 3]) -> bool {
    chromatic(reflectance) && reflectance.into_iter().zip(tint).all(|(s, d)| s >= d)
}

/// Selects the reflection model for an opaque preview surface.
#[must_use]
pub fn preview_lighting(material: &Material) -> PreviewLighting {
    let primary = primary_lighting(material);
    if primary != PreviewLighting::Diffuse || crate::material_alpha::uses_alpha(material) {
        return primary;
    }
    if material.shader.eq_ignore_ascii_case("HardSurface") && !material.layers.is_empty() {
        // A neutral reflection can be either a map multiplier or the metal's base colour.
        let shade = super::shading(material);
        if shade.metal && !white(shade.specular) {
            return PreviewLighting::Metal;
        }
    } else if material.layers.is_empty()
        && texture_roles::plain_illum(material)
        && dark_metal_surface(material, material.diffuse)
    {
        let maps = texture_roles::sources(material);
        if crate::colour_samples::shared_metal(material, &maps)
            || crate::colour_samples::shared_metal_tile(material, &maps)
        {
            return PreviewLighting::Metal;
        }
    }
    primary
}

/// Classifies the primary finish before combining the layers and their maps.
pub(crate) fn primary_lighting(material: &Material) -> PreviewLighting {
    if material.shader.eq_ignore_ascii_case("Illum")
        && material.layers.is_empty()
        && super::luminance(material.diffuse) < super::DARK_DIFFUSE
        && material
            .string_gen_mask
            .split('%')
            .any(|flag| matches!(flag, "SPECULAR_MAP" | "BLENDLAYER"))
    {
        if crate::colour_samples::partial_metal_share(material).is_some_and(|share| share >= 0.5) {
            return PreviewLighting::Metal;
        }
        return coating(material.specular).unwrap_or(PreviewLighting::Diffuse);
    }
    let Some(primary) = material
        .layers
        .first()
        .filter(|_| material.shader.eq_ignore_ascii_case("HardSurface"))
    else {
        return PreviewLighting::Diffuse;
    };
    if let Some(paint) = primary.palette_entry {
        if coloured_reflection(paint.tint, paint.specular) {
            return PreviewLighting::Metal;
        }
        if let Some(coat) = coating(paint.specular) {
            return coat;
        }
    } else if let Some(surface) = &primary.surface
        && surface.is_layer_shader()
        && white(surface.diffuse)
        && super::luminance(primary.tint()) < super::DARK_DIFFUSE
        && let Some(coat) = coating(surface.specular)
        && surface
            .textures
            .iter()
            .chain(&material.textures)
            .any(|slot| p4kx_model::is_diffuse_map(&slot.map, &slot.file))
    {
        return coat;
    }
    if !has_paint(primary)
        && primary.surface.as_ref().is_some_and(|surface| {
            surface.is_layer_shader()
                && super::luminance(surface.diffuse) < super::DARK_DIFFUSE
                && metal_share(surface.specular) >= 1.0
        })
    {
        return PreviewLighting::Metal;
    }
    PreviewLighting::Diffuse
}

fn reflection_dominates(diffuse: [f32; 3], specular: [f32; 3]) -> bool {
    !chromatic(diffuse) && chromatic(specular) && specular.iter().zip(diffuse).all(|(&s, d)| s > d)
}

fn dark_metal_surface(material: &Material, diffuse: [f32; 3]) -> bool {
    super::is_named_metal(material) && super::luminance(diffuse) < super::DARK_DIFFUSE
}

pub(crate) fn shared_metal(material: &Material, maps: &texture_roles::Sources) -> bool {
    let diffuse = unit(material.diffuse);
    let specular = unit(material.specular);
    material.layers.is_empty()
        && dark_metal_surface(material, diffuse)
        && reflection_dominates(diffuse, specular)
        && texture_roles::shares_blend_specular(material, metal_share(specular) > 0.0, maps)
}

/// Returns the preview colour and its optional plain texture multiplier.
#[must_use]
pub fn preview_base(material: &Material, plain_map: bool) -> ([f32; 3], Option<String>) {
    if let Some(background) = super::display_colour(material) {
        return (unit(background), None);
    }
    if plain_map && material.layers.is_empty() {
        let diffuse = unit(material.diffuse);
        let specular = unit(material.specular);
        if is_dark_metal(material)
            && let Some(map) = texture_roles::bare_metal_specular(material)
        {
            return (specular, Some(map));
        }
        if reflection_dominates(diffuse, specular) && texture_roles::illum_reflectance(material) {
            let maps = texture_roles::sources(material);
            if texture_roles::shares_blend_specular(
                material,
                dark_metal_surface(material, diffuse) && metal_share(specular) > 0.0,
                &maps,
            ) {
                return (specular, maps.specular.map(|map| map.path));
            }
        }
    }
    let shade = painted_shading(material);
    let path = plain_map
        .then(|| crate::diffuse_texture_path(material))
        .flatten();
    let colour = if path.is_none() && !material.layers.is_empty() {
        shade.flat_colour(material)
    } else {
        shade.colour
    };
    (colour, path)
}

/// Returns opaque paint whose hue comes entirely from its palette reflection.
pub(crate) fn reflected_paint(material: &Material) -> Option<super::Shading> {
    let paint = material.layers.first()?.palette_entry?;
    if primary_lighting(material) != PreviewLighting::Metal
        || crate::material_alpha::uses_alpha(material)
    {
        return None;
    }
    let reflected_tile =
        primary_paint::tile_colour(material) == Some(primary_paint::TileColour::Reflection);
    if !reflected_tile
        && (preview_needs_sample(material)
            || (!black(paint.tint) && !primary_paint::shared_reflection(material)))
    {
        return None;
    }
    let shade = painted_shading(material);
    chromatic(shade.colour).then_some(shade)
}

pub(crate) fn painted_shading(material: &Material) -> super::Shading {
    painted_layers(material).map_or_else(|| plain(material), mix_layers)
}

// Neutral map scales otherwise replace the tinted diffuse fallback with solid silver.
pub(super) fn uses_diffuse_fallback(source: &MaterialLayer, layer: &Layer) -> bool {
    layer.metal >= 1.0
        && !chromatic(layer.specular)
        && !black(layer.diffuse)
        && source.surface.as_ref().is_some_and(|surface| {
            surface.is_layer_shader()
                && white(surface.diffuse)
                && if has_paint(source) {
                    source
                        .palette_entry
                        .is_some_and(|paint| chromatic(paint.tint))
                } else {
                    surface
                        .textures
                        .iter()
                        .any(|slot| p4kx_model::is_diffuse_map(&slot.map, &slot.file))
                }
        })
}

pub(crate) fn painted_layers(material: &Material) -> Option<Vec<Shaded>> {
    let mut shaded = shaded_layers(material)?;
    for Shaded { at, layer, .. } in &mut shaded {
        let source = material.layers.get(*at)?;
        let Some(paint) = source.palette_entry else {
            continue;
        };
        // A dark metallic paint can carry its hue in the specular lobe.
        if coloured_reflection(paint.tint, layer.specular) {
            layer.metal = 1.0;
            layer.colour = layer.specular;
        }
    }
    Some(shaded)
}
