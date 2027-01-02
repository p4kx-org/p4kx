// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use p4kx_extraction::{DxgiFormat, PathIndex, Texture, TextureFormat};
use png::{BitDepth, ColorType, Encoder};

use super::export::{ColourDetail, SurfaceError};
use crate::PackageWriteContext;

pub(super) const WIDTH: u32 = 1024;
pub(super) const HEIGHT: u32 = WIDTH / 2;
const MAX_TEXELS: u64 = 16 << 20;
const MAX_SIDE: u32 = 16384;
const R16_UNORM: TextureFormat = TextureFormat::Dxgi(DxgiFormat(56));

pub(super) struct Grid<T> {
    width: u32,
    height: u32,
    values: Vec<T>,
}

impl<T: Copy> Grid<T> {
    pub(super) fn new(width: u32, height: u32, values: Vec<T>) -> Result<Self, SurfaceError> {
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) != values.len() as u64
        {
            return Err(SurfaceError::Invalid("invalid map dimensions"));
        }
        Ok(Self {
            width,
            height,
            values,
        })
    }

    #[expect(
        clippy::indexing_slicing,
        reason = "Both axes are bounded by the validated grid dimensions"
    )]
    fn at(&self, x: u32, y: u32) -> T {
        self.values
            [y.min(self.height - 1) as usize * self.width as usize + (x % self.width) as usize]
    }

    // Global maps start at +X. The web globe starts half a turn later at -X.
    pub(super) fn sample(&self, x: u32, y: u32, width: u32, height: u32) -> T {
        let u = (x + width / 2) % width;
        self.at(
            (2 * u + 1) * self.width / (2 * width),
            (2 * y + 1) * self.height / (2 * height),
        )
    }
}

pub(super) type Colour = [u8; 4];

fn texture<'a>(index: &PathIndex<'a>, file: &str) -> Result<Texture<'a>, SurfaceError> {
    let path = p4kx_gltf::texture_path(file).ok_or(SurfaceError::Invalid("invalid map path"))?;
    let texture = Texture::from_index(index, &format!("Data/{path}"))?;
    let header = texture.header();
    if header.images(0) != 1
        || header.width().max(header.height()) > MAX_SIDE
        || u64::from(header.width()) * u64::from(header.height()) > MAX_TEXELS
    {
        return Err(SurfaceError::Invalid(
            "unsupported planetary map dimensions",
        ));
    }
    Ok(texture)
}

impl Grid<Colour> {
    // The Starmap material seam is one quarter-turn before the globe seam.
    pub(super) fn starmap_rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let [red, green, blue, _] = self.at(x + self.width / 4, y);
        [red, green, blue]
    }

    pub(super) fn starmap(
        index: &PathIndex<'_>,
        file: &str,
        detail: ColourDetail,
        context: &PackageWriteContext<'_>,
    ) -> Result<(String, Option<String>), SurfaceError> {
        let map = texture(index, file)?;
        let header = map.header();
        let scale = header.width() / WIDTH;
        if !scale.is_power_of_two()
            || header.width() != scale * WIDTH
            || header.height() != scale * HEIGHT
        {
            return Err(SurfaceError::Invalid(
                "incompatible Starmap texture dimensions",
            ));
        }
        let level = scale.trailing_zeros();
        let compact = Self::decode(&map, level)?.encode(context)?;
        let native = if detail == ColourDetail::Native && level != 0 {
            Some(Self::decode(&map, 0)?.encode(context)?)
        } else {
            None
        };
        Ok((compact, native))
    }

    fn encode(&self, context: &PackageWriteContext<'_>) -> Result<String, SurfaceError> {
        encode(context, self.width, self.height, |x, y| {
            self.starmap_rgb(x, y)
        })
    }

    fn decode(texture: &Texture<'_>, level: u32) -> Result<Self, SurfaceError> {
        let mip = texture.decode_mip(level)?;
        let (width, height) = (mip.width(), mip.height());
        let pixels = mip.into_pixels();
        let (values, _) = pixels.as_chunks::<4>();
        Self::new(width, height, values.to_vec())
    }

    pub(super) fn load(index: &PathIndex<'_>, file: &str) -> Result<Self, SurfaceError> {
        Self::decode(&texture(index, file)?, 0)
    }
}

impl Grid<u16> {
    pub(super) fn elevation(index: &PathIndex<'_>, file: &str) -> Result<Self, SurfaceError> {
        let texture = texture(index, file)?;
        if texture.header().format() != R16_UNORM {
            return Err(SurfaceError::Invalid(
                "expected a bounded R16 elevation map",
            ));
        }
        let mip = texture.read_mip(0)?;
        let values = mip
            .data()
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes)
            .collect();
        Self::new(mip.width(), mip.height(), values)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Rounded channel is clamped to the byte range"
)]
pub(super) const fn byte(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

pub(super) fn png<const N: usize>(
    context: &PackageWriteContext<'_>,
    pixel: impl Fn(u32, u32) -> [u8; N],
) -> Result<String, SurfaceError> {
    encode(context, WIDTH, HEIGHT, pixel)
}

fn encode<const N: usize>(
    context: &PackageWriteContext<'_>,
    width: u32,
    height: u32,
    pixel: impl Fn(u32, u32) -> [u8; N],
) -> Result<String, SurfaceError> {
    let (colour, depth) = match N {
        1 => (ColorType::Grayscale, BitDepth::Eight),
        2 => (ColorType::Grayscale, BitDepth::Sixteen),
        3 => (ColorType::Rgb, BitDepth::Eight),
        _ => return Err(SurfaceError::Invalid("unsupported surface pixel")),
    };
    let mut pixels = Vec::with_capacity((width * height) as usize * N);
    for y in 0..height {
        context.check()?;
        for x in 0..width {
            pixels.extend(pixel(x, y));
        }
    }
    let mut bytes = Vec::new();
    let mut encoder = Encoder::new(&mut bytes, width, height);
    encoder.set_color(colour);
    encoder.set_depth(depth);
    encoder.set_compression(png::Compression::Balanced);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(STANDARD.encode(bytes))
}
