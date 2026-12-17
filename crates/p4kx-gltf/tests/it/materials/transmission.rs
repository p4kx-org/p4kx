// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart};
use p4kx_model::{TintEntry, TintPalette, Transform};
use p4kx_testkit::gltf::material::AlphaMode;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{TWO_SIDED, TestResult};
use crate::scene_support;
use crate::textures::support::Stub;

const TRANSMISSION: &str = "KHR_materials_transmission";

fn thin_glass(name: &str, gloss: &str) -> TestMtlMaterial {
    super::matte(name)
        .shader("GlassPBR")
        .surface_type("glass_thin")
        .string_gen_mask("%DIRT%REFRACTION%THIN_FILM")
        .public_param("RefractionGloss", gloss)
}

#[test]
fn clear_panes_transmit_light_and_keep_their_blended_fallback() -> TestResult {
    let exterior = thin_glass("outer", "1");
    let interior = thin_glass("inner", "1")
        .string_gen_mask(
            "%SCREENSPACE_LIGHTING%REFRACTION%PER_VERTEX_CURVATURE%SECOND_UVS%SURFACE_WATER_RTT",
        )
        .texture("TexSlot6", "glass_canopy_wear.tif")
        .opacity(0.2);
    let file = TestMtl::multi(&[super::matte("unused"), exterior, interior]).cryxml();
    let (glb, _) = super::export(Some(file))?;
    let root = glb.document.as_json();
    assert_eq!(root.extensions_used, [TRANSMISSION]);
    assert!(
        !root
            .extensions_required
            .iter()
            .any(|name| name == TRANSMISSION)
    );
    for (name, alpha) in [("outer", 0.3), ("inner", 0.2)] {
        let index = super::material_of(&glb, name)?;
        let pane = &root.materials[index];
        let transmission = pane
            .extensions
            .as_ref()
            .and_then(|extensions| extensions.transmission.as_ref())
            .ok_or("missing transmission")?;
        assert!(super::close(&[transmission.transmission_factor.0], &[1.0]));
        assert!(transmission.transmission_texture.is_none());
        let material = glb.document.materials().nth(index).ok_or("missing pane")?;
        assert_eq!(material.alpha_mode(), AlphaMode::Blend);
        assert!(super::close(
            &material.pbr_metallic_roughness().base_color_factor(),
            &[0.2, 0.4, 0.6, alpha]
        ));
    }
    Ok(())
}

#[test]
fn palette_pane_transmits_its_full_tint_without_partial_coverage() -> TestResult {
    let model = scene_support::read_cube()?;
    let pane = |name| {
        thin_glass(name, "1")
            .string_gen_mask("%THIN_FILM%REFRACTION%USE_TINT_PALETTE")
            .public_param("GlassTintStrength", "1")
    };
    let status = scene_support::library(&[
        super::matte("unused"),
        pane("canopy"),
        pane("faded").opacity(0.2),
    ]);
    let tint = [0.03, 0.04, 0.08];
    let palette = TintPalette::new("dark", [TintEntry::default(); 3], tint);
    let part = ScenePart::new(&model, &status).with_palette(&palette);
    let mut scene = Scene::new();
    scene.push(SceneNode::new("roof", None, Transform::IDENTITY).with_part(part))?;
    let (glb, _) = scene_support::write(&scene, &GlbOptions::default(), &Stub::default())?;
    for (name, mode, alpha) in [
        ("canopy", AlphaMode::Opaque, 1.0),
        ("faded", AlphaMode::Blend, 0.2),
    ] {
        let index = super::material_of(&glb, name)?;
        let material = glb.document.materials().nth(index).ok_or("missing pane")?;
        assert_eq!(material.alpha_mode(), mode);
        assert!(super::close(
            &material.pbr_metallic_roughness().base_color_factor(),
            &[tint[0], tint[1], tint[2], alpha]
        ));
        let transmission = glb.document.as_json().materials[index]
            .extensions
            .as_ref()
            .and_then(|ext| ext.transmission.as_ref())
            .ok_or("transmission")?;
        assert!(super::close(&[transmission.transmission_factor.0], &[1.0]));
    }
    Ok(())
}

#[test]
fn transmission_excludes_frosted_masked_and_luminous_surfaces() -> TestResult {
    let pane = || thin_glass("candidate", "1");
    for candidate in [
        pane().shader("DisplayScreen"),
        pane().flags(TWO_SIDED),
        pane().layer("film", "0"),
        super::matte("missing gloss")
            .shader("GlassPBR")
            .surface_type("glass_thin")
            .string_gen_mask("%REFRACTION"),
        pane().surface_type("glass_dense"),
        pane().string_gen_mask("%NO_REFRACTION"),
        pane().string_gen_mask("%SCREENSPACE_LIGHTING"),
        pane().string_gen_mask("%SCREENSPACE_LIGHTING%REFRACTION%BLEND_MASK"),
        pane().string_gen_mask("%REFRACTION%PER_VERTEX_TINT"),
        pane().string_gen_mask("%REFRACTION%BLEND_MASK"),
        pane().string_gen_mask("%REFRACTION%MONITOREFFECTS_VIDEO"),
        thin_glass("frosted", "0.8"),
        pane().texture("TexSlot1", "panel_diff.dds"),
        pane().alpha_test(0.45),
        pane().emissive([1.0; 3]).glow(1.0),
    ] {
        let file =
            TestMtl::multi(&[thin_glass("unused", "1"), candidate, super::matte("hull")]).cryxml();
        let (glb, _) = super::export(Some(file))?;
        let root = glb.document.as_json();
        assert!(!root.extensions_used.iter().any(|name| name == TRANSMISSION));
        assert!(root.materials.iter().all(|material| {
            material
                .extensions
                .as_ref()
                .is_none_or(|extensions| extensions.transmission.is_none())
        }));
    }
    Ok(())
}
