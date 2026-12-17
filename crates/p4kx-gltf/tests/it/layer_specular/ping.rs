// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::GlbOptions;
use p4kx_testkit::TestMtlMaterial;

use crate::layer_textures;
use crate::scene_support::TestResult;
use crate::textures::support;
use crate::textures::support::Stub;

const NOISE: &str = "Textures/defaults/white_noise.tif";
const GRADIENT: &str = "Textures/Gradients/black-white.tif";
const BLUE: [f32; 3] = [0.013_702_084, 0.109_461_72, 0.223_227_98];

fn field(speed: &str, rim: &str) -> TestMtlMaterial {
    TestMtlMaterial::new("field")
        .shader("Ping")
        .diffuse(BLUE)
        .specular([0.042_311_415, 0.318_546_8, 0.630_757_3])
        .emissive([1.0; 3])
        .glow(0.28)
        .public_param("NoiseOctave0", "0.5")
        .public_param("NoiseOctave1", "0.6")
        .public_param("NoiseSpeed0", speed)
        .public_param("NoiseSpeed1", "0.05")
        .public_param("RimWeight", rim)
        .public_param("IntersectionWeight", "0.4")
        .texture("TexSlot1", NOISE)
        .texture("TexSlot4", r"textures\Defaults\White_Noise.tif")
        .texture("TexSlot3", GRADIENT)
}

fn ping() -> TestMtlMaterial {
    field("0.05", "1.5").texture("TexSlot11", GRADIENT)
}

#[test]
fn preview_keeps_ping_colour_without_sampling_animation_controls() -> TestResult {
    let source = super::cube_materials(ping());
    let resolved = layer_textures::status(&source, Vec::new());
    let material = resolved
        .library()
        .and_then(|lib| lib.material(1))
        .ok_or("effect")?;
    assert_eq!(material.textures.len(), 4);
    assert_eq!(p4kx_gltf::preview_base(material, true), (BLUE, None));
    assert_eq!(p4kx_gltf::preview_base(material, false), (BLUE, None));
    assert!(!p4kx_gltf::preview_needs_sample(material));
    assert!(p4kx_gltf::diffuse_texture_path(material).is_none());
    Ok(())
}

#[test]
fn glb_uses_ping_colour_and_emission_in_all_material_modes() -> TestResult {
    let noise = support::texture([99, 99, 99, 255], false)?;
    let loader = Stub::default().with("Textures/defaults/white_noise.dds", &noise);
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_colour_samples(),
        support::textured(),
    ] {
        for (colour, glow) in [(BLUE, 0.28), ([1.0; 3], 0.07), ([0.0; 3], 0.0)] {
            let source = super::cube_materials(ping().diffuse(colour).glow(glow));
            let (glb, _) = support::export(&source, &loader, &options)?;
            let panel = support::material(&glb, "field")?;
            let pbr = panel.pbr_metallic_roughness();
            assert!(
                pbr.base_color_texture().is_none(),
                "noise must stay out of the base map"
            );
            let [r, g, b] = colour;
            assert_eq!(pbr.base_color_factor(), [r, g, b, 1.0]);
            assert_eq!(pbr.metallic_factor(), 0.0);
            assert_eq!(panel.emissive_factor(), [glow; 3]);
        }
    }
    assert_eq!(loader.calls(), Vec::<(String, u32)>::new());
    Ok(())
}

#[test]
fn ambiguous_effect_inputs_keep_the_authored_diffuse_map() -> TestResult {
    for case in [
        field("0.05", "1.5"),
        field("0.05", "1.5").texture("TexSlot11", NOISE),
        field("0.05", "1.5").texture("TexSlot3", GRADIENT),
        field("0.01", "1.5").texture("TexSlot11", GRADIENT),
        field("0.05", "NaN").texture("TexSlot11", GRADIENT),
        field("0.05", "0,1,1").texture("TexSlot11", GRADIENT),
        ping().shader("Illum"),
        ping().string_gen_mask("%VERTCOLORS"),
        ping().alpha_test(0.1),
        ping().opacity(0.5),
        ping().texture("TexSlot2", "object_ddn.tif"),
    ] {
        let source = super::cube_materials(case);
        let resolved = layer_textures::status(&source, Vec::new());
        let material = resolved
            .library()
            .and_then(|lib| lib.material(1))
            .ok_or("effect")?;
        assert!(p4kx_gltf::diffuse_texture_path(material).is_some());
    }
    Ok(())
}
