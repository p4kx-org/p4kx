// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::LazyLock;

use p4kx_texture::{DdsTransfer, RgbaImage, TextureError};
use rayon::prelude::*;

use crate::surface_finish::SurfaceFinish;
use crate::texture_loader::LoadedTexture;
use crate::texture_plan::BaseAlpha;

pub(crate) const RGBA: usize = 4;
pub(crate) const OPAQUE: u8 = u8::MAX;
const METAL_FROM: f32 = 0.15;
const METAL_TO: f32 = 0.5;
const ENCODE_STEPS: usize = 4095;
const ENCODE_STEPS_F32: f32 = 4095.0;

static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|value| {
        #[expect(clippy::cast_precision_loss, reason = "the value is below 256")]
        let encoded = value as f32 / 255.0;
        if encoded <= 0.040_45 {
            encoded / 12.92
        } else {
            ((encoded + 0.055) / 1.055).powf(2.4)
        }
    })
});

static ENCODED: LazyLock<[u8; ENCODE_STEPS + 1]> = LazyLock::new(|| {
    std::array::from_fn(|step| {
        #[expect(clippy::cast_precision_loss, reason = "the step is below 4096")]
        let linear = step as f32 / ENCODE_STEPS_F32;
        let encoded = if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055_f32.mul_add(linear.powf(1.0 / 2.4), -0.055)
        };
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the value is between 0 and 255"
        )]
        let byte = (encoded * 255.0).round().clamp(0.0, 255.0) as u8;
        byte
    })
});

#[cfg(test)]
mod tests;

/// The colours of a material that tint its textures, linear.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tints {
    /// The diffuse colour, which multiplies the diffuse map.
    pub(crate) diffuse: [f32; 3],
    /// The specular colour, which multiplies the specular map.
    pub(crate) specular: [f32; 3],
    /// The colours of the red, green and blue masks of a stencil map, which the opacity map of a
    /// stencil decal that takes the decal colours is painted with.
    pub(crate) decal: Option<[[f32; 3]; 3]>,
}

pub(crate) fn linear(value: u8) -> f32 {
    LINEAR.get(usize::from(value)).copied().unwrap_or_default()
}

pub(crate) fn unit(value: u8) -> f32 {
    f32::from(value) / f32::from(OPAQUE)
}

pub(crate) const fn colour_decoder(transfer: DdsTransfer) -> fn(u8) -> f32 {
    if matches!(transfer, DdsTransfer::Linear) {
        unit
    } else {
        linear
    }
}

pub(crate) fn encode(value: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the index is between 0 and the table's last"
    )]
    let step = (value.clamp(0.0, 1.0) * ENCODE_STEPS_F32).round() as usize;
    ENCODED.get(step).copied().unwrap_or(OPAQUE)
}

pub(crate) fn luminance([red, green, blue]: [f32; 3]) -> f32 {
    0.0722_f32.mul_add(blue, 0.2126_f32.mul_add(red, 0.7152 * green))
}

/// Returns how metallic a surface with the linear specular colour `specular` is, 0 to 1: its
/// luminance from [`METAL_FROM`] (a dielectric's reflectance at most) to [`METAL_TO`] (a metal's
/// at least).
pub(crate) fn metal_share(specular: [f32; 3]) -> f32 {
    ((luminance(specular) - METAL_FROM) / (METAL_TO - METAL_FROM)).clamp(0.0, 1.0)
}

/// Returns the linear specular colour of a texel of the specular map, tinted.
fn specular_of([red, green, blue]: [u8; 3], tint: [f32; 3], decode: fn(u8) -> f32) -> [f32; 3] {
    let [tr, tg, tb] = tint;
    [decode(red) * tr, decode(green) * tg, decode(blue) * tb]
}

/// Returns the position in a row or column of `from` texels that covers position `at` of one of
/// `to` texels, nearest texel.
fn nearest(at: usize, from: usize, to: usize) -> usize {
    (at.saturating_mul(from) / to.max(1)).min(from.saturating_sub(1))
}

