// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::collections::HashMap;

use p4kx_texture::{DdsPngEncoding, DdsTransfer, RgbaImage, TextureError};

use crate::texture_loader::{LoadedTexture, TextureLoadError, TextureLoader};

const TILE_SIDE: u32 = 128;
const RGBA: usize = 4;
const MAX_TILES: usize = 1024;

/// A bounded sample of a decoded package image in the consumer's RGB transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewportTile {
    image: RgbaImage,
    has_alpha: bool,
    transfer: DdsTransfer,
}

impl ViewportTile {
    /// Samples a stratified grid of straight RGBA pixels, retaining small images at full size.
    ///
    /// # Errors
    /// Returns an error if the sampled pixel count differs from the tile dimensions.
    pub fn from_image(
        image: &RgbaImage,
        has_alpha: bool,
        transfer: DdsTransfer,
    ) -> Result<Self, TextureError> {
        let width = image.width().min(TILE_SIDE);
        let height = image.height().min(TILE_SIDE);
        if (width, height) == (image.width(), image.height()) {
            return Ok(Self {
                image: image.clone(),
                has_alpha,
                transfer,
            });
        }
        let source = image.pixels().as_chunks::<RGBA>().0;
        let mut pixels = Vec::with_capacity(width as usize * height as usize * RGBA);
        for y in 0..height {
            for x in 0..width {
                // Mix both cell indices so a stripe reversal cannot select one colour per row.
                let horizontal = offset(x ^ y ^ (y >> 1));
                let vertical = offset(y ^ (x >> 1));
                let row = coordinate(y, vertical, image.height()) * image.width() as usize;
                let col = coordinate(x, horizontal, image.width());
                if let Some(pixel) = source.get(row + col) {
                    pixels.extend_from_slice(pixel);
                }
            }
        }
        Ok(Self {
            image: RgbaImage::new(width, height, pixels)?,
            has_alpha,
            transfer,
        })
    }

    fn texture(&self) -> LoadedTexture {
        LoadedTexture::new(self.image.clone(), self.has_alpha).with_dds_transfer(
            self.transfer,
            DdsPngEncoding::preserve_colour(self.transfer),
        )
    }
}

const fn offset(index: u32) -> u32 {
    index.reverse_bits() >> (u32::BITS - TILE_SIDE.ilog2())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a sampled coordinate fits in the addressable source image"
)]
fn coordinate(cell: u32, offset: u32, size: u32) -> usize {
    if size <= TILE_SIDE {
        return cell as usize;
    }
    let position = (cell * TILE_SIDE + offset) * 2 + 1;
    (u64::from(position) * u64::from(size) / u64::from(2 * TILE_SIDE * TILE_SIDE)) as usize
}

/// Image samples shared by the indexed meshes of a package, limited to 64 MiB of pixels.
#[derive(Debug, Default)]
pub struct ViewportTiles {
    tiles: HashMap<String, ViewportTile>,
}

impl ViewportTiles {
    /// Returns whether another distinct image fits in the sample budget.
    #[must_use]
    pub fn accepts(&self, path: &str) -> bool {
        self.tiles.len() < MAX_TILES && !self.contains(path)
    }

    /// Retains the first sample of a canonical DDS path while the budget permits.
    pub fn insert(&mut self, path: &str, tile: ViewportTile) {
        if self.tiles.len() < MAX_TILES && tile.image.width() > 0 && tile.image.height() > 0 {
            self.tiles.entry(key(path).into_owned()).or_insert(tile);
        }
    }

    pub(crate) fn contains(&self, path: &str) -> bool {
        self.tile(path).is_ok()
    }

    fn tile(&self, path: &str) -> Result<&ViewportTile, TextureLoadError> {
        self.tiles
            .get(key(path).as_ref())
            .ok_or(TextureLoadError::NotFound)
    }
}

fn key(path: &str) -> Cow<'_, str> {
    if path.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Owned(path.to_ascii_lowercase())
    } else {
        Cow::Borrowed(path)
    }
}

impl TextureLoader for ViewportTiles {
    fn dimensions(&self, path: &str, _mip: u32) -> Result<Option<(u32, u32)>, TextureLoadError> {
        let image = &self.tile(path)?.image;
        Ok(Some((image.width(), image.height())))
    }

    fn load(&self, path: &str, _mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        Ok(self.tile(path)?.texture())
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;

    use super::{MAX_TILES, TILE_SIDE, ViewportTile, ViewportTiles};
    use crate::texture_loader::{TextureLoadError, TextureLoader};
    use p4kx_texture::{DdsTransfer, RgbaImage};

    #[test]
    fn repeating_patterns_keep_both_colours_in_the_bounded_sample() -> Result<(), Box<dyn Error>> {
        let side = TILE_SIDE * 2;
        let pixels = (0..side * side)
            .flat_map(|i| {
                let x = i % side;
                let y = i / side;
                [x, y, x + y, 1].map(|n| if n.is_multiple_of(2) { 0 } else { 255 })
            })
            .collect();
        let image = RgbaImage::new(side, side, pixels)?;
        let tile = ViewportTile::from_image(&image, false, DdsTransfer::Linear)?;
        let mut tiles = ViewportTiles::default();
        tiles.insert("hull.dds", tile);
        assert_eq!(
            tiles.dimensions("Hull.dds", 0)?,
            Some((TILE_SIDE, TILE_SIDE))
        );
        assert_eq!(tiles.load("hull.dds", 0)?.mean_colour(), Some([0.5; 3]));
        Ok(())
    }

    #[test]
    fn stripes_that_switch_phase_halfway_keep_their_mean() -> Result<(), Box<dyn Error>> {
        let side = TILE_SIDE * 2;
        let pixels = (0..side * side)
            .flat_map(|i| {
                let x = i % side;
                let y = i / side;
                let vertical = x.is_multiple_of(2) == (y < TILE_SIDE);
                let horizontal = y.is_multiple_of(2) == (x < TILE_SIDE);
                [vertical, horizontal, vertical == horizontal, true]
                    .map(|v| if v { 255 } else { 0 })
            })
            .collect();
        let image = RgbaImage::new(side, side, pixels)?;
        let tile = ViewportTile::from_image(&image, false, DdsTransfer::Linear)?;
        assert_eq!(tile.texture().mean_colour(), Some([0.5; 3]));
        Ok(())
    }

    #[test]
    fn exhausted_budget_keeps_first_tile_and_reports_others_missing() -> Result<(), Box<dyn Error>>
    {
        let image = RgbaImage::new(1, 1, vec![1, 2, 3, 4])?;
        let tile = ViewportTile::from_image(&image, true, DdsTransfer::Srgb)?;
        let mut tiles = ViewportTiles::default();
        for index in 0..MAX_TILES {
            let path = format!("{index}.dds");
            assert!(tiles.accepts(&path));
            tiles.insert(&path, tile.clone());
        }
        assert!(!tiles.accepts("extra.dds"));
        tiles.insert("extra.dds", tile);
        assert!(matches!(
            tiles.dimensions("extra.dds", 0),
            Err(TextureLoadError::NotFound)
        ));
        assert_eq!(tiles.load("0.dds", 0)?.image, image);
        Ok(())
    }
}
