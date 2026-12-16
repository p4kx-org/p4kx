// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Tests opaque primary paint and mapped trim on primitives sharing a slot.

use super::{
    DIFFUSE, DIFFUSE_PIXEL, PAINT_NORMAL, REFLECTED_PIXEL, SPECULAR, painted_panel, plate,
    split_wear,
};
use crate::layer_textures::uniform;
use crate::scene_support::{TestResult, write};
use crate::textures::support::{self, Stub, textured};
use p4kx_testkit::TestModel;
use p4kx_testkit::gltf::Semantic;

#[test]
fn full_red_keeps_the_primary_paint_when_trim_images_load() -> TestResult {
    let model = split_wear()?;
    let panel = painted_panel();
    let scene = plate(&model, &panel)?;
    let loader = Stub::default()
        .sized()
        .with(PAINT_NORMAL, &uniform([128, 128, 255, 170])?)
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(SPECULAR, &uniform(REFLECTED_PIXEL)?);
    let (glb, _) = write(&scene, &textured(), &loader)?;
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    let caps = primitives.next().ok_or("missing caps")?;
    let sides = primitives.next().ok_or("missing sides")?;
    let material = caps.material();
    let paint = material.pbr_metallic_roughness();
    assert!(caps.get(&Semantic::TexCoords(0)).is_some());
    assert!(paint.base_color_texture().is_none(), "trim has zero weight");
    assert_eq!(
        paint.base_color_factor().map(f32::to_bits),
        [0.25_f32, 0.5, 0.75, 1.0].map(f32::to_bits)
    );
    assert!(paint.metallic_factor() < f32::EPSILON);
    assert!(material.normal_texture().is_some());
    let roughness = support::packed_image(&glb, &material)?;
    assert_eq!(roughness.pixel(0, 0), Some([255, 119, 255, 255]));
    assert_ne!(material.index(), sides.material().index());
    assert!(
        sides
            .material()
            .pbr_metallic_roughness()
            .base_color_texture()
            .is_some()
    );
    Ok(())
}

#[test]
fn only_primary_alpha_controls_the_intact_finish() -> TestResult {
    let panel = painted_panel();
    let model = split_wear()?;
    let scene = plate(&model, &panel)?;
    let normal = uniform([128, 128, 255, 170])?;
    let no_gloss = support::texture([128, 128, 255, 255], false)?;
    let basic = || Stub::default().sized().with(PAINT_NORMAL, &normal);
    for (loader, mapped_finish) in [
        (Stub::default().sized().with(PAINT_NORMAL, &no_gloss), false),
        (basic().with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?), true),
        (basic().sized_as(SPECULAR, (16_384, 16_384)), true),
    ] {
        let (glb, _) = write(&scene, &textured(), &loader)?;
        let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
        let caps = primitives.next().ok_or("missing caps")?.material();
        let sides = primitives.next().ok_or("missing sides")?.material();
        assert_ne!(caps.index(), sides.index());
        let paint = caps.pbr_metallic_roughness();
        assert!(paint.base_color_texture().is_none());
        if mapped_finish {
            let image = support::packed_image(&glb, &caps)?;
            assert_eq!(image.pixel(0, 0), Some([255, 119, 255, 255]));
        } else {
            assert!(paint.metallic_roughness_texture().is_none());
            assert!((paint.roughness_factor() - 0.6).abs() < 1e-6);
        }
        assert!(
            sides
                .pbr_metallic_roughness()
                .metallic_roughness_texture()
                .is_none()
        );
    }
    Ok(())
}

#[test]
fn fully_intact_slot_skips_all_trim_images() -> TestResult {
    let model = super::with_side_red(crate::scene_support::read_cube()?, u8::MAX)?;
    let panel = super::panels([1.0; 3]);
    let scene = plate(&model, &panel)?;
    let loader = Stub::default()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(SPECULAR, &uniform(REFLECTED_PIXEL)?);
    let (glb, summary) = write(&scene, &textured(), &loader)?;
    assert_eq!(loader.calls(), []);
    assert_eq!(summary.texture_fallbacks, []);
    assert_eq!(glb.document.images().count(), 0);
    assert_eq!(glb.document.materials().count(), 1);
    Ok(())
}

#[test]
fn intact_primitives_share_paint_but_only_valid_uvs_sample_the_finish() -> TestResult {
    let cube = TestModel::cube().with_uv(0, [f32::NAN, 0.0]);
    let model = super::with_side_red(crate::rig::piece_model(&cube)?, u8::MAX)?;
    let panel = painted_panel();
    let scene = plate(&model, &panel)?;
    let loader = Stub::default()
        .sized()
        .with(PAINT_NORMAL, &uniform([128, 128, 255, 170])?);
    let (glb, summary) = write(&scene, &textured(), &loader)?;
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    let caps = primitives.next().ok_or("missing caps")?;
    super::assert_unmapped_caps(&caps);
    let sides = primitives.next().ok_or("missing sides")?.material();
    assert_ne!(caps.material().index(), sides.index());
    assert!(sides.normal_texture().is_some());
    let finish = support::packed_image(&glb, &sides)?;
    assert_eq!(finish.pixel(0, 0), Some([255, 119, 255, 255]));
    assert_eq!(summary.texture_fallbacks, []);
    Ok(())
}
