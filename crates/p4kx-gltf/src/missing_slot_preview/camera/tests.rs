// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_texture::RgbaImage;

use super::{
    OPAQUE, OPAQUE_DIGEST, TRANSLUCENT, TRANSLUCENT_DIGEST, common_colour, directory_colour,
};
use crate::{LoadedTexture, TextureLoadError, TextureLoader};

struct Directory {
    opaque: Option<[u8; 32]>,
    translucent: Option<[u8; 32]>,
}

impl TextureLoader for Directory {
    fn load(&self, _: &str, _: u32) -> Result<LoadedTexture, TextureLoadError> {
        panic!("plain colour previews must not open images")
    }

    fn dds_directory_digest(&self, path: &str) -> Option<[u8; 32]> {
        match path {
            OPAQUE => self.opaque,
            TRANSLUCENT => self.translucent,
            _ => None,
        }
    }
}

#[test]
fn plain_colour_needs_both_exact_directory_identities() {
    let preview = |opaque, translucent| {
        directory_colour(
            &Directory {
                opaque,
                translucent,
            },
            OPAQUE,
            TRANSLUCENT,
        )
    };
    let opaque = Some(OPAQUE_DIGEST);
    let translucent = Some(TRANSLUCENT_DIGEST);
    assert_eq!(
        preview(opaque, translucent),
        Some([187, 13, 8].map(crate::texture_pixels::linear))
    );
    for other in [None, Some([0; 32])] {
        assert_eq!(preview(opaque, other), None);
        assert_eq!(preview(other, translucent), None);
    }
    assert_eq!(preview(translucent, opaque), None);
}

fn tile(alpha: u8, corner: u8) -> LoadedTexture {
    let pixel = [80, 30, 20, alpha];
    let pixels = [pixel, pixel, pixel, [corner, 30, 20, alpha]].concat();
    LoadedTexture::new(RgbaImage::new(2, 2, pixels).expect("2×2 RGBA"), true)
}

#[test]
fn the_footprint_must_match_in_rgb_including_its_filter_margin() {
    let first = tile(255, 80);
    let sample = |other: &LoadedTexture| common_colour(&first, other, [0.25; 2], [0.44; 2]);
    assert_eq!(sample(&tile(110, 80)), first.nearest_colour([0.25; 2]));
    assert_eq!(sample(&tile(110, 81)), None);
}
