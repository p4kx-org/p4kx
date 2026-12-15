// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::GlbOptions;
use p4kx_testkit::TestMtlMaterial;

use super::{DIFFUSE, cube_materials};
use crate::layer_textures::status;
use crate::scene_support::TestResult;
use crate::textures::support::{self, Stub};

const SCREEN: &str = "RTT_Screen";

fn monitor(width: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(SCREEN)
        .shader("Monitor")
        .surface_type("glass_dense")
        .diffuse([1.0; 3])
        .specular([0.0; 3])
        .emissive([0.0; 3])
        .public_param("ResolutionX", width)
        .public_param("ResolutionY", "512")
        .public_param("GrainAmount", "0.1")
        .public_param("ViewAngle", "155")
        .public_param("PixelVisibility", "0.5")
}

#[test]
fn preview_keeps_the_screen_with_its_signal_off() -> TestResult {
    let source = cube_materials(monitor("512"));
    let resolved = status(&source, Vec::new());
    let screen = resolved
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("screen")?;
    assert_eq!(screen.diffuse, [1.0; 3]);
    assert!(!screen.hidden());
    for maps in [false, true] {
        assert_eq!(p4kx_gltf::preview_base(screen, maps), ([0.0; 3], None));
    }
    Ok(())
}

#[test]
fn glb_keeps_the_opaque_screen_without_a_signal() -> TestResult {
    let source = cube_materials(monitor("512"));
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_colour_samples(),
        support::textured(),
    ] {
        let (glb, _) = support::export(&source, &Stub::default(), &options)?;
        let panel = support::material(&glb, SCREEN)?;
        assert_eq!(
            panel.pbr_metallic_roughness().base_color_factor(),
            [0.0, 0.0, 0.0, 1.0]
        );
        assert_eq!(panel.emissive_factor(), [0.0; 3]);
    }
    Ok(())
}

#[test]
fn ambiguous_screens_retain_their_surface_colour() -> TestResult {
    let valid = monitor("512");
    let cases = [
        monitor("0"),
        monitor("128.5"),
        monitor("NaN"),
        monitor("512,512,512"),
        valid.clone().shader("Illum"),
        valid.clone().surface_type("metal"),
        valid.clone().diffuse([0.5; 3]),
        valid.clone().emissive([0.3; 3]),
        valid.clone().specular([0.1; 3]),
        valid.clone().glow(0.5),
        valid.clone().opacity(0.5),
        valid.clone().alpha_test(0.2),
        valid.clone().string_gen_mask("%NORMAL_MAP"),
        valid.clone().texture("TexSlot1", DIFFUSE),
        valid.clone().public_param("BackColour", "0.1,0.2,0.3"),
        valid.public_param("BackColour", "invalid"),
    ];
    let resolved = status(&cases, Vec::new());
    let library = resolved.library().ok_or("panels")?;
    for (index, screen) in library.materials.iter().enumerate() {
        let (colour, _) = p4kx_gltf::preview_base(screen, false);
        assert_eq!(colour, screen.diffuse, "case {index}");
    }
    Ok(())
}
