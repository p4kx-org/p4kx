// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_texture::RgbaImage;

use super::common_colour;
use crate::LoadedTexture;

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
