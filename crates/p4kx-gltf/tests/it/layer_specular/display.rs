// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{TextureRole, layered_base_key, layered_base_texture};
use p4kx_testkit::TestMtlMaterial;

use super::{DIFFUSE, cube_materials};
use crate::layer_textures::{export, status, uniform};
use crate::scene_support::TestResult;
use crate::textures::support::{Stub, image_of, material, near};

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