pub(crate) fn texel(image: &RgbaImage, x: usize, y: usize) -> [u8; RGBA] {
    let width = image.width() as usize;
    let at = (y * width + x) * RGBA;
    image
        .pixels()
        .get(at..at + RGBA)
        .and_then(|texel| <[u8; RGBA]>::try_from(texel).ok())
        .unwrap_or([0, 0, 0, OPAQUE])
}

/// Returns the texel of `image` at the position of texel (`x`, `y`) of an image of
/// `width` Ãƒâ€” `height` texels.
pub(crate) fn sampled(
    image: &RgbaImage,
    (x, y): (usize, usize),
    (width, height): (usize, usize),
) -> [u8; RGBA] {
    texel(
        image,
        nearest(x, image.width() as usize, width),
        nearest(y, image.height() as usize, height),
    )
}

pub(crate) fn fill(
    width: u32,
    height: u32,
    row: impl Fn(usize, &mut [u8]) + Sync,
) -> Result<RgbaImage, TextureError> {
    let row_len = (width as usize).saturating_mul(RGBA);
    let mut pixels = vec![0; row_len.saturating_mul(height as usize)];
    if row_len > 0 {
        pixels
            .par_chunks_mut(row_len)
            .enumerate()
            .for_each(|(y, out)| row(y, out));
    }
    RgbaImage::new(width, height, pixels)
}

/// Returns the colour of a texel with the diffuse texel `diffuse` and the specular texel
/// `specular`, both as the maps store them: the tinted diffuse colour moved towards the tinted
/// specular colour by its metalness, encoded.
fn metal_mix([red, green, blue]: [f32; 3], reflected: [f32; 3], tints: Tints) -> [u8; 3] {
    let metal = metal_share(reflected);
    let [tr, tg, tb] = tints.diffuse;
    let own = [red * tr, green * tg, blue * tb];
    let mix = |channel: usize| {
        let from = own.get(channel).copied().unwrap_or_default();
        let to = reflected.get(channel).copied().unwrap_or_default();
        encode((to - from).mul_add(metal, from))
    };
    [mix(0), mix(1), mix(2)]
}

fn iris_colour(rgb: [f32; 3], tint: [f32; 3], mask: f32) -> [u8; 3] {
    let [red, green, blue] = rgb;
    let [r, g, b] = tint;
    // A coloured iris map contributes detail and brightness without biasing the chosen hue.
    let peak = red.max(green).max(blue);
    let coloured = r.max(g).max(b) - r.min(g).min(b) > f32::EPSILON;
    let channel = |source: f32, factor: f32| {
        let value = if coloured { peak } else { source };
        encode(value.mul_add(factor, -source).mul_add(mask, source))
    };
    [channel(red, r), channel(green, g), channel(blue, b)]
}

/// Computes a linear-light tint for metals and masked irises, preserving surface coverage.
pub(crate) fn base_colour(
    diffuse: &LoadedTexture,
    specular: Option<&LoadedTexture>,
    tints: Tints,
    mode: BaseAlpha,
    mask: Option<&RgbaImage>,
) -> Result<RgbaImage, TextureError> {
    let diffuse_transfer = diffuse.decoded_transfer();
    let diffuse_decode = colour_decoder(diffuse_transfer);
    let keep_alpha = !matches!(mode, BaseAlpha::Opaque | BaseAlpha::Iris) && diffuse.uses_opacity();
    let image = &diffuse.image;
    let size = (image.width() as usize, image.height() as usize);
    fill(image.width(), image.height(), |y, out| {
        for (x, target) in out.as_chunks_mut::<RGBA>().0.iter_mut().enumerate() {
            let [red, green, blue, alpha] =
                diffuse.straight_texel(texel(image, x, y), y * size.0 + x);
            let rgb = [red, green, blue];
            let [red, green, blue] = match specular {
                _ if mode == BaseAlpha::Iris && diffuse.has_alpha && alpha > 0 => {
                    iris_colour(rgb.map(diffuse_decode), tints.diffuse, unit(alpha))
                }
                Some(specular) => {
                    let [sr, sg, sb, _] = sampled_colour(specular, (x, y), size);
                    let reflected = specular_of(
                        [sr, sg, sb],
                        tints.specular,
                        colour_decoder(specular.decoded_transfer()),
                    );
                    metal_mix(rgb.map(diffuse_decode), reflected, tints)
                }
                None if diffuse_transfer == DdsTransfer::Linear => {
                    rgb.map(|value| encode(unit(value)))
                }
                None => rgb,
            };
            let coverage = mask.map_or(if keep_alpha { alpha } else { OPAQUE }, |mask| {
                let [r, g, b, _] = sampled(mask, (x, y), size);
                encode_share(luminance([r, g, b].map(unit)))
            });
            *target = [red, green, blue, coverage];
        }
    })
}

