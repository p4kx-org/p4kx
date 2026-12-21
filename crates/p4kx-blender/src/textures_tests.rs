// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use p4kx_gltf::{LoadedTexture, TextureLoadError, TextureLoader};
use p4kx_texture::{DdsPngEncoding, DdsTransfer, RgbaImage};

use super::{Outcome, Wanted};
use crate::texture_encoding::TextureMode;
use crate::{AlphaMeaning, ColourSpace, PackageWriteContext, TextureUse};

struct One(LoadedTexture);

impl TextureLoader for One {
    fn load(&self, _path: &str, _mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        Ok(self.0.clone())
    }
}

fn wanted(path: &str, role: TextureUse, gloss: bool) -> Wanted {
    Wanted {
        path: path.to_owned(),
        file: path.to_owned(),
        material: "m".to_owned(),
        mode: TextureMode::of(role, gloss),
    }
}

fn written(
    role: TextureUse,
    gloss: bool,
    has_alpha: bool,
) -> Result<(Outcome, Vec<u8>), Box<dyn Error>> {
    let image = RgbaImage::new(2, 1, vec![10, 20, 30, 40, 250, 255, 0, 255])?;
    let dir = tempfile::tempdir()?;
    let never = || false;
    let observed = AtomicBool::new(false);
    let written = super::write_all(
        &[wanted("a/b.dds", role, gloss)],
        super::Requests::default(),
        &One(LoadedTexture::new(image, has_alpha)),
        0,
        dir.path(),
        &PackageWriteContext::standalone(&never, &observed),
    )?;
    let decoder = png::Decoder::new(std::io::Cursor::new(std::fs::read(
        dir.path().join("t0001.png"),
    )?));
    let mut reader = decoder.read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("size")?];
    reader.next_frame(&mut pixels)?;
    Ok((
        written.outcomes.into_iter().next().ok_or("outcome")?,
        pixels,
    ))
}

#[derive(Default)]
struct TileSource {
    reads: AtomicUsize,
}

impl TextureLoader for TileSource {
    fn load(&self, path: &str, _mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        let (red, transfer) = match path {
            "Paint.dds" => (42, DdsTransfer::Linear),
            "paint.dds" => (99, DdsTransfer::Srgb),
            "metal.dds" => (77, DdsTransfer::Srgb),
            "normal.dds" | "detail.dds" => (11, DdsTransfer::Unknown),
            "grey.dds" | "alloy.dds" => (128, DdsTransfer::Unknown),
            _ => return Err(TextureLoadError::NotFound),
        };
        let image = RgbaImage::new(1, 1, vec![red, 20, 30, 40])
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(LoadedTexture::new(image, path == "Paint.dds")
            .with_dds_transfer(transfer, DdsPngEncoding::preserve_colour(transfer)))
    }
}

#[test]
fn viewport_tiles_prefer_colour_over_data_without_extra_reads() -> Result<(), Box<dyn Error>> {
    let source = TileSource::default();
    let requests = [
        wanted("paint.dds", TextureUse::Mask, false),
        wanted("grey.dds", TextureUse::Diffuse, false),
        wanted("alloy.dds", TextureUse::Specular, false),
        wanted("metal.dds", TextureUse::Specular, false),
        wanted("normal.dds", TextureUse::Normal, false),
        wanted("detail.dds", TextureUse::Detail, false),
        wanted("absent.dds", TextureUse::Diffuse, false),
        wanted("Paint.dds", TextureUse::Diffuse, false),
    ];
    let dir = tempfile::tempdir()?;
    let observed = AtomicBool::new(false);
    let written = super::write_all(
        &requests,
        super::Requests::default(),
        &source,
        0,
        dir.path(),
        &PackageWriteContext::standalone(&|| false, &observed),
    )?;
    assert_eq!(source.reads.load(Ordering::Relaxed), requests.len());
    let tiles = written.viewport_tiles;
    let paint = tiles.load("paint.dds", 0)?;
    assert_eq!(paint.image.pixels(), [42, 20, 30, 40]);
    assert!(
        paint.has_alpha,
        "the colour rendition supplies the alpha channel"
    );
    assert_eq!(paint.decoded_transfer(), DdsTransfer::Linear);
    let metal = tiles.load("metal.dds", 0)?;
    assert_eq!(metal.decoded_transfer(), DdsTransfer::Srgb);
    let detail = tiles.load("detail.dds", 0)?;
    assert_eq!(detail.decoded_transfer(), DdsTransfer::Linear);
    let grey = tiles
        .load("grey.dds", 0)?
        .mean_colour()
        .ok_or("no diffuse")?;
    let alloy = tiles
        .load("alloy.dds", 0)?
        .mean_colour()
        .ok_or("no specular")?;
    assert!(
        (grey[0] - 0.215_860_5).abs() < 1e-6,
        "untagged diffuse uses sRGB"
    );
    assert!(
        (alloy[0] - 128.0 / 255.0).abs() < 1e-6,
        "untagged specular uses data channels"
    );
    assert!(!detail.has_alpha, "no invented alpha for a data map");
    for path in ["normal.dds", "absent.dds"] {
        assert!(
            matches!(tiles.load(path, 0), Err(TextureLoadError::NotFound)),
            "unexpected tile for {path}"
        );
    }
    Ok(())
}

#[test]
fn a_normal_map_has_its_green_flipped_and_keeps_the_smoothness_in_alpha()
-> Result<(), Box<dyn Error>> {
    let (outcome, pixels) = written(TextureUse::Normal, true, true)?;

    assert_eq!(pixels, [10, 235, 30, 40, 250, 0, 0, 255]);
    assert!(matches!(
        outcome,
        Outcome::Written {
            colour_space: ColourSpace::Linear,
            alpha: AlphaMeaning::Smoothness,
            ..
        }
    ));
    Ok(())
}

#[test]
fn a_diffuse_map_is_srgb_and_untouched_and_alpha_follows_the_loader() -> Result<(), Box<dyn Error>>
{
    let (opaque, pixels) = written(TextureUse::Diffuse, false, false)?;
    let (translucent, _) = written(TextureUse::Diffuse, false, true)?;

    assert_eq!(pixels, [10, 20, 30, 40, 250, 255, 0, 255]);
    assert!(matches!(
        opaque,
        Outcome::Written {
            colour_space: ColourSpace::Srgb,
            alpha: AlphaMeaning::None,
            ..
        }
    ));
    assert!(matches!(
        translucent,
        Outcome::Written {
            alpha: AlphaMeaning::Opacity,
            ..
        }
    ));
    Ok(())
}
