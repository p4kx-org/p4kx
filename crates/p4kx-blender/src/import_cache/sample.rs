// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Linear Solid colours for a specific indexed mesh slot.

use std::collections::BTreeMap;

use crate::png_samples::{Pixels, Uv};
use p4kx_gltf::FaceSample;

use super::recipe::{Coat, Colour, Map, Paint};
use crate::TextureEncoding;

pub(super) struct Image<'a> {
    pub pixels: &'a Pixels,
    pub encoding: TextureEncoding,
}

pub(super) type Images<'a> = BTreeMap<String, Image<'a>>;

fn normalized(byte: u8) -> f64 {
    f64::from(f32::from(byte) * (1.0 / 255.0))
}

fn linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

impl Map {
    #[expect(
        clippy::suboptimal_flops,
        reason = "round before adding the offset at atlas boundaries"
    )]
    pub(super) fn uv(&self, [u, v]: [f64; 2], repeat: f64) -> Option<Uv> {
        let [x, y] = self.tiling;
        let [dx, dy] = self.offset;
        let u = u * x * repeat + dx;
        let v = v * y * repeat + dy;
        (u.is_finite() && v.is_finite()).then_some(Uv { u, v })
    }
}

impl Image<'_> {
    fn sample(&self, map: &Map, uv: [f64; 2], repeat: f64) -> Option<(Colour, f64)> {
        let [red, green, blue, alpha] = self.pixels.read(map.uv(uv, repeat)?)?;
        let rgb = [red, green, blue].map(normalized);
        let rgb = if self.encoding == TextureEncoding::Srgb {
            rgb.map(linear)
        } else {
            rgb
        };
        Some((rgb, normalized(alpha)))
    }
}

fn lookup(
    images: &Images<'_>,
    map: Option<&Map>,
    uv: Option<[f64; 2]>,
    repeat: f64,
) -> Option<(Colour, f64)> {
    let Some(map) = map else {
        return Some(([1.0; 3], 1.0));
    };
    images.get(&map.texture)?.sample(map, uv?, repeat)
}

fn overlay(value: f64, red: f64, strength: f64) -> f64 {
    let adjusted = if value < 0.5 {
        2.0 * value * red
    } else {
        (-2.0 * (1.0 - value)).mul_add(1.0 - red, 1.0)
    };
    (adjusted - value).mul_add(strength, value)
}

enum Sample {
    Transparent,
    Opaque(Colour),
}

impl Coat {
    fn sample(&self, face: &FaceSample, images: &Images<'_>) -> Option<Sample> {
        let get = |slot: &Option<Map>| lookup(images, slot.as_ref(), face.uv, self.repeat);
        let (mut diffuse, alpha) = get(&self.diffuse)?;
        if alpha < self.cutoff {
            return Some(Sample::Transparent);
        }
        let (mut specular, _) = get(&self.reflection)?;
        let (detail, _) = get(&self.detail)?;
        let (shade, _) = lookup(images, self.macro_map.as_ref(), face.uv, self.macro_repeat)?;
        for (c, scale) in specular.iter_mut().zip(self.specular) {
            *c *= scale;
        }
        let [red, green, blue] = specular;
        let luminance = red.mul_add(0.2126, green.mul_add(0.7152, blue * 0.0722));
        let metal = ((luminance - 0.15) / 0.35).clamp(0.0, 1.0);
        for (((value, tint), reflection), ao) in
            diffuse.iter_mut().zip(self.tint).zip(specular).zip(shade)
        {
            *value *= tint;
            if self.detail.is_some() {
                *value = overlay(*value, detail[0], self.detail_strength);
            }
            *value = (reflection - *value).mul_add(metal, *value) * ao * self.weight;
        }
        Some(Sample::Opaque(diffuse))
    }
}

