// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::model::{Material, Model};
use p4kx_extraction::texture_codec::DdsTransfer;
use p4kx_extraction::{
    COLOUR_SAMPLE_MIP, CUTOUT_MIP, LayerSample, LoadedTexture, TextureLoader, is_colour_atlas,
};
use p4kx_settings::ModelMaterials;
use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};

use super::atlas_samples::{self, AtlasSamples};
use super::build::{BuildError, BuildOptions, Hooks, Progress};
use super::flatten::Range;
use super::surface::{ResolvedSurface, SceneSurfaces, Surface};
use super::{AssemblyScene, MAX_VIEW_TEXTURE_BYTES, VIEW_TEXTURE_MIP, ViewTexture};

const TEXTURE_WAVE: usize = 16;
const MAX_TEXTURE_SIDE: u32 = 4096;

struct Coverage {
    minimum: u8,
    opacity: bool,
}

enum RangeSamples {
    Atlas(AtlasSamples),
    Wear {
        sample: LayerSample,
        colours: HashMap<(u32, u32), Option<[f32; 3]>>,
    },
}

enum Preview {
    Texture(LoadedTexture),
    Sample(LayerSample),
}

#[derive(Default)]
pub(super) struct SceneTextures {
    pub(super) indices: HashMap<String, u32>,
    coverage: Vec<Coverage>,
    bytes: usize,
    range_samples: HashMap<String, RangeSamples>,
}

impl SceneTextures {
    pub(super) fn draw_colour(
        &mut self,
        surface: &Surface,
        texture: Option<u32>,
        group: u32,
        scene: &AssemblyScene,
        range: &Range,
        (model, lod): (Option<&Model>, u32),
    ) -> [f32; 4] {
        let Some(samples) = surface
            .texture
            .as_ref()
            .filter(|_| range.has_primary_uvs)
            .and_then(|path| self.range_samples.get_mut(path))
        else {
            return surface.draw_colour(texture);
        };
        let colour = match samples {
            RangeSamples::Atlas(atlas) => atlas.colour(scene, group),
            RangeSamples::Wear { sample, colours } => {
                let key = (range.first_index, range.index_count);
                *colours.entry(key).or_insert_with(|| {
                    let (mesh, indices) = range.source(model?, lod)?;
                    sample.for_range(mesh, indices)
                })
            }
        };
        colour.map_or_else(
            || surface.draw_colour(texture),
            |rgb| surface.sampled_colour(rgb),
        )
    }

    pub(super) fn clips(&self, index: u32, cutoff: f32) -> bool {
        self.coverage
            .get(index as usize)
            .is_some_and(|entry| f32::from(entry.minimum) / f32::from(u8::MAX) < cutoff)
    }

    pub(super) fn uses_opacity(&self, index: u32) -> bool {
        self.coverage
            .get(index as usize)
            .is_some_and(|entry| entry.opacity)
    }

    pub(super) fn layer_cutoff(&self, surface: &Surface, texture: Option<u32>) -> Option<f32> {
        let material = &surface.layered.as_ref()?.material;
        (self.clips(texture?, material.alpha_test) && p4kx_extraction::uses_layer_cutout(material))
            .then_some(material.alpha_test)
    }

    fn keep_wear(&mut self, path: &str, sample: LayerSample) {
        if sample.uses_vertex_wear() {
            let wear = RangeSamples::Wear {
                sample,
                colours: HashMap::new(),
            };
            self.range_samples.insert(path.to_owned(), wear);
        }
    }

    fn reserve(&mut self, texture: &LoadedTexture) -> bool {
        let image = &texture.image;
        let size = self.bytes.saturating_add(image.pixels().len());
        if !(1..=MAX_TEXTURE_SIDE).contains(&image.width())
            || !(1..=MAX_TEXTURE_SIDE).contains(&image.height())
            || size > MAX_VIEW_TEXTURE_BYTES
        {
            return false;
        }
        self.bytes = size;
        true
    }

