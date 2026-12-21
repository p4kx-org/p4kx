// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_gltf::ViewportTile;
use p4kx_texture::{RgbaImage, TextureError};
use schemars::JsonSchema;
use serde::Serialize;

use crate::TextureEncoding;
use crate::texture_encoding::TextureMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
pub(crate) struct Facts {
    pub(crate) min_alpha: u8,
    pub(crate) unused_red: bool,
}

impl Facts {
    fn of(image: &RgbaImage, encoding: TextureEncoding) -> Self {
        let mut min_alpha = u8::MAX;
        let mut packed = encoding == TextureEncoding::Data;
        let mut saturated = false;
        let (mut low_g, mut high_g, mut low_a, mut high_a) = (false, false, false, false);
        for &[r, g, _, a] in image.pixels().as_chunks::<4>().0 {
            min_alpha = min_alpha.min(a);
            packed &= r >= 254;
            saturated |= r == 255;
            low_g |= g < 128;
            high_g |= g >= 128;
            low_a |= a < 128;
            high_a |= a >= 128;
        }
        Self {
            min_alpha,
            unused_red: packed && saturated && low_g && high_g && low_a && high_a,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Uv {
    pub(crate) u: f64,
    pub(crate) v: f64,
}

impl Uv {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "wrapped finite coordinates times a nonzero u32 image dimension"
    )]
    fn index(self, width: u32, height: u32) -> u32 {
        let x = (self.u.rem_euclid(1.0) * f64::from(width)) as u32 % width;
        let y = (self.v.rem_euclid(1.0) * f64::from(height)) as u32 % height;
        (height - 1 - y) * width + x
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pixels {
    Full(Arc<RgbaImage>),
    Sparse {
        width: u32,
        height: u32,
        samples: Box<[(u32, [u8; 4])]>,
    },
}

impl Pixels {
    pub(crate) fn read(&self, uv: Uv) -> Option<[u8; 4]> {
        match self {
            Self::Full(image) => {
                let index = uv.index(image.width(), image.height());
                image
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .get(index as usize)
                    .copied()
            }
            Self::Sparse {
                width,
                height,
                samples,
            } => {
                let index = uv.index(*width, *height);
                let found = samples.binary_search_by_key(&index, |(i, _)| *i).ok()?;
                samples.get(found).map(|(_, pixel)| *pixel)
            }
        }
    }

    fn retain(
        image: Arc<RgbaImage>,
        requests: &[Uv],
        budget: &mut usize,
        tile: Option<&mut ViewportTile>,
    ) -> Option<Self> {
        let width = image.width();
        let height = image.height();
        let raw = image.pixels().as_chunks::<4>().0;
        let mut keys: Vec<_> = requests.iter().map(|uv| uv.index(width, height)).collect();
        keys.sort_unstable();
        keys.dedup();
        let bytes = keys.len() * size_of::<(u32, [u8; 4])>();
        if bytes > 0 && bytes < image.pixels().len() && bytes <= *budget {
            let samples = keys
                .into_iter()
                .map(|index| Some((index, *raw.get(index as usize)?)))
                .collect::<Option<Box<[_]>>>()?;
            *budget -= bytes;
            return Some(Self::Sparse {
                width,
                height,
                samples,
            });
        }
        if keys.is_empty() {
            return None;
        }
        if let Some(left) = budget.checked_sub(image.pixels().len()) {
            *budget = left;
        } else if !tile.is_some_and(|t| t.share_source(&image, budget)) {
            return None;
        }
        Some(Self::Full(image))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Png {
    pub(crate) facts: Facts,
    pub(crate) pixels: Option<Pixels>,
}

impl Png {
    pub(crate) fn new(image: RgbaImage, encoding: TextureEncoding, mode: TextureMode) -> Self {
        let facts = Facts::of(&image, encoding);
        let pixels =
            (!matches!(mode, TextureMode::Normal { .. })).then(|| Pixels::Full(Arc::new(image)));
        Self { facts, pixels }
    }

    pub(crate) fn reserve(
        &mut self,
        requests: &[Uv],
        budget: &mut usize,
        tile: Option<&mut ViewportTile>,
    ) {
        if let Some(Pixels::Full(image)) = self.pixels.take() {
            self.pixels = Pixels::retain(image, requests, budget, tile);
        }
    }
}

/// Returns `image` with the green channel inverted: the engine's normal maps have Y pointing down
/// the image, glTF's and OpenGL's up.
pub(crate) fn flip_green(image: RgbaImage) -> Result<RgbaImage, TextureError> {
    let (width, height) = (image.width(), image.height());
    let mut pixels = image.into_pixels();
    for [_, green, _, _] in pixels.as_chunks_mut::<4>().0 {
        *green = u8::MAX - *green;
    }
    RgbaImage::new(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{Facts, Pixels, RgbaImage, TextureEncoding, Uv};

    #[test]
    fn sparse_atlases_share_a_bounded_budget() -> Result<(), Box<dyn std::error::Error>> {
        let source = Arc::new(RgbaImage::new(4, 2, (0..32).collect())?);
        let bottom = Uv { u: 1.0, v: 0.0 };
        let top = Uv { u: -0.25, v: 0.5 };
        let mut budget = 24;
        let a = Pixels::retain(Arc::clone(&source), &[bottom, bottom], &mut budget, None)
            .ok_or("bottom")?;
        let b =
            Pixels::retain(Arc::clone(&source), &[bottom, top], &mut budget, None).ok_or("both")?;
        assert_eq!(a.read(bottom), Some([16, 17, 18, 19]));
        assert_eq!(a.read(top), None);
        assert_eq!(b.read(top), Some([12, 13, 14, 15]));
        assert_eq!(budget, 0);
        assert!(Pixels::retain(source, &[bottom], &mut budget, None).is_none());
        Ok(())
    }

    #[test]
    fn packed_red_requires_saturation_and_both_signed_channels()
    -> Result<(), Box<dyn std::error::Error>> {
        let packed = |bytes: [u8; 8]| -> Result<_, super::TextureError> {
            let image = RgbaImage::new(2, 1, bytes.to_vec())?;
            Ok(Facts::of(&image, TextureEncoding::Data))
        };
        assert_eq!(
            packed([254, 127, 0, 128, 255, 128, 0, 127])?,
            Facts {
                min_alpha: 127,
                unused_red: true
            }
        );
        for pixels in [
            [253, 127, 0, 128, 255, 128, 0, 127],
            [254, 127, 0, 128, 254, 128, 0, 127],
            [255, 127, 0, 128, 255, 127, 0, 127],
            [255, 127, 0, 128, 255, 128, 0, 128],
        ] {
            assert!(!packed(pixels)?.unused_red);
        }
        let image = RgbaImage::new(2, 1, vec![254, 127, 0, 128, 255, 128, 0, 127])?;
        assert!(!Facts::of(&image, TextureEncoding::Srgb).unused_red);
        Ok(())
    }
}