/// The channel or stencil palette that supplies surface coverage.
#[derive(Clone, Copy)]
pub(crate) enum Coverage {
    Red,
    Alpha,
    Stencil([[f32; 3]; 3]),
}

/// Returns a white or palette-tinted image with the selected coverage.
pub(crate) fn opacity_colour(
    opacity: &RgbaImage,
    coverage: Coverage,
) -> Result<RgbaImage, TextureError> {
    fill(opacity.width(), opacity.height(), |y, out| {
        for (x, target) in out.as_chunks_mut::<RGBA>().0.iter_mut().enumerate() {
            let [red, green, blue, alpha] = texel(opacity, x, y);
            *target = match coverage {
                Coverage::Red => [OPAQUE, OPAQUE, OPAQUE, red],
                Coverage::Alpha => [OPAQUE, OPAQUE, OPAQUE, alpha],
                Coverage::Stencil(colours) => decal_texel(colours, [red, green, blue]),
            };
        }
    })
}

/// Blends the decal colours using red above blue for a clear green mask (ADR-0310).
fn decal_texel(colours: [[f32; 3]; 3], masks: [u8; 3]) -> [u8; RGBA] {
    let [red, green, blue] = masks.map(|mask| f32::from(mask) / f32::from(OPAQUE));
    let weights = if green == 0.0 {
        [red, 0.0, blue * (1.0 - red)]
    } else {
        [
            red * (1.0 - green) * (1.0 - blue),
            green * (1.0 - blue),
            blue,
        ]
    };
    let [r, g, b] = mix(weights, colours).map(encode);
    let [mask_red, mask_green, mask_blue] = masks;
    [r, g, b, mask_red.max(mask_green).max(mask_blue)]
}

/// Returns the mean of `colours` weighted by `weights`; black when every weight is 0.
fn mix(weights: [f32; 3], colours: [[f32; 3]; 3]) -> [f32; 3] {
    let total = weights.iter().sum::<f32>().max(f32::EPSILON);
    let [first, second, third] = weights;
    let [[r0, g0, b0], [r1, g1, b1], [r2, g2, b2]] = colours;
    let mean = |a: f32, b: f32, c: f32| first.mul_add(a, second.mul_add(b, third * c)) / total;
    [mean(r0, r1, r2), mean(g0, g1, g2), mean(b0, b1, b2)]
}

/// Returns the normal map image of the engine's normal map `normal`: X and the reconstructed Z as
/// they are, Y inverted from the engine's convention (Y points down the image) to glTF's (up),
/// opaque.
pub(crate) fn normal_map(normal: &RgbaImage) -> Result<RgbaImage, TextureError> {
    fill(normal.width(), normal.height(), |y, out| {
        for (x, target) in out.as_chunks_mut::<RGBA>().0.iter_mut().enumerate() {
            let [red, green, blue, _] = texel(normal, x, y);
            *target = [red, OPAQUE - green, blue, OPAQUE];
        }
    })
}