    fn keep_texture(
        &mut self,
        texture: LoadedTexture,
        textures: &mut Vec<ViewTexture>,
        decal_cutoff: Option<f32>,
    ) -> Option<u32> {
        let index = u32::try_from(textures.len()).ok()?;
        if !self.reserve(&texture) {
            return None;
        }
        let transfer = texture.decoded_transfer();
        let opacity = texture.uses_opacity();
        let has_alpha = texture.has_alpha;
        let mut image = if opacity {
            texture.into_colour_image().ok()?
        } else {
            texture.image
        };
        if opacity && let Some(cutoff) = decal_cutoff {
            image.clip_alpha(cutoff);
        }
        let minimum = if has_alpha {
            image
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| pixel[3])
                .min()
                .unwrap_or(u8::MAX)
        } else {
            u8::MAX
        };
        self.coverage.push(Coverage { minimum, opacity });
        let (width, height) = (image.width(), image.height());
        let mut pixels = image.into_pixels();
        if transfer == DdsTransfer::Linear {
            super::mips::encode_linear_rgb(&mut pixels);
        }
        let mips = super::chain(width, height, &pixels);
        textures.push(ViewTexture::new(width, height, pixels, mips));
        Some(index)
    }
}

// The baked image depends on coverage, but each surface applies its own threshold.
type LayerCutoffs<'a> = HashMap<&'a str, HashSet<u32>>;

fn sample_key(surface: &Surface) -> Option<(&str, u32)> {
    let path = surface.texture.as_deref()?;
    let cutoff = surface
        .layered
        .as_ref()
        .filter(|image| p4kx_extraction::uses_layer_cutout(&image.material))
        .map_or(0.0, |image| image.material.alpha_test);
    Some((path, cutoff.to_bits()))
}

fn layer_cutoffs(sources: &SceneSurfaces, mode: ModelMaterials) -> LayerCutoffs<'_> {
    let mut cutoffs = LayerCutoffs::new();
    if mode == ModelMaterials::Colours {
        for resolved in sources.surfaces.values() {
            if let Some((path, bits)) = resolved.surface.as_ref().and_then(sample_key)
                && bits != 0
            {
                cutoffs.entry(path).or_default().insert(bits);
            }
        }
    }
    cutoffs
}

fn sample_by_uv(sources: &SceneSurfaces, path: &str) -> bool {
    sources
        .layer_image(path)
        .map_or_else(|| is_colour_atlas(path), |image| image.atlas)
}

fn collect_samples<'a>(
    path: &'a str,
    texture: &LoadedTexture,
    cutoffs: &LayerCutoffs<'_>,
    samples: &mut HashMap<(&'a str, u32), [f32; 3]>,
) {
    if texture.has_alpha
        && let Some(thresholds) = cutoffs.get(path)
    {
        for &bits in thresholds {
            if let Some(sample) = texture.mean_at_cutoff(f32::from_bits(bits)) {
                samples.insert((path, bits), sample);
            }
        }
    } else if let Some(sample) = texture.mean_colour() {
        samples.insert((path, 0), sample);
    }
}

impl AssemblyScene {
    pub(super) fn read_textures(
        &mut self,
        sources: &mut SceneSurfaces,
        options: &BuildOptions<'_>,
        hooks: &Hooks<'_>,
    ) -> Result<SceneTextures, BuildError> {
        let wanted = &sources.wanted;
        let mut kept = SceneTextures::default();
        let Some(loader) = options.textures.filter(|_| !wanted.is_empty()) else {
            if options.materials == ModelMaterials::Textures {
                self.left.textures = wanted.len();
            }
            return Ok(kept);
        };
        let cutoffs = layer_cutoffs(sources, options.materials);
        let mut samples = HashMap::new();
        for (done, wave) in wanted.chunks(TEXTURE_WAVE).enumerate() {
            if (hooks.cancelled)() {
                return Err(BuildError::Cancelled);
            }
            let images = load_wave(wave, sources, loader, options.materials, &cutoffs);
            for (path, preview) in wave.iter().zip(images) {
                match preview {
                    Some(Preview::Sample(sample)) => {
                        samples.insert((path.as_str(), 0), sample.colour);
                        kept.keep_wear(path, sample);
                    }
                    Some(Preview::Texture(texture))
                        if options.materials == ModelMaterials::Textures =>
                    {
                        let cutoff = sources.decal_image(path).map(|decal| decal.cutoff);
                        if let Some(index) = kept.keep_texture(texture, &mut self.textures, cutoff)
                        {
                            kept.indices.insert(path.clone(), index);
                        } else {
                            self.left.textures += 1;
                        }
                    }
                    Some(Preview::Texture(texture)) if sample_by_uv(sources, path) => {
                        if kept.reserve(&texture) {
                            let atlas = RangeSamples::Atlas(AtlasSamples::new(texture));
                            kept.range_samples.insert(path.clone(), atlas);
                        } else {
                            self.left.textures += 1;
                        }
                    }
                    Some(Preview::Texture(texture)) => {
                        collect_samples(path, &texture, &cutoffs, &mut samples);
                    }
                    None if options.materials == ModelMaterials::Textures => {
                        self.left.textures += 1;
                    }
                    None => {}
                }
            }
            (hooks.progress)(Progress::Textures {
                done: ((done + 1) * TEXTURE_WAVE).min(wanted.len()),
                total: wanted.len(),
            });
        }
        apply_samples(sources.surfaces.values_mut(), &samples);
        Ok(kept)
    }
}

