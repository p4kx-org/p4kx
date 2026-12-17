// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{MaterialLibrary, Mesh};

use super::PreviewImages;
use crate::{LoadedTexture, TextureLoader, indexed_surface, layer_sampling, texture_roles};

pub(super) const LIBRARY: &str =
    "objects/spaceships/ships/drak/caterpillar/drak_caterpillar_exterior";
pub(super) const SENSOR: u16 = 54;

const OPAQUE: &str = "objects/spaceships/ships/drak/textures/glows/drake_glows_noalpha_diff.dds";
const TRANSLUCENT: &str = "objects/spaceships/ships/drak/textures/glows/drake_glows_diff.dds";
#[cfg(test)]
mod tests;

const ATLAS_SIDE: u32 = 512;
const LAST_LOCAL_MIP: u32 = 5;

const CAMERA_SURFACES: [[u8; 32]; 8] = [
    [
        0x6d, 0x40, 0x67, 0x00, 0x3a, 0xe7, 0x1e, 0x88, 0xfd, 0x1f, 0x82, 0x40, 0x9a, 0xee, 0x98,
        0x05, 0xa3, 0x89, 0xdb, 0x11, 0xd3, 0x5b, 0x89, 0x38, 0x94, 0x36, 0xf6, 0xc4, 0x99, 0xc3,
        0x6d, 0xe1,
    ],
    [
        0x52, 0x28, 0xcd, 0x8b, 0xff, 0xe5, 0x33, 0xaa, 0x08, 0x1e, 0x12, 0x4e, 0xd5, 0x62, 0x66,
        0x50, 0xf0, 0xae, 0x98, 0x47, 0x10, 0xce, 0x0a, 0x07, 0x19, 0x8d, 0x0f, 0x13, 0x17, 0xe6,
        0x78, 0x20,
    ],
    [
        0xcd, 0x80, 0x9c, 0x54, 0xe6, 0x74, 0x1d, 0x1b, 0x58, 0xa8, 0xde, 0x4e, 0x07, 0x26, 0x4f,
        0x91, 0x56, 0xd5, 0xf8, 0xd9, 0x90, 0x7a, 0xf8, 0x87, 0x56, 0x30, 0x86, 0x62, 0x0e, 0x12,
        0xae, 0x8f,
    ],
    [
        0x85, 0x5d, 0xd8, 0xa6, 0xa8, 0x9d, 0x15, 0xab, 0xd2, 0xe7, 0xf2, 0xcf, 0x7f, 0xe9, 0x5a,
        0x93, 0x91, 0xf5, 0x60, 0xd6, 0x91, 0xd9, 0x3c, 0x09, 0x4e, 0x65, 0x4c, 0x2a, 0x19, 0xfd,
        0x9a, 0x7c,
    ],
    [
        0x1c, 0xd2, 0xee, 0x77, 0x58, 0xb2, 0x93, 0xe7, 0xa6, 0x88, 0x1e, 0xbe, 0xea, 0x10, 0x83,
        0x4d, 0xb0, 0x96, 0x00, 0x29, 0x1f, 0x16, 0xcc, 0x5a, 0xf9, 0xf1, 0x53, 0x97, 0x82, 0xc1,
        0xb3, 0x02,
    ],
    [
        0x67, 0xee, 0xcb, 0xc0, 0x6a, 0x3c, 0xb7, 0x66, 0x57, 0x5e, 0x1c, 0x9f, 0xc8, 0x03, 0x7e,
        0x8f, 0x45, 0x2c, 0x83, 0x5f, 0xca, 0xe1, 0x20, 0x97, 0xcb, 0xa5, 0x90, 0x4b, 0x31, 0x05,
        0x34, 0x4c,
    ],
    [
        0xf3, 0x66, 0xe8, 0xac, 0xdd, 0x4e, 0x80, 0xf3, 0xd8, 0x4e, 0x7e, 0xed, 0x4e, 0xbe, 0x80,
        0x72, 0xea, 0xa7, 0x1b, 0xee, 0xa2, 0xbb, 0xf5, 0x25, 0xa6, 0x1e, 0xb8, 0xd6, 0x53, 0x5d,
        0xcd, 0xa7,
    ],
    [
        0x17, 0xcf, 0x10, 0x61, 0xea, 0x40, 0x4e, 0x56, 0x7f, 0x1e, 0x09, 0x56, 0xdb, 0x93, 0xaa,
        0xed, 0x71, 0x94, 0x1d, 0xe5, 0x50, 0xce, 0x19, 0x19, 0xca, 0x0e, 0x55, 0x90, 0xfb, 0xa6,
        0xa6, 0xe1,
    ],
];

