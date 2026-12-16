// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks which layered finishes have an unambiguous colour image for every active coat.

use p4kx_model::{DIFFUSE_SLOT, LayerSurface, Material, MaterialLayer, TextureRole};

use super::{diffuse_path, flag, opaque_coat, wear_weight};
use crate::layer_plan::LayerPlan;
use crate::shading::preview;
use crate::texture_roles::canonical;

pub(super) fn image<'m>(material: &'m Material, name: &str) -> Option<&'m str> {
    let slot = material
        .textures
        .iter()
        .find(|slot| slot.map.eq_ignore_ascii_case(name))?;
    canonical(&slot.file)?;
    Some(&slot.file)
}

fn shaded(material: &Material) -> bool {
    flag(material, "MACRO_AO_MAP")
        && flag(material, "MACRO_NORMAL_MAP")
        && image(material, DIFFUSE_SLOT).is_some_and(|file| {
            p4kx_model::is_diffuse_map(DIFFUSE_SLOT, file) && !crate::is_colour_atlas(file)
        })
        && image(material, "TexSlot3")
            .is_some_and(|file| TextureRole::of("TexSlot3", file) == TextureRole::Normal)
}

const STENCIL_TINTS: [&str; 3] = [
    "StencilDiffuseColor",
    "StencilDiffuseColor2",
    "StencilDiffuseColor3",
];

pub(super) fn neutral_stencil(material: &Material) -> bool {
    STENCIL_TINTS
        .iter()
        .all(|key| material.public_colour(key).is_some_and(preview::white))
}

pub(super) fn neutral_overlay(material: &Material, role: TextureRole) -> bool {
    material.textures.len() == 1
        && neutral_stencil(material)
        && material
            .public_param("StencilTintOverride")
            .is_some_and(|[value, ..]| value.to_bits() == 1.0_f32.to_bits())
        && super::inputs::mapped_as(material, p4kx_model::STENCIL_SLOT, role)
}

pub(super) fn wear_inputs(material: &Material) -> bool {
    if flag(material, "STENCIL_MAP") {
        neutral_overlay(material, TextureRole::Mask)
    } else {
        material.textures.is_empty()
    }
}

pub(super) fn reflected_panel(surface: &LayerSurface) -> bool {
    // A duplicated reflection tile in the diffuse slot leaves the palette as the base colour.
    super::inputs::paired_slots(surface, DIFFUSE_SLOT, super::REFLECTION.0).is_some_and(|file| {
        TextureRole::of(DIFFUSE_SLOT, file) == TextureRole::Specular
            && !crate::is_colour_atlas(file)
    })
}

/// Matches a solid palette colour under a tinted wear tile sharing its reflection image.
pub(crate) fn reflected_wear(material: &Material) -> bool {
    let Some((base, wear, weight)) = super::panels::panel_pair(material) else {
        return false;
    };
    let (Some(primary), Some(worn)) = (&base.surface, &wear.surface) else {
        return false;
    };
    weight > 0.0
        && weight < 1.0
        && flag(material, "WEAR_LAYER")
        && flag(material, "USE_DAMAGE_MAP")
        && flag(material, "USE_SPECULAR_MAPS")
        && material.string_gen_mask.split('%').all(|value| {
            super::panel_flag(value) || matches!(value, "STENCIL_MAP" | "USE_SPECULAR_MAPS")
        })
        && material.glow == 0.0
        && preview::black(material.emissive)
        && wear_inputs(material)
        && preview::has_paint(base)
        && primary.is_layer_shader()
        && preview::white(primary.diffuse)
        && reflected_panel(primary)
        && local(wear)
        && super::panels::colour_tile(wear)
        && super::shared_image(primary, worn, super::REFLECTION.0) == Some(true)
}

pub(super) fn reflection_layout(material: &Material, primary: &LayerSurface) -> bool {
    let metal = &[
        super::NORMAL,
        super::REFLECTION,
        ("TexSlot8", TextureRole::Blend),
    ];
    if super::has_slots(primary, metal) {
        return true;
    }
    // A shared auxiliary image on inactive wear supplies no competing colour.
    let Some(wear) = material
        .layers
        .get(1)
        .and_then(|layer| layer.surface.as_ref())
    else {
        return false;
    };
    super::has_slots(primary, super::AUXILIARY_METAL)
        && super::has_slots(wear, super::AUXILIARY_METAL)
        && super::shared_image(primary, wear, "TexSlot8") == Some(true)
}

fn uniform_grey_over_black(material: &Material) -> bool {
    let Some(paint) = material
        .layers
        .first()
        .and_then(|layer| layer.palette_entry)
    else {
        return false;
    };
    let Some([level, ..]) = material.public_colour(STENCIL_TINTS[0]) else {
        return false;
    };
    // A uniform grey mask on black paint contributes no separate hue.
    material.textures.len() == 1
        && preview::black(paint.tint)
        && (0.0..1.0).contains(&level)
        && STENCIL_TINTS.iter().all(|key| {
            material
                .public_colour(key)
                .is_some_and(|rgb| rgb.into_iter().all(|c| (c - level).abs() <= f32::EPSILON))
        })
}