fn apply_samples<'a>(
    surfaces: impl Iterator<Item = &'a mut ResolvedSurface>,
    samples: &HashMap<(&str, u32), [f32; 3]>,
) {
    if samples.is_empty() {
        return;
    }
    for surface in surfaces.filter_map(|entry| entry.surface.as_mut()) {
        if let Some((path, bits)) = sample_key(surface)
            && let Some(&sample) = samples
                .get(&(path, bits))
                .or_else(|| samples.get(&(path, 0)))
        {
            surface.colour = surface.sampled_colour(sample);
        }
    }
}

/// Loads each preview once, sharing the decode budget within each layered batch.
fn load_wave(
    wave: &[String],
    sources: &SceneSurfaces,
    loader: &dyn TextureLoader,
    mode: ModelMaterials,
    cutoffs: &LayerCutoffs<'_>,
) -> Vec<Option<Preview>> {
    let mip = match mode {
        ModelMaterials::Colours => COLOUR_SAMPLE_MIP,
        ModelMaterials::Textures => VIEW_TEXTURE_MIP,
    };
    let mut images: Vec<_> = wave
        .par_iter()
        .map(|path| {
            if sources.layer_image(path).is_some() {
                None
            } else {
                let level = if mode == ModelMaterials::Colours && is_colour_atlas(path) {
                    atlas_samples::ATLAS_MIP
                } else {
                    mip
                };
                let source = sources
                    .decal_image(path)
                    .map_or(path.as_str(), |decal| &decal.path);
                loader.load(source, level).ok().map(Preview::Texture)
            }
        })
        .collect();
    let mut regular = Vec::new();
    let mut masked = Vec::new();
    let mut atlases = Vec::new();
    for (at, path) in wave.iter().enumerate() {
        if let Some(image) = sources.layer_image(path) {
            if image.atlas {
                atlases.push((at, &image.material));
            } else if cutoffs.contains_key(path.as_str()) {
                masked.push((at, &image.material));
            } else {
                regular.push((at, &image.material));
            }
        }
    }
    // Cutoff and atlas sampling need individual texels even for flat colours.
    for (batch, level, output) in [
        (regular, mip, mode),
        (masked, CUTOUT_MIP, ModelMaterials::Textures),
        (atlases, atlas_samples::ATLAS_MIP, ModelMaterials::Textures),
    ] {
        match output {
            ModelMaterials::Colours => {
                load_layers(&mut images, batch, Preview::Sample, |materials| {
                    p4kx_extraction::layered_base_samples(materials, loader, level)
                });
            }
            ModelMaterials::Textures => {
                load_layers(&mut images, batch, Preview::Texture, |materials| {
                    p4kx_extraction::layered_base_textures(materials, loader, level)
                });
            }
        }
    }
    images
}

fn load_layers<T>(
    images: &mut [Option<Preview>],
    batch: Vec<(usize, &Material)>,
    preview: fn(T) -> Preview,
    load: impl FnOnce(&[&Material]) -> Vec<Option<T>>,
) {
    if batch.is_empty() {
        return;
    }
    let materials: Vec<_> = batch.iter().map(|(_, material)| *material).collect();
    for ((at, _), value) in batch.into_iter().zip(load(&materials)) {
        if let Some(slot) = images.get_mut(at) {
            *slot = value.map(preview);
        }
    }
}

#[cfg(test)]
mod tests;