pub(super) fn colour(
    library: &MaterialLibrary,
    mesh: &Mesh,
    indices: &[u32],
    maps: PreviewImages<'_>,
) -> Option<[f32; 3]> {
    if !CAMERA_SURFACES.contains(&indexed_surface::fingerprint(mesh, indices)?) {
        return None;
    }
    let opaque = source(library, [16, 36], OPAQUE)?;
    let translucent = source(library, [17, 37], TRANSLUCENT)?;
    let (loader, mip) = match maps {
        PreviewImages::Directory(loader) => return directory_colour(loader, &opaque, &translucent),
        PreviewImages::Pixels(loader, mip) if mip <= LAST_LOCAL_MIP => (loader, mip),
        PreviewImages::Pixels(..) => return None,
    };
    let side = ATLAS_SIDE >> mip;
    let first = read_map(loader, &opaque, mip, side)?;
    let second = read_map(loader, &translucent, mip, side)?;
    let mut low = [1.0_f32; 2];
    let mut high = [0.0_f32; 2];
    for &index in indices {
        let &[u, v] = mesh.uvs.get(usize::try_from(index).ok()?)?;
        low = [low[0].min(u), low[1].min(v)];
        high = [high[0].max(u), high[1].max(v)];
    }
    common_colour(&first, &second, low, high)
}

const OPAQUE_DIGEST: [u8; 32] = [
    0xe2, 0x9f, 0xc5, 0xd3, 0xf2, 0x1e, 0xfb, 0x80, 0x11, 0x23, 0x59, 0x46, 0x36, 0xd3, 0xff, 0xa6,
    0x53, 0x1e, 0x22, 0x9e, 0x92, 0x02, 0x08, 0x22, 0x07, 0xcb, 0xa1, 0x14, 0x14, 0xb8, 0xac, 0x10,
];
const TRANSLUCENT_DIGEST: [u8; 32] = [
    0xb8, 0x1b, 0x43, 0x7c, 0x72, 0xf7, 0xc7, 0x55, 0xb9, 0x25, 0x44, 0x5c, 0x4b, 0x87, 0xda, 0xeb,
    0x1f, 0xd1, 0x6a, 0x4f, 0xd8, 0x3c, 0xf6, 0xa8, 0xf3, 0xb4, 0x62, 0xcb, 0x0e, 0x8e, 0xbe, 0x26,
];

fn directory_colour(
    loader: &dyn TextureLoader,
    opaque: &str,
    translucent: &str,
) -> Option<[f32; 3]> {
    // All six texels in the mip-2 filter footprint share this sRGB value on both maps.
    const CAMERA_RGB: [u8; 3] = [187, 13, 8];
    (loader.dds_directory_digest(opaque)? == OPAQUE_DIGEST
        && loader.dds_directory_digest(translucent)? == TRANSLUCENT_DIGEST)
        .then(|| CAMERA_RGB.map(crate::texture_pixels::linear))
}

fn source(library: &MaterialLibrary, slots: [u16; 2], expected: &str) -> Option<String> {
    let mut resolved = None;
    for slot in slots {
        let material = library.material(slot)?;
        let [map] = material.textures.as_slice() else {
            return None;
        };
        let path = texture_roles::canonical(&map.file)?;
        if material.hidden()
            || !material.shader.eq_ignore_ascii_case("Illum")
            || material.palette.is_some()
            || !material.layers.is_empty()
            || material.diffuse.map(f32::to_bits) != [1.0_f32.to_bits(); 3]
            || map.map != p4kx_model::DIFFUSE_SLOT
            || !map.attributes.iter().all(|(name, value)| {
                matches!(
                    (name.as_str(), value.as_str()),
                    ("TexType", "0") | ("Used", "1")
                )
            })
            || !map.children.is_empty()
            || !path.eq_ignore_ascii_case(expected)
        {
            return None;
        }
        resolved = Some(path);
    }
    resolved
}

fn read_map(loader: &dyn TextureLoader, path: &str, mip: u32, side: u32) -> Option<LoadedTexture> {
    if loader.dimensions(path, mip).ok()?? != (side, side) {
        return None;
    }
    let map = loader.load(path, mip).ok()?;
    (!map.is_fallback() && (map.image.width(), map.image.height()) == (side, side)).then_some(map)
}

// Compare the full bilinear footprint. The two sources disagree about coverage.
fn common_colour(
    first: &LoadedTexture,
    second: &LoadedTexture,
    low: [f32; 2],
    high: [f32; 2],
) -> Option<[f32; 3]> {
    let side = u16::try_from(first.image.width()).ok()?;
    let span = |min, max| {
        let (start, _, _) = layer_sampling::axis(min, 1.0, usize::from(side));
        let (end, next, fraction) = layer_sampling::axis(max, 1.0, usize::from(side));
        start..=if fraction > 0.0 { next } else { end }
    };
    let centre = |at: usize| Some((f32::from(u16::try_from(at).ok()?) + 0.5) / f32::from(side));
    let mut sum = [0.0_f32; 3];
    let mut count = 0_u16;
    for row in span(low[1], high[1]) {
        for column in span(low[0], high[0]) {
            let uv = [centre(column)?, centre(row)?];
            let colour = first.nearest_colour(uv)?;
            if colour.map(f32::to_bits) != second.nearest_colour(uv)?.map(f32::to_bits) {
                return None;
            }
            for (total, value) in sum.iter_mut().zip(colour) {
                *total += value;
            }
            count = count.checked_add(1)?;
        }
    }
    (count > 0).then(|| sum.map(|value| value / f32::from(count)))
}
