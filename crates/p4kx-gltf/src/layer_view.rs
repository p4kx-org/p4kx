// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Material;
use p4kx_texture::RgbaImage;
use rayon::prelude::*;

use crate::display_emission;
use crate::glb_options::VertexColours;
use crate::layer_fallback::IntactBase;
use crate::layer_jobs::layer_job;
use crate::layer_make::bake_base;
use crate::layer_plan;
use crate::layer_sample::{self, LayerSample};
use crate::texture_cache::{
    Decoded, MAX_DECODE_PIXELS, MAX_HELD_PIXELS, PreparedTextureJob, SourceStore, paths,
};
use crate::texture_loader::{LoadedTexture, TextureLoader};
use crate::texture_pixels::{OPAQUE, Tints, encode};
use crate::texture_plan::Job;

pub(crate) const PARALLEL_IMAGES: usize = 4;
const WHITE: Tints = Tints {
    diffuse: [1.0; 3],
    specular: [1.0; 3],
    decal: None,
};

fn job_of(material: &Material) -> Option<Job> {
    if let Some(job) = display_emission::job(material, WHITE, &mut Vec::new()) {
        return Some(job);
    }
    let layered = layer_plan::preview_layers(material)?;
    Some(layer_job(&layered, false, None, WHITE))
}

fn intact_image(colour: [f32; 3]) -> Option<LoadedTexture> {
    let [red, green, blue] = colour.map(encode);
    let image = RgbaImage::new(1, 1, vec![red, green, blue, OPAQUE]).ok()?;
    Some(LoadedTexture::new(image, false))
}

fn preview(
    material: &Material,
    job: &Job,
    planned: &Job,
    decoded: &Decoded,
    store: &SourceStore<'_>,
) -> Option<LoadedTexture> {
    if matches!(job.key, crate::texture_plan::Key::Emissive { .. }) {
        return display_emission::preview(material, job, decoded);
    }
    if let Some(baked) = bake_base(job, decoded, &mut Vec::new()) {
        let baked = baked.ok()?;
        return Some(LoadedTexture::new(baked.image, baked.has_alpha));
    }
    let plan = planned.layered.as_ref()?;
    if !IntactBase::unpainted_trim(material) {
        return None;
    }
    intact_image(IntactBase::of(plan)?.colour(store, decoded)?)
}

/// Returns a cache key for the viewer's layered colour image, if one can be planned.
#[must_use]
pub fn layered_base_key(material: &Material) -> Option<String> {
    preview_key(material, VertexColours::Off)
}

/// Returns the cache key for a sampled colour including its vertex wear policy.
#[must_use]
pub fn layered_sample_key(material: &Material) -> Option<String> {
    preview_key(material, VertexColours::Tints)
}

fn preview_key(material: &Material, mode: VertexColours) -> Option<String> {
    if let Some(key) = display_emission::preview_key(material) {
        return Some(key);
    }
    let plan = layer_plan::preview_layers(material)?;
    let mut key = layer_sample::key(material, &plan, mode);
    if IntactBase::of(&plan).is_some() && IntactBase::unpainted_trim(material) {
        key.push_str("|intact-base");
    }
    Some(key)
}

/// Blends the base colour image of the layered `material` at mip `mip`, with `loader`.
///
/// This is [`layered_base_textures`] for one material.
#[must_use]
pub fn layered_base_texture(
    material: &Material,
    loader: &dyn TextureLoader,
    mip: u32,
) -> Option<LoadedTexture> {
    layered_base_textures(&[material], loader, mip)
        .into_iter()
        .next()
        .flatten()
}

/// Blends the base colour image of each of the layered `materials` at mip `mip`, with `loader`;
/// the result has one entry per material.
///
/// An image uses the layers' diffuse and selected specular maps and the blend map. Its colours
/// are baked in, so a viewer draws it without a factor. The images are made a few at a time: the
/// distinct textures of those are decoded once, in parallel and without waiting on one another,
/// and those the next ones need stay in memory up to a pixel cap, so the memory held stays within
/// the decode limit of 2^27 pixels plus that cap, however many materials are asked for. An entry
/// is `None` when the layers have no usable colour or reflectance map, when their textures, by
/// their header sizes (one whose size is not told counts for the whole limit), would decode more
/// than the limit together, or when none of them can be loaded. A solid primary under an
/// unpainted secondary with two failed colour maps supplies a single texel of its own tint.
#[must_use]
pub fn layered_base_textures(
    materials: &[&Material],
    loader: &dyn TextureLoader,
    mip: u32,
) -> Vec<Option<LoadedTexture>> {
    map_previews(materials, loader, mip, |_, _, _, image| Some(image))
}

