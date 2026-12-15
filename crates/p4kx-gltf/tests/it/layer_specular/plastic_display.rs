// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::GlbOptions;
use p4kx_testkit::gltf::material::AlphaMode;
use p4kx_testkit::{CheckedGlb, TestMtlMaterial};

use crate::scene_support::TestResult;
use crate::textures::support;
use crate::textures::support::Stub;

const NAME: &str = "panel";
const MOTIF: &str = "panel_diff.dds";
const NORMAL: &str = "panel_ddna.dds";
const TINT: [f32; 3] = [0.114_435_38, 0.366_252_63, 0.479_320_2];
const GREY: [f32; 3] = [0.006_512_091; 3];
const REFLECTANCE: f32 = 0.012_286_49;
const TWO_SIDED: u32 = 2;

fn plastic() -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("DisplayScreen")
        .surface_type("plastic_thin")
        .emissive([0.0; 3])
}

fn motif() -> TestMtlMaterial {
    plastic()
        .diffuse(TINT)
        .specular([0.0; 3])
        .glow(0.72)
        .shininess(228.0)
        .string_gen_mask("%EMISSIVE_MAP%CRACKS")
}

fn screen() -> TestMtlMaterial {
    plastic()
        .diffuse(GREY)
        .specular([REFLECTANCE; 3])
        .glow(0.025)
        .shininess(197.0)
        .string_gen_mask("%NORMAL_MAP%EMISSIVE_REFLECTION")
}

fn inactive(panel: TestMtlMaterial) -> TestMtlMaterial {
    panel
        .public_param("BackColour", "0.01,0.01,0.01")
        .public_param("EmissiveOpacity", "0")
}

fn check_display(glb: &CheckedGlb, [r, g, b]: [f32; 3], factor: f32) -> TestResult {
    let panel = support::material(glb, NAME)?;
    let pbr = panel.pbr_metallic_roughness();
    assert_eq!(panel.alpha_mode(), AlphaMode::Opaque, "solid plastic");
    assert_eq!(
        pbr.base_color_factor(),
        [r, g, b, 1.0],
        "preserve diffuse paint"
    );
    assert!(pbr.base_color_texture().is_none(), "no base artwork");
    assert_eq!(pbr.metallic_factor(), 0.0, "plastic is dielectric");
    assert_eq!(panel.emissive_factor(), [0.0; 3], "emission disabled");
    assert!(panel.emissive_texture().is_none(), "no active motif");
    let specular = panel.specular().ok_or("missing display reflectance")?;
    assert_eq!(
        specular.specular_factor(),
        factor,
        "normal-incidence reflection"
    );
    assert!(
        specular.specular_texture().is_none(),
        "constant reflectance"
    );
    assert!(
        specular.specular_color_texture().is_none(),
        "no reflection tint"
    );
    assert_eq!(
        glb.document.as_json().extensions_used,
        ["KHR_materials_specular"],
        "declare reflection once"
    );
    assert!(
        glb.document.as_json().extensions_required.is_empty(),
        "keep the extension optional"
    );
    Ok(())
}

#[test]
fn inactive_painted_motif_keeps_its_tint_without_reflection_or_emission() -> TestResult {
    let loader = Stub::default();
    for variant in [motif(), motif().string_gen_mask("%EMISSIVE_MAP")] {
        let source = super::cube_materials(inactive(variant).texture("TexSlot9", MOTIF));
        for options in [
            GlbOptions::default(),
            GlbOptions::default().with_colour_samples(),
            support::textured(),
        ] {
            let (glb, summary) = support::export(&source, &loader, &options)?;
            check_display(&glb, TINT, 0.0)?;
            assert!(
                summary.texture_fallbacks.is_empty(),
                "inactive image requires no fallback"
            );
        }
    }
    assert!(
        loader.calls().is_empty(),
        "a disabled motif needs no pixels"
    );
    Ok(())
}