pub(super) fn reflection_maps(material: &Material) -> bool {
    if !flag(material, "STENCIL_MAP") {
        return material.textures.is_empty() || super::macro_source(material).is_some();
    }
    if !flag(material, "IRIDESCENCE")
        || flag(material, "STENCIL_AS_STICKER")
        || !(neutral_stencil(material) || uniform_grey_over_black(material))
        || flag(material, "MACRO_HEIGHT_MAP")
        || !image(material, "TexSlot7")
            .is_some_and(|file| p4kx_model::is_diffuse_map(DIFFUSE_SLOT, file))
    {
        return false;
    }
    match material.textures.len() {
        // A tile can use parallax without a separate macro height map.
        1 => !flag(material, "MACRO_AO_MAP") && !flag(material, "MACRO_NORMAL_MAP"),
        3 => !flag(material, "PARALLAX_OCCLUSION_MAPPING") && shaded(material),
        _ => false,
    }
}

// A sticker has separate coverage and does not supply the underlying panel colour.
fn sticker(material: &Material, paint: &MaterialLayer, wear: &MaterialLayer) -> bool {
    if !flag(material, "STENCIL_AS_STICKER")
        || !flag(material, "IRIDESCENCE")
        || image(material, "TexSlot10").is_none()
        || !super::disabled_wear(material, wear)
        || paint.attribute("PaletteTint") != Some("0")
        || paint.palette_entry.is_some()
    {
        return false;
    }
    if !flag(material, "STENCIL_MAP") {
        return material.textures.len() == 1;
    }
    material.textures.len() == 3
        && image(material, "TexSlot7")
            .zip(image(material, "TexSlot8"))
            .is_some_and(|(a, b)| {
                a.eq_ignore_ascii_case(b)
                    && p4kx_model::texture_suffix(a).eq_ignore_ascii_case("breakup")
            })
}

fn local(layer: &MaterialLayer) -> bool {
    layer.attribute("PaletteTint") == Some("0") && layer.palette_entry.is_none()
}

/// Resolves a solid palette colour under a separate wear image.
pub(super) fn wear_over_solid(base: &MaterialLayer, wear: &MaterialLayer) -> bool {
    const BLEND: (&str, TextureRole) = ("TexSlot8", TextureRole::Blend);
    const WEAR: &[(&str, TextureRole)] = &[
        super::COLOUR,
        super::NORMAL,
        ("TexSlot6", TextureRole::Blend),
        BLEND,
    ];
    local(wear)
        && base
            .surface
            .as_ref()
            .is_some_and(|s| super::has_slots(s, &[super::NORMAL, BLEND]))
        && wear.surface.as_ref().is_some_and(|s| {
            super::has_slots(s, WEAR)
                && super::diffuse_tile(s).is_some()
                && !preview::chromatic(s.diffuse)
        })
}

/// A palette-bound black coat without a diffuse image adds a constant share.
pub(super) fn dark_wear(wear: &MaterialLayer) -> bool {
    preview::has_paint(wear)
        && wear.surface.as_ref().is_some_and(|s| {
            preview::black(s.diffuse)
                && s.textures.iter().all(|slot| {
                    matches!(
                        TextureRole::of(&slot.map, &slot.file),
                        TextureRole::Normal
                            | TextureRole::Specular
                            | TextureRole::Blend
                            | TextureRole::Displacement
                            | TextureRole::Detail
                    )
                })
        })
}

fn overlay_base(surface: &LayerSurface) -> bool {
    const BLEND: (&str, TextureRole) = ("TexSlot8", TextureRole::Blend);
    const DETAIL: (&str, TextureRole) = ("TexSlot7", TextureRole::Other);
    surface.is_layer_shader()
        && preview::white(surface.diffuse)
        && (super::has_slots(surface, &[super::NORMAL, BLEND])
            || super::has_slots(surface, &[super::NORMAL, DETAIL, BLEND])
            || super::has_slots(
                surface,
                &[super::NORMAL, DETAIL, ("TexSlot8", TextureRole::Other)],
            )
            || (super::has_slots(surface, super::panels::COMPACT)
                && super::diffuse_tile(surface).is_some()))
}

pub(super) fn tiled_overlay(material: &Material) -> bool {
    let Some((base, top, weight)) = super::panels::panel_pair(material) else {
        return false;
    };
    let damage = flag(material, "USE_DAMAGE_MAP");
    let local_pair = damage && flag(material, "SECONDARY_LAYER") && local(base) && local(top);
    weight > 0.0
        && weight < 1.0
        && material
            .string_gen_mask
            .split('%')
            .all(|value| super::panel_flag(value) || value == "SECONDARY_LAYER")
        && flag(material, "VERTCOLORS")
        && base.surface.as_ref().is_some_and(|surface| {
            (preview::has_paint(base) && overlay_base(surface))
                || (local_pair
                    && surface.is_layer_shader()
                    && preview::white(surface.diffuse)
                    && super::has_slots(surface, super::panels::MATTE)
                    && super::diffuse_tile(surface).is_some())
        })
        && material.textures.is_empty()
        && material.glow == 0.0
        && preview::black(material.emissive)
        && ((damage && local(top))
            || (flag(material, "SECONDARY_LAYER")
                && preview::has_paint(top)
                && (damage || base.palette_slot() == top.palette_slot())
                && base
                    .surface
                    .as_ref()
                    .is_some_and(|s| diffuse_path(s).is_none())))
        && top.surface.as_ref().is_some_and(|surface| {
            preview::white(surface.diffuse)
                && super::has_slots(surface, super::panels::COMPACT)
                && super::diffuse_tile(surface).is_some()
        })
}