/// Samples each layered material in linear RGB, retaining the primary colour for vertex wear.
///
/// A missing or over-budget source disables the optional endpoint for the affected material.
#[must_use]
pub fn layered_base_samples(
    materials: &[&Material],
    loader: &dyn TextureLoader,
    mip: u32,
) -> Vec<Option<LayerSample>> {
    sample_colours(materials, loader, mip, VertexColours::Tints)
}

pub(crate) fn sample_colours(
    materials: &[&Material],
    loader: &dyn TextureLoader,
    mip: u32,
    mode: VertexColours,
) -> Vec<Option<LayerSample>> {
    map_previews(
        materials,
        loader,
        mip,
        |material, prepared, decoded, image| {
            let job = prepared.job();
            let Some(plan) = job.layered.as_ref().filter(|plan| plan.cutout()) else {
                let colour = image.mean_colour()?;
                drop(image);
                let primary = if mode == VertexColours::Tints && prepared.failures.is_empty() {
                    layer_sample::primary(material, job, decoded)
                } else {
                    None
                };
                return Some(LayerSample::new(colour, primary));
            };
            if image.uses_opacity() {
                return Some(LayerSample::new(
                    image.mean_at_cutoff(material.alpha_test)?,
                    None,
                ));
            }
            // Only a loaded RGB tile proves that the entire primary layer contributes.
            let primary = plan.layers.first()?;
            let (source, _) = primary.diffuse.as_ref()?;
            let tile = decoded.get(&source.path)?.as_ref().ok()?;
            if tile.has_alpha || tile.image.pixels().is_empty() {
                return None;
            }
            Some(LayerSample::new(image.mean_colour()?, None))
        },
    )
}

fn map_previews<T: Send>(
    materials: &[&Material],
    loader: &dyn TextureLoader,
    mip: u32,
    finish: impl Fn(&Material, &PreparedTextureJob<'_>, &Decoded, LoadedTexture) -> Option<T> + Sync,
) -> Vec<Option<T>> {
    let mut results: Vec<Option<T>> = materials.iter().map(|_| None).collect();
    let (positions, planned): (Vec<usize>, Vec<Job>) = materials
        .iter()
        .enumerate()
        .filter_map(|(at, material)| Some((at, job_of(material)?)))
        .unzip();
    let mut store = SourceStore::new(loader, mip, MAX_HELD_PIXELS);
    let jobs: Vec<_> = planned
        .iter()
        .map(|job| store.admit_layer_maps(job))
        .collect();
    let mut done = 0;
    while let Some(rest) = jobs.get(done..).filter(|rest| !rest.is_empty()) {
        let wave = store.group_len(rest.iter().map(PreparedTextureJob::job), PARALLEL_IMAGES);
        let (chunk, after) = rest.split_at(wave.max(1));
        let next = after.get(..PARALLEL_IMAGES).unwrap_or(after);
        let fits: Vec<bool> = chunk
            .iter()
            .map(|job| store.header_pixels(paths(job.job())) <= MAX_DECODE_PIXELS)
            .collect();
        let decoded = store.prepare(
            chunk
                .iter()
                .zip(&fits)
                .filter(|(_, fits)| **fits)
                .map(|(job, _)| job.job()),
        );
        let made: Vec<Option<T>> = chunk
            .par_iter()
            .zip(&fits)
            .enumerate()
            .map(|(offset, (job, fits))| {
                if !*fits {
                    return None;
                }
                let at = done + offset;
                let material = materials.get(*positions.get(at)?)?;
                let image = preview(material, job.job(), planned.get(at)?, &decoded, &store)?;
                finish(material, job, &decoded, image)
            })
            .collect();
        store.keep(decoded, next.iter().map(PreparedTextureJob::job));
        for (offset, texture) in made.into_iter().enumerate() {
            if let Some(slot) = positions
                .get(done + offset)
                .and_then(|position| results.get_mut(*position))
            {
                *slot = texture;
            }
        }
        done += chunk.len();
    }
    results
}
