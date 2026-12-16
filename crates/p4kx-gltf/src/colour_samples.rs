// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap};

use p4kx_model::Material;

use crate::instance::Instance;
use crate::layer_fallback;
use crate::layer_plan::{LayerMaps, LayerPlan, Layered, preview_layers, primary};
use crate::layer_view;
use crate::layout::Layout;
use crate::material_alpha::alpha_of;
use crate::materials::Slot;
use crate::shading::preview;
use crate::texture_cache::MAX_DECODE_PIXELS;
use crate::texture_loader::{LoadedTexture, TextureLoadError, TextureLoader};
use crate::texture_plan::{PartSlots, TextureSet};
use crate::texture_roles;
use crate::viewport_tiles::ViewportTiles;
use gltf_json::material::AlphaMode;

mod atlas;
mod plain;
pub use atlas::{is_colour_atlas, primary_colour_atlas, uses_layered_colour_atlas};
pub(crate) use plain::{partial_metal_share, shared_metal, shared_metal_tile};

/// A 4096-pixel map supplies 16 pixels per side for the flat colour.
pub const COLOUR_SAMPLE_MIP: u32 = 8;

/// Thin grid openings can disappear entirely in the smallest mip levels.
pub const CUTOUT_MIP: u32 = 4;

fn sample_mip(cutoff: f32) -> u32 {
    if cutoff > 0.0 {
        CUTOUT_MIP
    } else {
        COLOUR_SAMPLE_MIP
    }
}

fn sample_cutoff(material: &Material) -> Option<f32> {
    match alpha_of(material) {
        (AlphaMode::Opaque, _, _) => Some(0.0),
        (AlphaMode::Mask, _, Some(cutoff))
            if material.opacity >= 1.0
                && material.alpha_test <= 1.0
                && !material.is_transparent_effect()
                && (material.shader.eq_ignore_ascii_case("HardSurface")
                    || texture_roles::plain_illum(material)) =>
        {
            Some(cutoff)
        }
        _ => None,
    }
}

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

/// Uses the flat export's colour sources only when every required image is in the package.
pub(crate) fn viewport_colour(material: &Material, tiles: &ViewportTiles) -> Option<[f32; 3]> {
    if sample_cutoff(material) != Some(0.0)
        || !preview::preview_needs_sample(material)
        || material.stencil().is_some()
        || (material
            .string_gen_mask
            .split('%')
            .any(|name| name == "STENCIL_MAP")
            && !(material.layers.len() == 2
                && (primary::weathered_panel(material) || primary::reflected_wear(material))))
        || material.glow > 0.0
        || !preview::black(material.emissive)
    {
        return None;
    }
    if let Some((path, [red, green, blue])) = plain::sample(material) {
        if is_colour_atlas(&path) {
            return None;
        }
        let [r, g, b] = plain_colour(tiles, &path, 0.0)?;
        return Some([red * r, green * g, blue * b]);
    }
    let plan = sample_layers(material)?;
    let available = |path: &str| !is_colour_atlas(path) && tiles.contains(path);
    if !plan
        .size_sources(LayerMaps::Diffuse)
        .all(|(_, source)| available(&source.path))
        || plan
            .macro_ao
            .as_ref()
            .is_some_and(|(source, _)| !available(&source.path))
    {
        return None;
    }
    layer_view::layered_base_texture(material, tiles, COLOUR_SAMPLE_MIP)?.mean_colour()
}

fn layer_key(material: &Material) -> Option<String> {
    Some(sample_layers(material)?.fingerprint(false))
}

fn sample_layers(material: &Material) -> Option<Layered> {
    if !material.shader.eq_ignore_ascii_case("HardSurface") || material.layers.is_empty() {
        return None;
    }
    let plan = preview_layers(material)?;
    if plan.mask.is_some() || !plan.refused.is_empty() {
        return None;
    }
    if resolved_paint(material, &plan.layers) {
        return Some(plan);
    }
    for tile in &plan.layers {
        let source = material.layers.get(tile.at)?;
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
            return None;
        }
        if let Some((reflection, _)) = &tile.specular_map {
            let neutral_cutout = tile.cutout
                && tile.diffuse.is_some()
                && preview::white(tile.colour)
                && !preview::chromatic(tile.specular);
            if (!preview::white(tile.specular) && !neutral_cutout && !neutral_wear)
                || is_colour_atlas(&reflection.path)
            {
                return None;
            }
        } else if tile.diffuse.is_none()
            || !preview::white(tile.colour)
            || (source.palette_entry.is_none()
                && tile.metal > 0.0
                && !(tile.cutout && preview::white(tile.specular)))
        {
            return None;
        }
    }
    Some(plan)
}

fn load_colour(loader: &dyn TextureLoader, path: &str, mip: u32) -> Option<LoadedTexture> {
    try_load_colour(loader, path, mip).ok().flatten()
}

