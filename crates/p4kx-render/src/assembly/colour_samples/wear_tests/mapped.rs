// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks sampled wear on two ranges of the same painted panel.

use std::sync::atomic::{AtomicBool, Ordering};

use p4kx_extraction::{LoadedTexture, RgbaImage, TextureLoadError, TextureLoader};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{ArchiveBuilder, TestModel, TestMtlMaterial};

use super::panel_archive;
use crate::assembly::colour_samples::{TestResult, build};

const BASE: &str = "objects/test/base_diff.dds";
const WEAR: &str = "objects/test/wear_diff.dds";
const FACE_VERTICES: usize = 4;

#[derive(Default)]
struct Tiles {
    base: AtomicBool,
    wear: AtomicBool,
}

impl TextureLoader for Tiles {
    fn dimensions(&self, _: &str, _: u32) -> Result<Option<(u32, u32)>, TextureLoadError> {
        Ok(Some((1, 1)))
    }

    fn load(&self, path: &str, _: u32) -> Result<LoadedTexture, TextureLoadError> {
        let (seen, pixel) = match path {
            BASE => (&self.base, [255, 0, 0, 255]),
            WEAR => (&self.wear, [0, 0, 255, 255]),
            _ => return Err(TextureLoadError::NotFound),
        };
        assert!(
            !seen.swap(true, Ordering::Relaxed),
            "repeated read of {path}"
        );
        let image = RgbaImage::new(1, 1, pixel.to_vec())
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(LoadedTexture::new(image, false))
    }
}

fn panels(model: TestModel) -> ArchiveBuilder {
    let panel = TestMtlMaterial::new("panel")
        .shader("HardSurface")
        .string_gen_mask("%VERTCOLORS%WEAR_LAYER")
        .public_param("WearBlendBase", "0.5")
        .layer_with(&[("Name", "Primary"), ("Path", "layers/base.mtl")])
        .layer_with(&[("Name", "Wear"), ("Path", "layers/trim.mtl")]);
    let tile = |name, path| {
        TestMtlMaterial::new(name)
            .shader("Layer")
            .diffuse([1.0; 3])
            .specular([0.04; 3])
            .texture("TexSlot1", path)
    };
    let mut colours = vec![[85, 255, 0, 64]; model.vertices().len()];
    for pixel in colours.iter_mut().take(FACE_VERTICES) {
        *pixel = [255, 0, 255, 0];
    }
    panel_archive(
        model.with_colours(colours),
        panel,
        &tile("base", BASE),
        &tile("trim", WEAR),
    )
}

fn check_wear(colour: [f32; 4], wear: f32) {
    let expected = [1.0 - wear, 0.0, wear, 1.0];
    for (actual, target) in colour.into_iter().zip(expected) {
        assert!(
            (actual - target).abs() < 0.005,
            "{colour:?} vs {expected:?}"
        );
    }
}

#[test]
fn shared_paint_samples_vertex_red_only_for_intact_ranges() -> TestResult {
    let repaired = TestModel::cube().with_uv(2 * FACE_VERTICES, [f32::NAN, 0.0]);
    for (model, side_wear) in [(TestModel::cube(), 1.0 / 3.0), (repaired, 0.5)] {
        let scene = build(&panels(model), ModelMaterials::Colours, &Tiles::default())?;
        let [caps, sides, ..] = scene.items.as_slice() else {
            return Err("missing panel ranges".into());
        };
        assert_eq!(caps.library_slot, sides.library_slot, "shared paint slot");
        // The caps average red 170, the sides 85. WearBlendBase halves the inverse red.
        check_wear(caps.colour, 1.0 / 6.0);
        check_wear(sides.colour, side_wear);
        assert!(scene.vertex_tints.is_none(), "wear is a layer share");
        assert_eq!(scene.texture_count(), 0, "flat colours stay on the CPU");
    }
    Ok(())
}

#[test]
fn textured_paint_shares_the_baked_tile_across_ranges() -> TestResult {
    let archive = panels(TestModel::cube());
    let scene = build(&archive, ModelMaterials::Textures, &Tiles::default())?;
    let [caps, sides, ..] = scene.items.as_slice() else {
        return Err("missing panel ranges".into());
    };
    assert_eq!(scene.texture_count(), 1, "one blended image");
    for panel in [caps, sides] {
        assert_eq!(panel.colour, [1.0; 4], "untinted layered image");
        let group = scene
            .groups
            .get(panel.group as usize)
            .ok_or("panel group")?;
        assert_eq!(group.texture, Some(0), "shared panel texture");
    }
    assert!(scene.vertex_tints.is_none(), "wear is a layer share");
    Ok(())
}