impl Paint {
    pub(super) fn average(&self, faces: &[FaceSample], images: &Images<'_>) -> Option<Colour> {
        let mut sum = [0.0; 3];
        let mut area = 0.0;
        for face in faces {
            let Sample::Opaque(mut rgb) = self.base.sample(face, images)? else {
                if self.wear.is_some() {
                    return None;
                }
                continue;
            };
            if let Some(wear) = &self.wear {
                let weight = ((1.0 - face.red?) * self.strength).clamp(0.0, 1.0);
                let Sample::Opaque(worn) = wear.sample(face, images)? else {
                    return None;
                };
                for (value, other) in rgb.iter_mut().zip(worn) {
                    *value = (other - *value).mul_add(weight, *value);
                }
            }
            area += face.area;
            for (total, value) in sum.iter_mut().zip(rgb) {
                *total = value.mul_add(face.area, *total);
            }
        }
        let rgb = sum.map(|value| value / area);
        rgb.iter().all(|c| (0.0..=1.0).contains(c)).then_some(rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::{Coat, FaceSample, Image, Images, Map, Paint, Pixels, TextureEncoding, normalized};
    use p4kx_texture::RgbaImage;
    use std::sync::Arc;

    fn tile() -> Map {
        Map {
            texture: "atlas".to_owned(),
            tiling: [2.0, 1.0],
            offset: [-0.5, 0.0],
        }
    }

    fn face(u: f64, area: f64) -> FaceSample {
        FaceSample {
            uv: Some([u, 0.25]),
            area,
            red: Some(0.5),
        }
    }

    #[test]
    fn wrapped_centres_respect_rows_cutout_and_srgb() -> Result<(), Box<dyn std::error::Error>> {
        let pixels = RgbaImage::new(
            2,
            2,
            vec![
                0, 255, 0, 255, 0, 255, 0, 255, 128, 0, 0, 127, 0, 0, 255, 128,
            ],
        )?;
        let pixels = Pixels::Full(Arc::new(pixels));
        let images = Images::from([(
            "atlas".to_owned(),
            Image {
                pixels: &pixels,
                encoding: TextureEncoding::Srgb,
            },
        )]);
        let mut paint = Paint {
            base: Coat::flat([1.; 3]),
            wear: None,
            strength: 0.,
        };
        paint.base.diffuse = Some(tile());
        let faces = [face(0.25, 3.), face(0., 1.)];
        let [red, green, blue] = paint.average(&faces, &images).ok_or("coverage")?;
        assert!(
            0.75_f64.mul_add(-0.215_860_5, red).abs() < 1e-6
                && green.abs() < 1e-6
                && (blue - 0.25).abs() < 1e-6,
            "sRGB area weighting"
        );
        paint.base.cutoff = normalized(127).next_up();
        assert_eq!(
            paint.average(&faces, &images),
            Some([0., 0., 1.]),
            "strict cutout"
        );
        paint.base.cutoff = normalized(128).next_up();
        assert!(
            paint.average(&faces, &images).is_none(),
            "no covered samples"
        );
        Ok(())
    }

    #[test]
    fn detail_macro_reflection_and_inverse_red_wear_are_linear()
    -> Result<(), Box<dyn std::error::Error>> {
        let pixels = RgbaImage::new(1, 1, vec![255, 0, 255, 255])?;
        let pixels = Pixels::Full(Arc::new(pixels));
        let images = Images::from([(
            "atlas".to_owned(),
            Image {
                pixels: &pixels,
                encoding: TextureEncoding::Data,
            },
        )]);
        let mut base = Coat::flat([0.25, 0.75, 0.75]);
        base.detail = Some(tile());
        base.macro_map = Some(tile());
        let mut wear = Coat::flat([0.; 3]);
        wear.specular = [1.; 3];
        wear.reflection = Some(tile());
        let paint = Paint {
            base,
            wear: Some(wear),
            strength: 0.5,
        };
        let rgb = paint.average(&[face(0., 1.)], &images).ok_or("paint")?;
        let metal = (0.2126 + 0.0722 - 0.15) / 0.35;
        for (c, want) in rgb.into_iter().zip([
            0.25_f64.mul_add(metal, 0.375 * 0.75),
            0.,
            0.25_f64.mul_add(metal, 0.875 * 0.75),
        ]) {
            assert!((c - want).abs() < 1e-6, "linear blend");
        }
        Ok(())
    }
}
