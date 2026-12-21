// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::TextureRole;
use p4kx_testkit::TestMtlMaterial;

use super::{DIFFUSE, DIFFUSE_PIXEL, NAME, cube_materials, parent};
use crate::layer_textures::{export, uniform};
use crate::scene_support::TestResult;
use crate::textures::support::{Stub, image_of, material, near};

fn surface() -> TestMtlMaterial {
    parent("HardSurface", "%VERTCOLORS%MACRO_EMISSIVE_MAP")
        .emissive([1.0, 0.5, 0.0])
        .glow(0.25)
        .texture_with_mod("TexSlot14", DIFFUSE, &[("TileU", "3"), ("OffsetV", "-0.5")])
}

#[test]
fn macro_emission_uses_an_independent_scaled_image() -> TestResult {
    let source = surface().public_param("EmissiveTiling", "2");
    let stub = Stub::default()
        .sized()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?);
    let (glb, _) = export(&cube_materials(source), Vec::new(), &stub)?;
    let panel = material(&glb, NAME)?;
    assert_eq!(panel.emissive_factor(), [0.25, 0.125, 0.0]);
    let map = image_of(&glb, panel.emissive_texture().map(|info| info.texture()))?;
    assert!(near(map.pixel(0, 0), DIFFUSE_PIXEL));
    let root = glb.document.as_json();
    let json = serde_json::to_value(root)?;
    let transform = json
        .pointer(&format!(
            "/materials/{}/emissiveTexture/extensions/KHR_texture_transform",
            panel.index().ok_or("material index")?
        ))
        .ok_or("emission texture transform")?;
    assert_eq!(transform.get("scale"), Some(&serde_json::json!([6.0, 2.0])));
    assert_eq!(
        transform.get("offset"),
        Some(&serde_json::json!([0.0, -0.5]))
    );
    assert_eq!(
        transform
            .get("texCoord")
            .and_then(serde_json::Value::as_u64),
        Some(0)
    );
    assert!(
        root.extensions_used
            .iter()
            .any(|name| name == "KHR_texture_transform")
    );
    Ok(())
}

#[test]
fn missing_macro_emission_does_not_light_the_whole_surface() -> TestResult {
    let (glb, summary) = export(&cube_materials(surface()), Vec::new(), &Stub::default())?;
    let panel = material(&glb, NAME)?;
    assert!(panel.emissive_texture().is_none());
    assert_eq!(panel.emissive_factor(), [0.0; 3]);
    assert!(
        summary
            .texture_fallbacks
            .iter()
            .any(|entry| entry.role == TextureRole::Emissive)
    );
    Ok(())
}

#[test]
fn runtime_mirror_is_unlit_without_an_archive_request() -> TestResult {
    let source = parent("HardSurface", "%MACRO_EMISSIVE_MAP")
        .emissive([1.0; 3])
        .glow(1.0)
        .texture("TexSlot14", "$RenderToTexture");
    let loader = Stub::default();
    let (glb, summary) = export(&cube_materials(source), Vec::new(), &loader)?;
    let panel = material(&glb, NAME)?;
    assert!(panel.emissive_texture().is_none());
    assert_eq!(panel.emissive_factor(), [0.0; 3]);
    assert_eq!(summary.texture_fallbacks, []);
    assert_eq!(loader.calls(), []);
    Ok(())
}

#[test]
fn a_slot_without_the_macro_flag_preserves_constant_emission() -> TestResult {
    let source = surface().string_gen_mask("%VERTCOLORS");
    let (glb, _) = export(&cube_materials(source), Vec::new(), &Stub::default())?;
    let panel = material(&glb, NAME)?;
    assert!(panel.emissive_texture().is_none());
    assert_eq!(panel.emissive_factor(), [0.25, 0.125, 0.0]);
    Ok(())
}