#[test]
fn neutral_display_scales_reflection_independently_of_normal_and_smoothness() -> TestResult {
    let source = super::cube_materials(inactive(screen()).texture("TexSlot2", NORMAL));
    let image = support::texture([64, 200, 150, 90], true)?;
    let loader = Stub::default().with(NORMAL, &image);
    for (options, mapped) in [
        (GlbOptions::default(), false),
        (GlbOptions::default().with_colour_samples(), false),
        (support::textured(), true),
    ] {
        let (glb, _) = support::export(&source, &loader, &options)?;
        check_display(&glb, GREY, REFLECTANCE / 0.04)?;
        let panel = support::material(&glb, NAME)?;
        let pbr = panel.pbr_metallic_roughness();
        assert_eq!(panel.normal_texture().is_some(), mapped, "normal binding");
        assert_eq!(
            pbr.metallic_roughness_texture().is_some(),
            mapped,
            "smoothness binding"
        );
        if mapped {
            let normal = support::image_of(&glb, panel.normal_texture().map(|map| map.texture()))?;
            assert_eq!(
                normal.pixel(0, 0),
                Some([64, 55, 150, 255]),
                "invert normal Y once"
            );
            let packed = support::packed_image(&glb, &panel)?;
            assert_eq!(
                packed.pixel(0, 0),
                Some([255, 165, 255, 255]),
                "invert smoothness once"
            );
            assert_eq!(pbr.roughness_factor(), 1.0, "map carries all roughness");
        }
    }
    Ok(())
}

#[test]
fn ambiguous_plastic_displays_keep_default_reflection() -> TestResult {
    let painted = || inactive(motif()).texture("TexSlot9", MOTIF);
    let dark = || inactive(screen()).texture("TexSlot2", NORMAL);
    let incomplete = || motif().texture("TexSlot9", MOTIF);
    for case in [
        incomplete().public_param("EmissiveOpacity", "0"),
        incomplete().public_param("BackColour", "0,0,0"),
        incomplete()
            .public_param("BackColour", "0,0,0")
            .public_param("EmissiveOpacity", "0,0,0"),
        incomplete()
            .public_param("BackColour", "0,0,0")
            .public_param("EmissiveOpacity", "0.5"),
        painted().shader("Illum"),
        painted().surface_type("glass_thin"),
        painted().flags(TWO_SIDED),
        painted().opacity(0.5),
        painted().alpha_test(0.1),
        painted().emissive([0.1; 3]),
        painted().layer("body", "1"),
        painted().string_gen_mask("%EMISSIVE_MAP%PER_VERTEX_TINT"),
        painted().string_gen_mask("%MACRO_EMISSIVE_MAP"),
        painted().specular([0.01; 3]),
        painted().diffuse(GREY),
        painted().texture("TexSlot9", MOTIF),
        inactive(motif()).texture("TexSlot9", "$RenderToTexture"),
        inactive(motif()).texture("TexSlot9", "panel_mask.dds"),
        inactive(motif()).texture("TexSlot1", MOTIF),
        dark().diffuse([0.01; 3]),
        dark().diffuse([0.001, 0.002, 0.003]),
        dark().specular([0.0; 3]),
        dark().specular([0.05; 3]),
        dark().specular([0.01, 0.02, 0.03]),
        dark().string_gen_mask("%NORMAL_MAP"),
        dark().string_gen_mask("%NORMAL_MAP%EMISSIVE_REFLECTION%CRACKS"),
        dark().texture("TexSlot4", "finish_spec.dds"),
        inactive(screen()).texture("TexSlot2", "panel.dds"),
        inactive(screen()).texture("TexSlot3", NORMAL),
    ] {
        let source = super::cube_materials(case);
        let (glb, _) = support::export(&source, &Stub::default(), &GlbOptions::default())?;
        let panel = support::material(&glb, NAME)?;
        assert!(panel.specular().is_none(), "unconfirmed display {source:?}");
    }
    Ok(())
}