/// The metallic-roughness image and what it carries.
pub(crate) struct MetallicRoughness {
    pub(crate) image: RgbaImage,
    pub(crate) roughness: bool,
    pub(crate) metallic: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Smoothness<'a> {
    NormalAlpha(&'a RgbaImage),
    ExplicitRgb(&'a RgbaImage),
    ExplicitRed(&'a RgbaImage),
}

impl Smoothness<'_> {
    fn finished_roughness(
        self,
        at: (usize, usize),
        size: (usize, usize),
        finish: Option<SurfaceFinish>,
    ) -> u8 {
        let Some(finish) = finish.filter(|finish| !finish.is_neutral()) else {
            return self.roughness(at, size);
        };
        let smoothness = match self {
            Self::NormalAlpha(image) => unit(sampled(image, at, size)[3]),
            Self::ExplicitRed(image) => unit(sampled(image, at, size)[0]),
            Self::ExplicitRgb(image) => {
                let [red, green, blue, _] = sampled(image, at, size);
                luminance([red, green, blue].map(unit))
            }
        };
        encode_share(finish.sampled_roughness(smoothness))
    }

    fn roughness(self, at: (usize, usize), size: (usize, usize)) -> u8 {
        match self {
            Self::NormalAlpha(image) => OPAQUE - sampled(image, at, size)[3],
            Self::ExplicitRed(image) => OPAQUE - sampled(image, at, size)[0],
            Self::ExplicitRgb(image) => {
                let [red, green, blue, _] = sampled(image, at, size);
                OPAQUE - encode_share(luminance([red, green, blue].map(unit)))
            }
        }
    }
}

/// Returns the metallic-roughness image, glTF's roughness in green and metalness in blue, from the
/// inverse of selected smoothness and the tinted specular map. An unused channel stays full for
/// the material factor. The size comes from normal-derived smoothness, specular or explicit gloss
/// in that order; returns `None` when both inputs are absent.
pub(crate) fn metallic_roughness(
    gloss: Option<Smoothness<'_>>,
    specular: Option<&LoadedTexture>,
    tint: [f32; 3],
    finish: Option<SurfaceFinish>,
) -> Result<Option<MetallicRoughness>, TextureError> {
    let size = match (gloss, specular) {
        (Some(Smoothness::NormalAlpha(image)), _)
        | (Some(Smoothness::ExplicitRgb(image) | Smoothness::ExplicitRed(image)), None) => image,
        (_, Some(texture)) => &texture.image,
        (None, None) => return Ok(None),
    };
    let dimensions = (size.width() as usize, size.height() as usize);
    let image = fill(size.width(), size.height(), |y, out| {
        for (x, target) in out.as_chunks_mut::<RGBA>().0.iter_mut().enumerate() {
            let roughness = gloss.map_or(OPAQUE, |gloss| {
                gloss.finished_roughness((x, y), dimensions, finish)
            });
            let metallic = specular.map_or(OPAQUE, |specular| {
                let [red, green, blue, _] = sampled_colour(specular, (x, y), dimensions);
                encode_share(metal_share(specular_of(
                    [red, green, blue],
                    tint,
                    colour_decoder(specular.decoded_transfer()),
                )))
            });
            *target = [OPAQUE, roughness, metallic, OPAQUE];
        }
    })?;
    Ok(Some(MetallicRoughness {
        image,
        roughness: gloss.is_some(),
        metallic: specular.is_some(),
    }))
}

fn sampled_colour(texture: &LoadedTexture, at: (usize, usize), size: (usize, usize)) -> [u8; RGBA] {
    let image = &texture.image;
    let width = image.width() as usize;
    let x = nearest(at.0, width, size.0);
    let y = nearest(at.1, image.height() as usize, size.1);
    texture.straight_texel(texel(image, x, y), y * width + x)
}

pub(crate) fn encode_share(share: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the share is between 0 and 1"
    )]
    let byte = (share.clamp(0.0, 1.0) * 255.0).round() as u8;
    byte
}
