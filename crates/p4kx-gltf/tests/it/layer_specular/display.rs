// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{GlbOptions, TextureRole, layered_base_key, layered_base_texture};
use p4kx_testkit::TestMtlMaterial;

use super::{DIFFUSE, cube_materials};
use crate::layer_textures::{export, status, uniform};
use crate::scene_support::TestResult;
use crate::textures::support::{self, Stub, image_of, material, near};

const NAME: &str = "display";
const BACK: [f32; 4] = [0.01, 0.02, 0.03, 1.0];
const PIXEL: [u8; 4] = [255, 0, 0, 255];

fn display() -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("DisplayScreen")
        .diffuse([1.0; 3])
        .emissive([1.0, 0.5, 0.25])
        .glow(0.25)
        .public_param("BackColour", "0.01,0.02,0.03")
        .string_gen_mask("%NORMAL_MAP%EMISSIVE_MAP")
        .texture("TexSlot9", DIFFUSE)
}

#[test]
fn preview_draws_the_background_of_a_display_without_a_static_image() -> TestResult {
    let screen = TestMtlMaterial::new("panel")
        .shader("DisplayScreen")
        .diffuse([1.0; 3])
        .public_param("BackColour", "0.01,0.02,0.03");
    let display = screen.clone().texture("TexSlot9", "$RenderToTexture");
    let static_image = screen.clone().texture("TexSlot1", DIFFUSE);
    let lit = screen.clone().texture("TexSlot9", "panel_glow.tif");
    let decal = screen.clone().shader("Illum");
    let resolved = status(&[display, screen, static_image, decal, lit], Vec::new());
    let library = resolved.library().ok_or("screens")?;
    for (index, material) in library.materials.iter().enumerate() {
        for use_map in [true, false] {
            let (colour, image) = p4kx_gltf::preview_base(material, use_map);
            let expected = if index < 2 {
                [0.01, 0.02, 0.03]
            } else {
                [1.0; 3]
            };
            assert_eq!(colour, expected, "slot {index}");
            assert_eq!(image.is_some(), index == 2 && use_map);
        }
    }
    Ok(())
}

#[test]
fn runtime_display_background_replaces_neutral_grey_in_preview_and_glb() -> TestResult {
    let screen = TestMtlMaterial::new("screen")
        .shader("DisplayScreen")
        .diffuse([0.246_201_35; 3])
        .specular([0.0; 3])
        .texture("TexSlot9", "$RenderToTexture")
        .public_param("BackColour", "0.01,0.01,0.01");
    let source = [support::plain("unused"), screen, support::plain("paint")];
    let status = status(&source, Vec::new());
    let panel = status
        .library()
        .and_then(|library| library.material(1))
        .ok_or("runtime display")?;
    for use_map in [true, false] {
        assert_eq!(p4kx_gltf::preview_base(panel, use_map), ([0.01; 3], None));
    }
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_colour_samples(),
        support::textured(),
    ] {
        let (glb, _) = support::export(&source, &Stub::default(), &options)?;
        let panel = material(&glb, "screen")?.pbr_metallic_roughness();
        assert_eq!(panel.base_color_factor(), [0.01, 0.01, 0.01, 1.0]);
        assert!(panel.base_color_texture().is_none());
    }
    Ok(())
}

fn glass_display(emissive_opacity: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(NAME)
        .shader("DisplayScreen")
        .surface_type("glass_thin")
        .diffuse([0.54, 0.75, 1.0])
        .specular([0.01; 3])
        .emissive([0.0; 3])
        .glow(0.05)
        .string_gen_mask("%NORMAL_MAP%EMISSIVE_MAP%BLEND_MASK")
        .public_param("EmissiveOpacity", emissive_opacity)
        .public_param("BackColour", "0,0,0")
        .texture("TexSlot9", "$RenderToTexture")
}

#[test]
fn inactive_glass_display_keeps_the_background_in_preview_and_glb() -> TestResult {
    let source = cube_materials(glass_display("0"));
    let resolved = status(&source, Vec::new());
    let panel = resolved
        .library()
        .and_then(|library| library.material(1))
        .ok_or("glass display")?;
    for use_map in [true, false] {
        assert_eq!(p4kx_gltf::preview_base(panel, use_map), ([0.0; 3], None));
    }
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_colour_samples(),
        support::textured(),
    ] {
        let (glb, _) = support::export(&source, &Stub::default(), &options)?;
        let panel = material(&glb, NAME)?;
        assert_eq!(
            panel.pbr_metallic_roughness().base_color_factor(),
            [0.0, 0.0, 0.0, 1.0]
        );
        assert_eq!(panel.emissive_factor(), [0.0; 3]);
    }
    Ok(())
}