/// A pixel-budget refusal is distinct from an inaccessible image.
fn try_load_colour(
    loader: &dyn TextureLoader,
    path: &str,
    mip: u32,
) -> Result<Option<LoadedTexture>, TextureLoadError> {
    if let Some((width, height)) = loader.dimensions(path, mip)?
        && u64::from(width) * u64::from(height) > MAX_DECODE_PIXELS
    {
        return Ok(None);
    }
    loader.load(path, mip).map(Some)
}

fn plain_colour(loader: &dyn TextureLoader, path: &str, cutoff: f32) -> Option<[f32; 3]> {
    let image = load_colour(loader, path, sample_mip(cutoff))?;
    if !image.has_alpha || (!image.uses_opacity() && plain::unmasked_diffuse(path)) {
        image.mean_colour()
    } else {
        image.mean_at_cutoff(cutoff)
    }
}

fn missing_colours(loader: &dyn TextureLoader) -> impl FnMut(&str) -> bool + '_ {
    let mut failures = HashMap::new();
    move |path: &str| {
        if let Some(&known) = failures.get(path) {
            return known;
        }
        let missing = try_load_colour(loader, path, COLOUR_SAMPLE_MIP).is_err();
        failures.insert(path.to_owned(), missing);
        missing
    }
}

/// Reduces colour sources to linear samples without retaining the images.
pub(crate) fn sample(
    parts: &[PartSlots<'_>],
    loader: &dyn TextureLoader,
    layout: &mut Layout<'_>,
    instances: &[Instance<'_>],
) -> TextureSet {
    let mut atlases = BTreeMap::new();
    let mut result = TextureSet::default();
    let mut diffuse = HashMap::new();
    let mut failed = missing_colours(loader);
    let mut unmasked = LayerSamples::default();
    let mut masked = LayerSamples::default();
    for request in parts {
        for &slot in &request.slots {
            let material = request.plan.material(slot);
            let id = (request.part, slot);
            let Some(cutoff) = sample_cutoff(material) else {
                unmasked.add_translucent(id, material, &mut result);
                continue;
            };
            if let Some((path, [red, green, blue])) = plain::sample(material) {
                if is_colour_atlas(&path) {
                    if cutoff == 0.0 {
                        atlases.insert(id, (atlas::Source::Direct(path), material));
                    }
                    continue;
                }
                let colour = diffuse
                    .entry((path, cutoff.to_bits()))
                    .or_insert_with_key(|(path, _)| plain_colour(loader, path, cutoff));
                if let Some([r, g, b]) = *colour {
                    result.slots.entry(id).or_default().sampled_colour =
                        Some([red * r, green * g, blue * b]);
                }
            } else if let Some(source) = atlas::primary(material) {
                atlases.insert(id, (source, material));
            } else if let Some(key) = layer_key(material) {
                let group = if cutoff > 0.0 {
                    &mut masked
                } else {
                    &mut unmasked
                };
                group.add(id, material, key, cutoff);
            } else if cutoff == 0.0
                && let Some(paint) =
                    layer_fallback::paint_if(material, |base| base.failed_maps(&mut failed))
            {
                result.slots.entry(id).or_default().intact_base = Some(paint.colour);
            } else if cutoff == 0.0
                && let Some(paint) = preview::reflected_paint(material)
            {
                result.slots.entry(id).or_default().sampled_colour = Some(paint.colour);
            }
        }
    }

    atlas::sample(&atlases, loader, layout, instances);
    unmasked.apply(loader, COLOUR_SAMPLE_MIP, &mut result);
    masked.apply(loader, CUTOUT_MIP, &mut result);
    result
}

#[derive(Default)]
struct LayerSamples<'a> {
    keys: HashMap<(String, u32), usize>,
    materials: Vec<&'a Material>,
    uses: Vec<((usize, Slot), usize)>,
}

impl<'a> LayerSamples<'a> {
    fn add(&mut self, slot: (usize, Slot), material: &'a Material, key: String, cutoff: f32) {
        let position = self.keys.entry((key, cutoff.to_bits())).or_insert_with(|| {
            self.materials.push(material);
            self.materials.len() - 1
        });
        self.uses.push((slot, *position));
    }

    fn add_translucent(
        &mut self,
        id: (usize, Slot),
        material: &'a Material,
        result: &mut TextureSet,
    ) {
        if !matches!(alpha_of(material).0, AlphaMode::Blend)
            || !primary::blended_reflection(material)
        {
            return;
        }
        if primary::translucent_tile(material)
            && let Some(key) = layer_key(material)
        {
            self.add(id, material, key, 0.0);
        } else if preview::preview_needs_sample(material) {
            return;
        }
        result.slots.entry(id).or_default().sampled_colour =
            Some(preview::painted_shading(material).colour);
    }

    fn apply(self, loader: &dyn TextureLoader, mip: u32, result: &mut TextureSet) {
        let mut colours = Vec::with_capacity(self.materials.len());
        for batch in self.materials.chunks(layer_view::PARALLEL_IMAGES) {
            colours.extend(layer_view::layered_base_samples(batch, loader, mip));
        }
        for (slot, position) in self.uses {
            if let Some(&Some(colour)) = colours.get(position) {
                result.slots.entry(slot).or_default().sampled_colour = Some(colour);
            }
        }
    }
}
