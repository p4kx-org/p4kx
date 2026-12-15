// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks which layered finishes have an unambiguous colour image for every active coat.

use p4kx_model::{DIFFUSE_SLOT, Material, MaterialLayer, TextureRole};

use super::{diffuse_path, flag, opaque_coat, wear_weight};
use crate::layer_plan::LayerPlan;
use crate::shading::preview;
use crate::texture_roles::canonical;

fn image<'m>(material: &'m Material, name: &str) -> Option<&'m str> {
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

pub(super) fn reflection_maps(material: &Material) -> bool {
    const TINTS: [&str; 3] = [
        "StencilDiffuseColor",
        "StencilDiffuseColor2",
        "StencilDiffuseColor3",
    ];
    if !flag(material, "STENCIL_MAP") {
        return material.textures.is_empty() || super::macro_source(material).is_some();
    }
    if !flag(material, "IRIDESCENCE")
        || flag(material, "STENCIL_AS_STICKER")
        || !TINTS
            .iter()
            .all(|key| material.public_colour(key).is_some_and(preview::white))
    {
        return false;
    }
    (material.textures.len() == 1 || (material.textures.len() == 3 && shaded(material)))
        && image(material, "TexSlot7")
            .is_some_and(|file| p4kx_model::is_diffuse_map(DIFFUSE_SLOT, file))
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

fn local_wear(material: &Material, paint: &MaterialLayer, wear: &MaterialLayer) -> bool {
    preview::has_paint(paint)
        && wear.attribute("PaletteTint") == Some("0")
        && wear.palette_entry.is_none()
        && !flag(material, "STENCIL_MAP")
        && !flag(material, "STENCIL_AS_STICKER")
        && wear_weight(material, wear).is_some_and(|weight| weight > 0.0 && weight < 1.0)
}

fn active_coats(material: &Material, count: usize) -> bool {
    match (material.layers.as_slice(), count) {
        ([paint, wear], 1) => sticker(material, paint, wear),
        ([paint, wear], 2) => {
            material.textures.len() == 2
                && shaded(material)
                && !flag(material, "SECONDARY_LAYER")
                && local_wear(material, paint, wear)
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
                && local_wear(material, paint, wear)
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
