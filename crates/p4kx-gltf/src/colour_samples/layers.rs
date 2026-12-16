// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Material;

use super::is_colour_atlas;
use crate::layer_plan::{LayerPlan, Layered, preview_layers, primary};
use crate::shading::preview;

fn bare_reflection(material: &Material, tile: &LayerPlan) -> bool {
    let [source] = material.layers.as_slice() else {
        return false;
    };
    source
        .attribute("Name")
        .is_some_and(|name| name.eq_ignore_ascii_case("Primary"))
        && source.surface.as_ref().is_some_and(|surface| {
            preview::black(surface.diffuse)
                && !surface
                    .textures
                    .iter()
                    .any(|slot| slot.map == p4kx_model::DIFFUSE_SLOT)
        })
        && material.textures.is_empty()
        && material.stencil().is_none()
        && !material
            .string_gen_mask
            .split('%')
            .any(|flag| flag == "STENCIL_MAP")
        && tile.diffuse.is_none()
        && tile.specular_map.is_some()
}

fn mapped_wear_over_paint(material: &Material, layers: &[LayerPlan]) -> bool {
    let [base, wear] = layers else {
        return false;
    };
    base.at == 0
        && base.metal == 0.0
        && base.specular_map.is_none()
        && !base.cutout
        && wear.share > 0.0
        && wear.diffuse.is_some()
        && !wear.cutout
        && neutral_wear(material, wear)
}

fn neutral_wear(material: &Material, tile: &LayerPlan) -> bool {
    tile.at > 0
        && material.alpha_test == 0.0
        && material
            .layers
            .get(tile.at)
            .and_then(|layer| layer.attribute("Name"))
            .is_some_and(|name| name.eq_ignore_ascii_case("Wear"))
        && preview::white(tile.colour)
        && !preview::chromatic(tile.specular)
        && tile.metal == 0.0
}

fn resolved_paint(material: &Material, layers: &[LayerPlan]) -> bool {
    primary::tile_colour(material) == Some(primary::TileColour::Diffuse)
        || primary::polished(material, layers)
        || primary::blended_panel(material, layers)
        || primary::composite(material, layers)
        || primary::weathered_panel(material)
        || primary::reflected_wear(material)
        || primary::macro_map(material).is_some()
}

pub(super) fn sample_layers(material: &Material) -> Option<Layered> {
    if !material.shader.eq_ignore_ascii_case("HardSurface") || material.layers.is_empty() {
        return None;
    }
    let plan = preview_layers(material)?;
    accepts_layers(material, &plan).then_some(plan)
}

pub(crate) fn accepts_layers(material: &Material, plan: &Layered) -> bool {
    if plan.mask.is_some() || !plan.refused.is_empty() {
        return false;
    }
    if resolved_paint(material, &plan.layers) {
        return true;
    }
    for tile in &plan.layers {
        let Some(source) = material.layers.get(tile.at) else {
            return false;
        };
        let neutral_wear = neutral_wear(material, tile);
        // The baked wear colour already includes the primary paint in its unweathered fraction.
        if tile.at == 0
            && mapped_wear_over_paint(material, &plan.layers)
            && tile
                .diffuse
                .as_ref()
                .is_none_or(|(image, _)| !is_colour_atlas(&image.path))
        {
            continue;
        }
        // A constant wear layer still contributes its weight to the primary image.
        if neutral_wear && tile.diffuse.is_none() && tile.specular_map.is_none() {
            continue;
        }
        if !preview::allows_colour_sample(source)
            || (material.alpha_test > 0.0 && !tile.cutout && !bare_reflection(material, tile))
            || tile
                .diffuse
                .as_ref()
                .is_some_and(|(image, _)| is_colour_atlas(&image.path))
        {
            return false;
        }
        if let Some((reflection, _)) = &tile.specular_map {
            let neutral_cutout = tile.cutout
                && tile.diffuse.is_some()
                && preview::white(tile.colour)
                && !preview::chromatic(tile.specular);
            if (!preview::white(tile.specular) && !neutral_cutout && !neutral_wear)
                || is_colour_atlas(&reflection.path)
            {
                return false;
            }
        } else if tile.diffuse.is_none()
            || !preview::white(tile.colour)
            || (source.palette_entry.is_none()
                && tile.metal > 0.0
                && !(tile.cutout && preview::white(tile.specular)))
        {
            return false;
        }
    }
    true
}
