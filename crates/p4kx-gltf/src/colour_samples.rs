// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap};

use p4kx_model::Material;

use crate::instance::Instance;
use crate::layer_fallback;
use crate::layer_plan::{LayerPlan, preview_layers, primary, uses_layer_cutout};
use crate::layer_view::layered_base_textures;
use crate::layout::Layout;
use crate::material_alpha::alpha_of;
use crate::materials::Slot;
use crate::shading::preview::{self, PreviewLighting};
use crate::texture_cache::MAX_DECODE_PIXELS;
use crate::texture_loader::{LoadedTexture, TextureLoadError, TextureLoader};
use crate::texture_plan::{PartSlots, TextureSet};
use crate::texture_roles;
use gltf_json::material::AlphaMode;

mod atlas;
pub use atlas::{is_colour_atlas, primary_colour_atlas, uses_layered_colour_atlas};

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

fn layer_key(material: &Material) -> Option<String> {
    if !material.shader.eq_ignore_ascii_case("HardSurface") || material.layers.is_empty() {
        return None;
    }
    let plan = preview_layers(material)?;
    if plan.mask.is_some() || !plan.refused.is_empty() {
        return None;
    }
    if primary::tile_colour(material) == Some(primary::TileColour::Diffuse)
        || (plan.macro_ao.is_some() && !plan.cutout() && primary::weathered_macro(material))
    {
        return Some(plan.fingerprint(false));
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
    Some(plan.fingerprint(false))
}

fn reflected_paint(material: &Material) -> Option<[f32; 3]> {
    let paint = material.layers.first()?.palette_entry?;
    if preview::preview_lighting(material) != PreviewLighting::Metal {
        return None;
    }
    if !preview::black(paint.tint) {
        return (primary::tile_colour(material) == Some(primary::TileColour::Reflection))
            .then(|| preview::painted_shading(material).colour);
    }
    if preview::preview_needs_sample(material)
        || !preview::black(crate::shading::shading(material).colour)
    {
        return None;
    }
    let colour = preview::painted_shading(material).colour;
    preview::chromatic(colour).then_some(colour)
}

fn unmasked_diffuse(path: &str) -> bool {
    p4kx_model::texture_suffix(path).eq_ignore_ascii_case("diff-no-mask")
}

fn plain_sample(material: &Material) -> Option<(String, [f32; 3])> {
    if !material.layers.is_empty() {
        let path = primary::macro_map(material)?;
        return Some((path, preview::preview_base(material, false).0));
    }
    if !texture_roles::plain_illum(material) || material.stencil_motif().is_some() {
        return None;
    }
    let maps = texture_roles::sources(material);
    let (factor, path) = preview::preview_base(material, true);
    if !maps.refused.is_empty() || !preview::white(factor) {
        return None;
    }
    let Some(diffuse) = maps.diffuse else {
        // A bare metal's reflectance carries no cutout coverage.
        let specular = maps.specular?;
        return (material.alpha_test == 0.0
            && texture_roles::reflects_without_diffuse(material)
            && crate::shading::is_dark_metal(material)
            && !is_colour_atlas(&specular.path)
            && path.as_ref() == Some(&specular.path))
        .then_some((specular.path, factor));
    };
    if !(p4kx_model::texture_suffix(&diffuse.file).eq_ignore_ascii_case("diff")
        || unmasked_diffuse(&diffuse.file))
        || path.as_ref() != Some(&diffuse.path)
    {
        return None;
    }
    if let Some(specular) = maps.specular {
        if !texture_roles::illum_reflectance(material)
            || (!preview::white(material.specular)
                && crate::texture_pixels::metal_share(material.specular) >= 1.0)
            || (is_colour_atlas(&specular.path) && !is_colour_atlas(&diffuse.path))
        {
            return None;
        }
    } else if crate::texture_pixels::metal_share(material.specular) > 0.0
        || texture_roles::illum_reflectance(material)
    {
        return None;
    }
    Some((diffuse.path, factor))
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
    if !image.has_alpha || (!image.uses_opacity() && unmasked_diffuse(path)) {
        image.mean_colour()
    } else {
        image.mean_at_cutoff(cutoff)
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
    let mut failures = HashMap::new();
    let mut failed = |path: &str| {
        if let Some(&known) = failures.get(path) {
            return known;
        }
        let missing = try_load_colour(loader, path, COLOUR_SAMPLE_MIP).is_err();
        failures.insert(path.to_owned(), missing);
        missing
    };
    let mut opaque = LayerSamples::default();
    let mut masked = LayerSamples::default();
    for request in parts {
        for &slot in &request.slots {
            let material = request.plan.material(slot);
            let Some(cutoff) = sample_cutoff(material) else {
                continue;
            };
            let id = (request.part, slot);
            if let Some((path, [red, green, blue])) = plain_sample(material) {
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
                    &mut opaque
                };
                group.add(id, material, key, cutoff);
            } else if cutoff == 0.0
                && let Some(paint) =
                    layer_fallback::paint_if(material, |base| base.failed_maps(&mut failed))
            {
                result.slots.entry(id).or_default().intact_base = Some(paint.colour);
            } else if cutoff == 0.0
                && let Some(colour) = reflected_paint(material)
            {
                result.slots.entry(id).or_default().sampled_colour = Some(colour);
            }
        }
    }

    atlas::sample(&atlases, loader, layout, instances);
    opaque.apply(loader, COLOUR_SAMPLE_MIP, &mut result);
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

    fn apply(self, loader: &dyn TextureLoader, mip: u32, result: &mut TextureSet) {
        let mut colours = Vec::with_capacity(self.materials.len());
        for batch in self.materials.chunks(crate::layer_view::PARALLEL_IMAGES) {
            let images = layered_base_textures(batch, loader, mip);
            colours.extend(images.into_iter().zip(batch).map(|(image, material)| {
                if uses_layer_cutout(material) {
                    image?.mean_at_cutoff(material.alpha_test)
                } else {
                    image?.mean_colour()
                }
            }));
        }
        for (slot, position) in self.uses {
            if let Some(&Some(colour)) = colours.get(position) {
                result.slots.entry(slot).or_default().sampled_colour = Some(colour);
            }
        }
    }
}