fn local_wear(material: &Material, wear: &MaterialLayer) -> bool {
    local(wear)
        && !flag(material, "STENCIL_MAP")
        && !flag(material, "STENCIL_AS_STICKER")
        && wear_weight(material, wear).is_some_and(|weight| weight > 0.0 && weight < 1.0)
}

/// Identifies translucent panels with two resolved palette entries.
pub(crate) fn blended_reflection(material: &Material) -> bool {
    const FLAGS: &[&str] = &[
        "MACRO_NORMAL_MAP",
        "MACRO_AO_MAP",
        "VERTCOLORS",
        "USE_DAMAGE_MAP",
        "WEAR_LAYER",
        "USE_DETAIL_MAPS",
        "IRIDESCENCE",
    ];
    let [base, wear] = material.layers.as_slice() else {
        return false;
    };
    material.shader.eq_ignore_ascii_case("HardSurface")
        && material.alpha_test == 0.0
        && material.opacity > 0.0
        && material.opacity < 1.0
        && material.glow == 0.0
        && preview::black(material.emissive)
        && material.stencil().is_none()
        && super::exactly_flags(material, FLAGS)
        && material.textures.len() == 2
        && shaded(material)
        && super::declared_weight(material, wear).is_some_and(|weight| weight > 0.0 && weight < 1.0)
        && [(base, "Primary"), (wear, "Wear")]
            .into_iter()
            .all(|(layer, name)| {
                layer
                    .attribute("Name")
                    .is_some_and(|key| key.eq_ignore_ascii_case(name))
                    && preview::has_paint(layer)
                    && layer.surface.as_ref().is_some_and(|surface| {
                        surface.is_layer_shader()
                            && preview::white(surface.diffuse)
                            && super::has_slots(surface, super::panels::PANEL)
                            && diffuse_path(surface).is_some()
                    })
            })
}

/// A shared tile leaves the authored surface opacity independent of layer coverage.
pub(crate) fn translucent_tile(material: &Material) -> bool {
    if material.opacity >= 1.0 || !blended_reflection(material) {
        return false;
    }
    let [base, wear] = material.layers.as_slice() else {
        return false;
    };
    base.surface
        .as_ref()
        .zip(wear.surface.as_ref())
        .is_some_and(|(a, b)| super::shared_image(a, b, DIFFUSE_SLOT) == Some(true))
}

fn active_coats(material: &Material, count: usize) -> bool {
    match (material.layers.as_slice(), count) {
        ([paint, wear], 1) => sticker(material, paint, wear),
        ([paint, wear], 2) => {
            material.textures.len() == 2
                && shaded(material)
                && !flag(material, "SECONDARY_LAYER")
                && (preview::has_paint(paint) || local(paint))
                && local_wear(material, wear)
        }
        ([paint, second, wear], 3) => {
            material.textures.is_empty()
                && flag(material, "SECONDARY_LAYER")
                && second
                    .attribute("Name")
                    .is_some_and(|s| s.eq_ignore_ascii_case("Secondary"))
                && paint.palette_slot().is_some()
                && paint.palette_slot() == second.palette_slot()
                && preview::has_paint(second)
                && preview::has_paint(paint)
                && local_wear(material, wear)
        }
        _ => false,
    }
}

/// Matches mapped coats whose explicit shares include every active colour tile.
pub(crate) fn composite(material: &Material, tiles: &[LayerPlan]) -> bool {
    opaque_coat(material)
        && material.glow == 0.0
        && preview::black(material.emissive)
        && flag(material, "VERTCOLORS")
        && flag(material, "USE_DAMAGE_MAP")
        && material
            .layers
            .first()
            .and_then(|l| l.attribute("Name"))
            .is_some_and(|name| name.eq_ignore_ascii_case("Primary"))
        && active_coats(material, tiles.len())
        && tiles.iter().enumerate().all(|(index, tile)| {
            !tile.cutout
                && tile.at == index
                && tile.specular_map.is_none()
                && tile.normal.is_some()
                && material
                    .layers
                    .get(index)
                    .and_then(|layer| layer.surface.as_ref())
                    .is_some_and(|surface| {
                        surface.is_layer_shader()
                            && preview::white(surface.diffuse)
                            && tile.diffuse.as_ref().is_some_and(|(map, _)| {
                                diffuse_path(surface).is_some_and(|path| path == map.path)
                            })
                    })
        })
        && preview::preview_needs_sample(material)
}
