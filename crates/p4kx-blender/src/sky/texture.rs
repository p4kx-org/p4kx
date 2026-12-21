// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{Archive, Texture};
use p4kx_model::{Material, MaterialLibrary};
use p4kx_texture::{DdsTransfer, HdrImage, RgbaImage};
use sky_sampling::{DVec2, Vec3, Vec4};

const GLOW_SCALE: f32 = 400.0;
const MAX_TEXELS: u64 = 128 << 20;

#[derive(Default)]
pub(super) struct Faces {
    images: BTreeMap<usize, Face>,
    texels: u64,
}

impl Faces {
    pub(super) fn add(
        &mut self,
        slot: usize,
        library: &MaterialLibrary,
        archive: &Archive,
    ) -> Result<(), String> {
        if self.images.contains_key(&slot) {
            return Ok(());
        }
        let id = u16::try_from(slot).map_err(|e| e.to_string())?;
        let material = library
            .material(id)
            .ok_or_else(|| format!("missing sky slot {slot}"))?;
        let face = Face::load(material, archive, &mut self.texels)?;
        self.images.insert(slot, face);
        Ok(())
    }

    pub(super) fn blend(&self, behind: Vec3, (slot, uv): (usize, DVec2)) -> Vec3 {
        let Some(face) = self.images.get(&slot) else {
            return behind;
        };
        let rgba = face.sample(uv);
        let alpha = rgba.w * face.opacity;
        (rgba.truncate() * face.gain) * alpha + behind * (1.0 - alpha)
    }
}

enum Pixels {
    Hdr(HdrImage),
    Bytes(RgbaImage, Box<[f32; 256]>),
}

struct Face {
    data: Pixels,
    width: u32,
    height: u32,
    gain: Vec3,
    opacity: f32,
    tile: [bool; 2],
}

fn transfer(srgb: bool) -> Box<[f32; 256]> {
    Box::new(std::array::from_fn(|i| {
        let v = f32::from(u8::try_from(i).unwrap_or_default()) / 255.0;
        if !srgb {
            v
        } else if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }))
}

impl Face {
    fn load(material: &Material, archive: &Archive, used: &mut u64) -> Result<Self, String> {
        if !material.shader.eq_ignore_ascii_case("DistanceNebula") {
            return Err(format!("unknown sky shader {}", material.shader));
        }
        let slot = material
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case("TexSlot1"))
            .ok_or("missing sky texture")?;
        let file = p4kx_gltf::texture_path(&slot.file).ok_or("invalid sky image path")?;
        let texture =
            Texture::from_archive(archive, &format!("Data/{file}")).map_err(|e| e.to_string())?;
        let header = texture.header();
        let (width, height) = (header.width(), header.height());
        *used = used.saturating_add(u64::from(width) * u64::from(height));
        if *used > MAX_TEXELS || width == 0 || height == 0 {
            return Err("sky image budget exceeded".into());
        }
        let data = if header.format().is_high_range() {
            Pixels::Hdr(texture.decode_mip_hdr(0).map_err(|e| e.to_string())?)
        } else {
            Pixels::Bytes(
                texture.decode_mip(0).map_err(|e| e.to_string())?,
                transfer(
                    texture
                        .source_metadata()
                        .transfer
                        .is_some_and(|t| t.effective == DdsTransfer::Srgb),
                ),
            )
        };
        let gain = Vec3::from_array(material.diffuse) * (GLOW_SCALE * material.glow.powi(2));
        if !gain.is_finite() || !(0.0..=1.0).contains(&material.opacity) {
            return Err("invalid sky radiance".into());
        }
        let tile = ["IsTileU", "IsTileV"].map(|axis| {
            !slot
                .attributes
                .iter()
                .any(|(key, value)| key.eq_ignore_ascii_case(axis) && value == "0")
        });
        Ok(Self {
            data,
            width,
            height,
            gain,
            opacity: material.opacity,
            tile,
        })
    }

    fn pixel(&self, x: usize, y: usize) -> Vec4 {
        let index = y * self.width as usize + x;
        match &self.data {
            Pixels::Hdr(image) => {
                let rgb = image
                    .pixels()
                    .as_chunks::<3>()
                    .0
                    .get(index)
                    .copied()
                    .unwrap_or_default();
                let a = image
                    .alpha()
                    .and_then(|v| v.get(index))
                    .copied()
                    .unwrap_or(1.0);
                Vec3::from_array(rgb).extend(a)
            }
            Pixels::Bytes(image, table) => {
                let [red, green, blue, alpha] = image
                    .pixels()
                    .as_chunks::<4>()
                    .0
                    .get(index)
                    .copied()
                    .unwrap_or_default();
                let decode = |v: u8| table.get(usize::from(v)).copied().unwrap_or_default();
                Vec4::new(
                    decode(red),
                    decode(green),
                    decode(blue),
                    f32::from(alpha) / 255.0,
                )
            }
        }
    }

    fn sample(&self, uv: DVec2) -> Vec4 {
        let (x0, x1, u) = axis(uv.x, self.width, self.tile[0]);
        let (y0, y1, v) = axis(uv.y, self.height, self.tile[1]);
        let row = |y| self.pixel(x0, y).lerp(self.pixel(x1, y), u);
        row(y0).lerp(row(y1), v)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "coordinates wrap or clamp inside the non-empty face, weights lie in [0,1]"
)]
fn axis(uv: f64, size: u32, tiled: bool) -> (usize, usize, f32) {
    let n = f64::from(size);
    let at = uv.mul_add(n, -0.5);
    let first = at.floor();
    let index = |i: f64| {
        if tiled {
            i.rem_euclid(n) as usize % size as usize
        } else {
            i.clamp(0.0, n - 1.0) as usize
        }
    };
    (index(first), index(first + 1.0), (at - first) as f32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bilinear_addressing_wraps_only_tiled_axes() {
        assert_eq!(super::axis(0.0, 4, true), (3, 0, 0.5));
        assert_eq!(super::axis(0.0, 4, false), (0, 0, 0.5));
        assert_eq!(super::axis(1.0, 4, false), (3, 3, 0.5));
    }
}
