// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::texture_loader::LoadedTexture;

/// A 2048-pixel atlas retains 128 texels per side to separate neighbouring UV islands.
pub const ATLAS_MIP: u32 = 4;

/// Averages linear RGB at triangle UV centroids weighted by model-space area.
/// A missing vertex rejects the range, while unusable triangles and trailing indices are skipped.
#[must_use]
pub fn atlas_colour(
    texture: &LoadedTexture,
    indices: &[u32],
    vertex: impl Fn(u32) -> Option<([f32; 3], [f32; 2])>,
) -> Option<[f32; 3]> {
    let mut total = 0.0_f64;
    let mut sum = [0.0_f64; 3];
    for &[a, b, c] in indices.as_chunks::<3>().0 {
        let (first, uv_a) = vertex(a)?;
        let (second, uv_b) = vertex(b)?;
        let (third, uv_c) = vertex(c)?;
        let weight = double_area(first, second, third);
        if !weight.is_finite() || weight <= 0.0 {
            continue;
        }
        let uv = [
            (uv_a[0] + uv_b[0] + uv_c[0]) / 3.0,
            (uv_a[1] + uv_b[1] + uv_c[1]) / 3.0,
        ];
        let Some(colour) = texture.nearest_colour(uv) else {
            continue;
        };
        let weight = f64::from(weight);
        total += weight;
        for (channel, sample) in sum.iter_mut().zip(colour) {
            *channel = weight.mul_add(f64::from(sample), *channel);
        }
    }
    if total == 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "an average of unit channels fits f32"
    )]
    let mean = sum.map(|value| (value / total) as f32);
    Some(mean)
}

pub(crate) fn double_area(origin: [f32; 3], second: [f32; 3], third: [f32; 3]) -> f32 {
    let edge = |point: [f32; 3]| {
        [
            point[0] - origin[0],
            point[1] - origin[1],
            point[2] - origin[2],
        ]
    };
    let [ax, ay, az] = edge(second);
    let [bx, by, bz] = edge(third);
    let x = ay.mul_add(bz, -(az * by));
    let y = az.mul_add(bx, -(ax * bz));
    let z = ax.mul_add(by, -(ay * bx));
    x.mul_add(x, y.mul_add(y, z * z)).sqrt()
}

#[cfg(test)]
mod tests {
    use p4kx_texture::RgbaImage;

    use crate::texture_loader::LoadedTexture;

    #[test]
    fn flat_colour_weights_visible_geometry_and_keeps_authored_magenta()
    -> Result<(), Box<dyn std::error::Error>> {
        let pixels = [[255, 0, 255, 255], [0, 0, 0, 255]];
        let texture = LoadedTexture::new(RgbaImage::new(2, 1, pixels.concat())?, false);
        let vertex = |x, y, u| ([x, y, 0.0], [u, 0.5]);
        let vertices = [
            vertex(0.0, 0.0, 0.25),
            vertex(1.0, 0.0, 0.25),
            vertex(0.0, 1.0, 0.25),
            vertex(0.0, 0.0, 0.75),
            vertex(3.0, 0.0, 0.75),
            vertex(0.0, 1.0, 0.75),
        ];
        let indices = [0, 1, 2, 3, 4, 5, 0, 0, 0];
        assert_eq!(
            super::atlas_colour(&texture, &indices, |index| vertices
                .get(index as usize)
                .copied()),
            Some([0.25, 0.0, 0.25]),
            "a quarter of the area uses the magenta texel"
        );
        Ok(())
    }

    #[test]
    fn invalid_triangles_are_skipped_but_missing_vertices_reject_the_range()
    -> Result<(), Box<dyn std::error::Error>> {
        let pixels = [[0, 255, 0, 255], [255, 0, 0, 255]];
        let texture = LoadedTexture::new(RgbaImage::new(2, 1, pixels.concat())?, false);
        let vertices = [
            ([0.0, 0.0, 0.0], [0.75, 0.5]),
            ([0.0, 1.0, 0.0], [1.50, 0.5]),
            ([0.0, 0.0, 1.0], [1.50, 0.5]),
            ([0.0, 0.0, f32::INFINITY], [0.75, 0.5]),
            ([0.0, 0.0, 2.0], [f32::NAN, 0.5]),
        ];
        let sample = |indices: &[u32]| {
            super::atlas_colour(&texture, indices, |index| {
                vertices.get(index as usize).copied()
            })
        };
        assert_eq!(
            sample(&[0, 1, 3, 0, 1, 4, 0, 1, 2, 9]),
            Some([0.0, 1.0, 0.0]),
            "only the finite triangle contributes at its wrapped centroid"
        );
        assert_eq!(sample(&[0, 1, 4, 0, 0, 0]), None, "no usable triangle");
        assert_eq!(sample(&[0, 1, 2, 0, 1, 9]), None, "incomplete vertex data");
        Ok(())
    }
}