#[test]
fn runtime_display_background_requires_an_unambiguous_screen() -> TestResult {
    let grey = |name| {
        TestMtlMaterial::new(name)
            .shader("DisplayScreen")
            .diffuse([0.35; 3])
            .specular([0.0; 3])
    };
    let panel = |name| grey(name).public_param("BackColour", "0.01,0.01,0.01");
    let target = |name| panel(name).texture("TexSlot9", "$RenderToTexture");
    let inputs = [
        panel("no target"),
        panel("empty").texture("TexSlot9", ""),
        panel("motif").texture("TexSlot9", "static.tif"),
        target("duplicate").texture("texslot9", "$RenderToTexture"),
        target("paint").diffuse([0.1, 0.3, 0.5]),
        glass_display("0").surface_type("plastic_thin"),
        glass_display("0").emissive([1.0; 3]),
        glass_display("0.5"),
        glass_display("0.5").public_param("emissiveOpacity", "0"),
        glass_display("0,0,0"),
        glass_display("0").string_gen_mask("%MACRO_EMISSIVE_MAP"),
        glass_display("0").opacity(0.5),
        glass_display("0").texture("TexSlot1", DIFFUSE),
        target("mapped").texture("TexSlot1", DIFFUSE),
        target("monitor").shader("Monitor"),
        grey("no background").texture("TexSlot9", "$RenderToTexture"),
        grey("bright")
            .texture("TexSlot9", "$RenderToTexture")
            .public_param("BackColour", "1,1,1"),
    ];
    let resolved = status(&inputs, Vec::new());
    let library = resolved.library().ok_or("display exceptions")?;
    for material in &library.materials {
        let (colour, _) = p4kx_gltf::preview_base(material, false);
        assert_eq!(colour, material.diffuse, "{}", material.name);
    }
    Ok(())
}

#[test]
fn the_display_emits_only_where_the_map_is_lit() -> TestResult {
    let stub = Stub::default().sized().with(DIFFUSE, &uniform(PIXEL)?);
    let (glb, summary) = export(&cube_materials(display()), Vec::new(), &stub)?;
    assert_eq!(summary.texture_fallbacks.len(), 0);
    let panel = material(&glb, NAME)?;
    let pbr = panel.pbr_metallic_roughness();
    assert_eq!(pbr.base_color_factor(), BACK);
    assert!(pbr.base_color_texture().is_none());
    assert_eq!(panel.emissive_factor(), [0.25, 0.125, 0.0625]);
    let motif = image_of(&glb, panel.emissive_texture().map(|info| info.texture()))?;
    assert!(near(motif.pixel(0, 0), PIXEL));
    let resolved = status(&[display(), display().glow(0.5)], Vec::new());
    let [first, second] = resolved.library().ok_or("display")?.materials.as_slice() else {
        return Err("display count".into());
    };
    assert_ne!(layered_base_key(first), layered_base_key(second));
    let image = layered_base_texture(first, &stub, 0).ok_or("display preview")?;
    assert!(near(
        image.image.pixels().first_chunk::<4>().copied(),
        [139, 39, 48, 255]
    ));
    Ok(())
}

#[test]
fn dark_or_unreadable_motifs_keep_the_display_background() -> TestResult {
    for (screen, missing) in [
        (display().glow(0.0), false),
        (display().emissive([0.0; 3]), false),
        (display(), true),
    ] {
        let (glb, summary) = export(&cube_materials(screen), Vec::new(), &Stub::default())?;
        let panel = material(&glb, NAME)?;
        assert_eq!(panel.pbr_metallic_roughness().base_color_factor(), BACK);
        assert!(panel.emissive_texture().is_none());
        assert_eq!(panel.emissive_factor(), [0.0; 3]);
        assert_eq!(summary.texture_fallbacks.len(), usize::from(missing));
        if missing {
            let failure = summary
                .texture_fallbacks
                .first()
                .ok_or("missing diagnostic")?;
            assert_eq!(failure.role, TextureRole::Emissive);
            assert_eq!(failure.file, DIFFUSE);
        }
    }
    Ok(())
}

#[test]
fn unrelated_sources_do_not_become_static_display_motifs() -> TestResult {
    let resolved = status(
        &[
            display().shader("Illum"),
            display().diffuse([0.1, 0.4, 0.5]),
            display().string_gen_mask("%MACRO_EMISSIVE_MAP"),
            display().texture("TexSlot1", DIFFUSE),
            display().texture("TexSlot9", "second.tif"),
        ],
        Vec::new(),
    );
    for screen in &resolved.library().ok_or("screens")?.materials {
        assert!(screen.display_emission_map().is_none());
        assert!(screen.display_background().is_none());
    }
    Ok(())
}
