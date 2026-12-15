// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks opacity from a single masked layer in the viewer and embedded image.

use p4kx_gltf::{layered_base_key, layered_base_texture};
use p4kx_testkit::TestMtlMaterial;
use p4kx_texture::DdsAlphaAssociation;

use super::{DIFFUSE, FLAG, NAME, cube_materials, files, parent};
use crate::layer_textures::{base_of, export, image, status};
use crate::scene_support::TestResult;
use crate::textures::support::Stub;

const COVERAGE: [u8; 4] = [169, 205, 231, 255];

fn check(hull: TestMtlMaterial, opacity: bool, expected: [u8; 4]) -> TestResult {
    let source = image(COVERAGE.map(|a| [99, 150, 210, a]))?
        .with_dds_alpha(DdsAlphaAssociation::Straight, opacity);
    let loader = Stub::default().sized().with(DIFFUSE, &source);
    let (glb, _) = export(
        &cube_materials(hull.clone()),
        files("Layer", "", ""),
        &loader,
    )?;
    let base = base_of(&glb, NAME)?;
    let resolved = status(&[hull], files("Layer", "", ""));
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("material")?;
    let preview = layered_base_texture(material, &loader, 0).ok_or("preview")?;
    for (i, alpha) in expected.into_iter().enumerate() {
        let x = u32::try_from(i % 2)?;
        let y = u32::try_from(i / 2)?;
        assert_eq!(base.pixel(x, y).ok_or("pixel")?[3], alpha, "embedded PNG");
        assert_eq!(
            preview.image.pixels().get(4 * i + 3),
            Some(&alpha),
            "preview alpha at ({x}, {y})"
        );
    }
    assert_eq!(
        preview.has_alpha,
        expected != [255; 4],
        "preview opacity flag"
    );
    Ok(())
}

#[test]
fn masked_primary_uses_only_declared_opacity_and_its_own_uv_scale() -> TestResult {
    let hull = parent("HardSurface", FLAG);
    check(hull.clone(), true, [255; 4])?;
    check(hull.clone().alpha_test(1.0), true, COVERAGE)?;
    let masked = hull.alpha_test(0.9);
    check(masked.clone(), true, COVERAGE)?;
    check(masked, false, [255; 4])?;
    let tiled = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .alpha_test(0.26)
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/primary.mtl"),
            ("UVTiling", "2"),
        ]);
    check(tiled, true, [215; 4])
}

#[test]
fn other_coverage_sources_do_not_borrow_primary_alpha() -> TestResult {
    let hull = parent("HardSurface", FLAG).alpha_test(0.9);
    for other in [
        hull.clone().texture("TexSlot12", "objects/own_blend.tif"),
        hull.clone().texture("TexSlot8", "objects/own_mask.tif"),
        hull.clone().texture("TexSlot1", "objects/own_diff.tif"),
        hull.clone()
            .layer_with(&[("Name", "Wear"), ("Path", "layers/secondary.mtl")]),
        hull.string_gen_mask("%STENCIL_MAP"),
        parent("Illum", FLAG).alpha_test(0.9),
    ] {
        let resolved = status(&[other], files("Layer", "", ""));
        let material = resolved
            .library()
            .and_then(|lib| lib.materials.first())
            .ok_or("material")?;
        assert!(!p4kx_gltf::uses_layer_cutout(material));
    }
    Ok(())
}

#[test]
fn masked_and_opaque_bakes_do_not_share_the_preview_cache() -> TestResult {
    let hull = parent("HardSurface", FLAG);
    let resolved = status(
        &[hull.clone(), hull.alpha_test(0.9)],
        files("Layer", "", ""),
    );
    let library = resolved.library().ok_or("materials")?;
    let [plain, masked] = library.materials.as_slice() else {
        return Err("expected two materials".into());
    };
    assert_ne!(layered_base_key(plain), layered_base_key(masked));
    Ok(())
}
