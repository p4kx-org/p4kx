// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_extraction::texture_codec::DdsTransfer;
use p4kx_extraction::{
    COLOUR_SAMPLE_MIP, CUTOUT_MIP, LoadedTexture, TextureLoader, is_colour_atlas,
};
use p4kx_settings::ModelMaterials;
use rayon::prelude::{IntoParallelRefIterator, ParallelIterator};

use super::atlas_samples::{self, AtlasSamples};
use super::build::{BuildError, BuildOptions, Hooks, Progress};
use super::surface::{SceneSurfaces, Surface};
use super::{AssemblyScene, MAX_VIEW_TEXTURE_BYTES, VIEW_TEXTURE_MIP, ViewTexture};

const TEXTURE_WAVE: usize = 16;
const MAX_TEXTURE_SIDE: u32 = 4096;

struct Coverage {
    minimum: u8,
    opacity: bool,
}

#[derive(Default)]
pub(super) struct SceneTextures {
    pub(super) indices: HashMap<String, u32>,
    coverage: Vec<Coverage>,
    bytes: usize,
    atlases: HashMap<String, AtlasSamples>,
}

impl SceneTextures {
    pub(super) fn draw_colour(
        &mut self,
        surface: &Surface,
        texture: Option<u32>,
        group: Option<u32>,
        scene: &AssemblyScene,
    ) -> [f32; 4] {
        if let Some(group) = group
            && let Some(path) = surface.texture.as_ref()
            && let Some(atlas) = self.atlases.get_mut(path)
            && let Some(sample) = atlas.colour(scene, group)
        {
            return surface.sampled_colour(sample);
        }
        surface.draw_colour(texture)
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
            for (path, texture) in wave.iter().zip(images) {
                if options.materials == ModelMaterials::Colours {
                    let Some(texture) = texture else {
                        continue;
                    };
                    if sample_by_uv(sources, path) {
                        if kept.reserve(&texture) {
                            kept.atlases
                                .insert(path.clone(), AtlasSamples::new(texture));
                        } else {
                            self.left.textures += 1;
                        }
                    } else {
                        collect_samples(path, &texture, &cutoffs, &mut samples);
                    }
                    continue;
                }
                let cutoff = sources.decal_image(path).map(|decal| decal.cutoff);
                if let Some(index) =
                    texture.and_then(|image| kept.keep_texture(image, &mut self.textures, cutoff))
                {
                    kept.indices.insert(path.clone(), index);
                } else {
                    self.left.textures += 1;
                }
            }
            (hooks.progress)(Progress::Textures {
                done: ((done + 1) * TEXTURE_WAVE).min(wanted.len()),
                total: wanted.len(),
            });
        }
        if !samples.is_empty() {
            for resolved in sources.surfaces.values_mut() {
                if let Some(surface) = &mut resolved.surface
                    && let Some((path, bits)) = sample_key(surface)
                    && let Some(&sample) = samples
                        .get(&(path, bits))
                        .or_else(|| samples.get(&(path, 0)))
                {
                    surface.colour = surface.sampled_colour(sample);
                }
            }
        }
        Ok(kept)
    }
}

/// Loads the textures of `wave`, a few of the layered materials' images blended together under one
/// decode budget and the others in parallel; an entry is `None` when its texture cannot be made.
fn load_wave(
    wave: &[String],
    sources: &SceneSurfaces,
    loader: &dyn TextureLoader,
    mode: ModelMaterials,
    cutoffs: &LayerCutoffs<'_>,
) -> Vec<Option<LoadedTexture>> {
    let mip = match mode {
        ModelMaterials::Colours => COLOUR_SAMPLE_MIP,
        ModelMaterials::Textures => VIEW_TEXTURE_MIP,
    };
    let mut images: Vec<Option<LoadedTexture>> = wave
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
                loader.load(source, level).ok()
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
    for (batch, level) in [
        (regular, mip),
        (masked, CUTOUT_MIP),
        (atlases, atlas_samples::ATLAS_MIP),
    ] {
        if batch.is_empty() {
            continue;
        }
        let materials: Vec<_> = batch.iter().map(|(_, material)| *material).collect();
        let textures = p4kx_extraction::layered_base_textures(&materials, loader, level);
        for ((at, _), texture) in batch.into_iter().zip(textures) {
            if let Some(slot) = images.get_mut(at) {
                *slot = texture;
            }
        }
    }
    images
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use p4kx_extraction::texture_codec::{DdsPngEncoding, DdsTransfer, DxgiFormat, TextureFormat};
    use p4kx_extraction::{LoadedTexture, RgbaImage};

    use super::SceneTextures;

    #[test]
    fn base_texture_upload_encodes_linear_rgb_before_mip_generation() -> Result<(), Box<dyn Error>>
    {
        const RGBA8_UNORM: TextureFormat = TextureFormat::Dxgi(DxgiFormat(28));
        let linear = [128, 64, 16, 255, 16, 128, 64, 81];
        let srgb = [188, 137, 71, 255, 71, 188, 137, 81];
        for (transfer, pixels) in [
            (DdsTransfer::Linear, linear),
            (DdsTransfer::Srgb, srgb),
            (DdsTransfer::Unknown, srgb),
        ] {
            let image = RgbaImage::new(2, 1, pixels.to_vec())?;
            let encoding = DdsPngEncoding::of(RGBA8_UNORM, transfer);
            let texture = LoadedTexture::new(image, true).with_dds_transfer(transfer, encoding);
            let mut textures = Vec::new();
            SceneTextures::default()
                .keep_texture(texture, &mut textures, None)
                .ok_or("rejected base texture")?;
            let (base, mips) = textures.first().ok_or("missing upload")?.take_pixels();
            assert_eq!(base, srgb, "sRGB upload for {transfer:?}");
            let mip = mips.first().ok_or("missing mip")?;
            assert_eq!(
                mip.rgba,
                [145, 165, 110, 168],
                "linear mean for {transfer:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_mask_must_clip_at_the_material_cutoff() -> Result<(), Box<dyn Error>> {
        let mut textures = Vec::new();
        let mut kept = SceneTextures::default();
        for (has_alpha, opacity, masked) in [
            (true, u8::MAX, false),
            (false, 0, false),
            (true, 0, true),
            (true, 127, true),
            (true, 128, true),
            (true, 254, true),
        ] {
            let rgba = vec![0, 0, 0, 255, 0, 0, 0, opacity];
            let texture = LoadedTexture::new(RgbaImage::new(2, 1, rgba)?, has_alpha);
            let index = kept
                .keep_texture(texture, &mut textures, None)
                .ok_or("missing test texture")?;
            assert_eq!(
                kept.clips(index, 1.0),
                masked,
                "alpha flag {has_alpha}, opacity {opacity}"
            );
            assert_eq!(
                kept.clips(index, 0.5),
                has_alpha && opacity < 128,
                "cutoff 0.5"
            );
        }
        assert!(
            !kept.clips(u32::MAX, 1.0),
            "unknown texture cannot clip decals"
        );
        Ok(())
    }
}
