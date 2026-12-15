// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks opacity from masked primary layers in the viewer and embedded image.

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
    let ao = image([[130, 130, 130, 255]; 4])?.with_dds_alpha(DdsAlphaAssociation::Opaque, false);
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &source)
        .with(MACRO_AO, &ao);
    check_loader(hull, &loader, expected)
}

fn check_loader(hull: TestMtlMaterial, loader: &Stub, expected: [u8; 4]) -> TestResult {
    let (glb, _) = export(
        &cube_materials(hull.clone()),
        files("Layer", "", ""),
        loader,
    )?;
    let base = base_of(&glb, NAME)?;
    let resolved = status(&[hull], files("Layer", "", ""));
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("material")?;
    let preview = layered_base_texture(material, loader, 0).ok_or("preview")?;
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

const MACRO_AO: &str = "objects/test/macro_diff.dds";
const WEAR: &str = "%WEAR_LAYER%PARALLAX_OCCLUSION_MAPPING";
const WEAR_AO: &str = "%WEAR_LAYER%PARALLAX_OCCLUSION_MAPPING%MACRO_AO_MAP";

fn two_layers(flags: &str) -> TestMtlMaterial {
    parent("HardSurface", flags).alpha_test(0.25).layer_with(&[
        ("Name", "Wear"),
        ("Path", "layers/primary.mtl"),
        ("UVTiling", "2"),
    ])
}

#[test]
fn disabled_wear_keeps_primary_coverage_with_its_own_tiling() -> TestResult {
    let hull = two_layers(WEAR).public_param("WearBlendBase", "0");
    check(hull.clone(), true, COVERAGE)?;
    check(hull, false, [255; 4])?;
    let grid = two_layers(WEAR_AO)
        .public_param("WearBlendBase", "0.0")
        .texture("TexSlot1", MACRO_AO);
    check(grid.clone(), true, COVERAGE)?;
    check(grid, false, [255; 4])
}

#[test]
fn macro_coverage_requires_a_loaded_map_and_beats_primary_coverage() -> TestResult {
    let grid = two_layers(WEAR_AO)
        .public_param("WearBlendBase", "0")
        .texture("TexSlot1", MACRO_AO);
    let primary = image(COVERAGE.map(|a| [99, 150, 210, a]))?
        .with_dds_alpha(DdsAlphaAssociation::Straight, true);
    let loader = Stub::default().sized().with(DIFFUSE, &primary);
    let resolved = status(std::slice::from_ref(&grid), files("Layer", "", ""));
    let material = resolved
        .library()
        .and_then(|lib| lib.materials.first())
        .ok_or("material")?;
    assert!(layered_base_texture(material, &loader, 0).is_none());
    let own = [0, 0, 255, 0];
    let ao =
        image(own.map(|a| [131, 131, 131, a]))?.with_dds_alpha(DdsAlphaAssociation::Straight, true);
    check_loader(grid, &loader.with(MACRO_AO, &ao), own)
}

#[test]
fn disabled_wear_samples_only_the_visible_primary_texels() -> TestResult {
    let grid = two_layers(WEAR).public_param("WearBlendBase", "0");
    let mut model = crate::scene_support::read_cube()?;
    let diffuse = crate::layer_textures::layer_file("layer_diff", None);
    model.materials = status(&cube_materials(grid), vec![("layers/primary", diffuse)]);
    let source = image([
        [255, 0, 0, 255],
        [0, 255, 0, 0],
        [0, 0, 255, 30],
        [0, 0, 255, 0],
    ])?
    .with_dds_alpha(DdsAlphaAssociation::Straight, true);
    let loader = Stub::default().sized().with(DIFFUSE, &source);
    super::sampled_cutout::check_mask_samples(&model, &loader, &[(NAME, [1.0, 0.0, 0.0])])
}

#[test]
fn secondary_layer_requires_explicit_zero_wear_and_unambiguous_coverage() -> TestResult {
    let masked = two_layers(WEAR).public_param("WearBlendBase", "0");
    for other in [
        two_layers(WEAR),
        two_layers(WEAR).public_param("WearBlendBase", "0.1"),
        two_layers(WEAR).public_param("WearBlendBase", "invalid"),
        two_layers("%WEAR_LAYER").public_param("WearBlendBase", "0"),
        two_layers("%PARALLAX_OCCLUSION_MAPPING").public_param("WearBlendBase", "0"),
        two_layers(WEAR_AO).public_param("WearBlendBase", "0"),
        masked.clone().texture("TexSlot1", MACRO_AO),
        masked.clone().texture("TexSlot8", "objects/own_mask.tif"),
        masked.clone().opacity(0.75),
        masked
            .clone()
            .string_gen_mask("%WEAR_LAYER%PARALLAX_OCCLUSION_MAPPING%STENCIL_MAP"),
        masked.layer_with(&[("Name", "Tertiary"), ("Path", "layers/primary.mtl")]),
    ] {
        let resolved = status(&[other], files("Layer", "", ""));
        let material = resolved
            .library()
            .and_then(|lib| lib.materials.first())
            .ok_or("material")?;
        assert!(!p4kx_gltf::uses_layer_cutout(material), "{material:?}");
    }
    Ok(())
}
