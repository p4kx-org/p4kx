// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::GlbOptions;
use p4kx_testkit::TestMtlMaterial;
use p4kx_testkit::gltf::material::AlphaMode;

use crate::scene_support::TestResult;
use crate::textures::support;
use crate::textures::support::Stub;

const TWO_SIDED: u32 = 2;
const IMAGE: &str = "art_diff.dds";
const TINT: [f32; 3] = [0.23, 0.0, 1.0];

fn button(intensity: &str, speed: &str) -> TestMtlMaterial {
    TestMtlMaterial::new("projection")
        .shader("UIMesh")
        .string_gen_mask("%PULSEGRADIENT")
        .diffuse(TINT)
        .specular([0.021; 3])
        .emissive([0.0; 3])
        .opacity(0.1)
        .glow(0.2)
        .public_param("SpecularIntensity", intensity)
        .public_param("PulseSpeed", speed)
        .public_param("PulseAlpha", "1")
        .public_param("PulseMultiplier", "5")
        .texture("TexSlot1", IMAGE)
}

fn check_projection(projection: TestMtlMaterial, opacity: f32, glow: f32) -> TestResult {
    let source = super::cube_materials(projection);
    let image = support::texture([120, 81, 32, 99], true)?;
    let loader = Stub::default().with(IMAGE, &image);
    for (options, mapped) in [(GlbOptions::default(), false), (support::textured(), true)] {
        let (glb, _) = support::export(&source, &loader, &options)?;
        let panel = support::material(&glb, "projection")?;
        assert_eq!(
            panel.specular().map(|specular| specular.specular_factor()),
            Some(0.0),
            "the authored projection suppresses specular reflection"
        );
        assert_eq!(
            glb.document.as_json().extensions_used,
            ["KHR_materials_specular"],
            "the projection declares exactly its specular extension"
        );
        assert_eq!(
            glb.document.as_json().extensions_required,
            Vec::<String>::new(),
            "the extension must remain optional"
        );
        let pbr = panel.pbr_metallic_roughness();
        assert_eq!(
            panel.alpha_mode(),
            AlphaMode::Blend,
            "partial coverage still blends"
        );
        assert_eq!(
            pbr.base_color_texture().is_some(),
            mapped,
            "only textured exports bind the artwork"
        );
        let [r, g, b] = TINT;
        assert_eq!(
            pbr.base_color_factor(),
            [r, g, b, opacity],
            "keep tint and opacity"
        );
        assert_eq!(panel.emissive_factor(), [glow; 3], "keep static emission");
    }
    assert_eq!(
        loader.calls(),
        [(IMAGE.to_owned(), 0)],
        "only the textured export reads the artwork once"
    );
    Ok(())
}

#[test]
fn pulse_with_zero_intensity_disables_specular_without_reading_the_ramp() -> TestResult {
    check_projection(button("0", "0.4").texture("TexSlot9", "ramp.dds"), 0.1, 0.0)
}

fn strip(kind: &str, rate: &str, contrast: &str) -> TestMtlMaterial {
    TestMtlMaterial::new("projection")
        .shader("VFX_Transparent")
        .diffuse(TINT)
        .specular([0.0; 3])
        .emissive([1.0; 3])
        .opacity(0.16)
        .glow(0.3)
        .public_param("FrameBlendAmplitude", "0")
        .public_param("FrameBlendSpeed", "0")
        .public_param("DeformStrength", "0")
        .public_param("StaticAlphaTileScale", "1")
        .public_param("Contrast", contrast)
        .texture_with_mod(
            "TexSlot1",
            IMAGE,
            &[
                ("TexMod_UOscillatorType", kind),
                ("TexMod_UOscillatorRate", rate),
                ("TexMod_UOscillatorAmplitude", "0.1"),
            ],
        )
}

#[test]
fn moving_strips_keep_their_emission_without_reflections_on_either_face() -> TestResult {
    for flags in [0, TWO_SIDED] {
        check_projection(strip("2", "0.5", "1").flags(flags), 0.16, 0.3)?;
    }
    Ok(())
}

#[test]
fn ambiguous_pulses_and_unrelated_effects_keep_their_reflectance() -> TestResult {
    let pulse = || button("0", "0.4").texture("TexSlot9", "ramp.dds");
    let moving = || strip("2", "0.5", "1");
    for case in [
        button("1", "0.4").texture("TexSlot9", "ramp.dds"),
        button("0", "NaN").texture("TexSlot9", "ramp.dds"),
        button("0", "0.4"),
        button("0", "0.4").texture("TexSlot9", "$RenderToTexture"),
        button("0", "0.4").texture("TexSlot9", "ramp_mask.dds"),
        pulse().texture("TexSlot9", "another.dds"),
        pulse().string_gen_mask("%PULSEGRADIENT%EMISSIVE_MAP"),
        pulse().flags(TWO_SIDED),
        pulse().emissive([1.0; 3]),
        pulse().alpha_test(0.1),
        pulse().opacity(1.0),
        pulse().shader("Illum"),
        strip("1", "0.5", "1"),
        strip("2", "0", "1"),
        strip("2", "0.5", "1,1,1"),
        moving().specular([0.04; 3]),
        moving().emissive([0.5; 3]),
        moving().glow(0.0),
        moving().string_gen_mask("%DEFORMATION"),
        moving().layer("body", "1"),
        moving().texture("TexSlot4", "finish_spec.dds"),
    ] {
        let source = super::cube_materials(case);
        let (glb, _) = support::export(&source, &Stub::default(), &GlbOptions::default())?;
        let panel = support::material(&glb, "projection")?;
        assert!(panel.specular().is_none(), "{source:?}");
    }
    Ok(())
}
