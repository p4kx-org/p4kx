// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{GlbOptions, MaterialMode, RigPiece, write_rigged_glb_with};
use p4kx_testkit::{TestMtlMaterial, check_glb};

use super::support::{
    MALE_LIBRARY, MALE_SCALP, body, hair_cap, library, library_at, piece, skin_material, write,
};
use crate::textures::support::{Stub, TestResult, base_image, material, texture};

#[test]
fn an_eye_bakes_the_iris_mask_once_and_keeps_an_opaque_white_sclera() -> TestResult {
    let status = library(
        &TestMtlMaterial::new("inner")
            .shader("Eye")
            .diffuse([0.0, 0.0, 1.0])
            .texture("TexSlot1", "Objects/Test/eye_diff.tif"),
    )?;
    for (alpha, expected) in [(0, [255; 4]), (255, [0, 0, 255, 255])] {
        let stub = Stub::default().with(
            "objects/test/eye_diff.dds",
            &texture([255, 255, 255, alpha], true)?,
        );
        let (glb, _) = write(&status, Some(&stub))?;
        let eye = material(&glb, "inner")?;
        assert_eq!(eye.pbr_metallic_roughness().base_color_factor(), [1.0; 4]);
        assert_eq!(base_image(&glb, &eye)?.pixel(0, 0), Some(expected));
    }
    Ok(())
}

#[test]
fn scalp_density_prefers_usable_alpha_and_keeps_red_only_maps() -> TestResult {
    let status = library_at(MALE_LIBRARY, &hair_cap(MALE_SCALP))?;
    let (body, piece) = (body()?, piece()?);
    let pieces = [RigPiece::new("head", &piece, &status)];
    let options = GlbOptions::default()
        .with_materials(MaterialMode::Textures)
        .with_rig_shaders();
    for (red, alpha, declared, expected) in
        [(255, 24, true, 24), (63, 255, true, 63), (92, 0, false, 92)]
    {
        let stub = Stub::default().with(
            "objects/test/hair_v2/sc/male/textures/m_hair_31_scalp.dds",
            &texture([red, red, red, alpha], declared)?,
        );
        let (glb, _) = write(&status, Some(&stub))?;
        let base = base_image(&glb, &material(&glb, "hair_scalp_m")?)?;
        assert_eq!(base.pixel(0, 0), Some([255, 255, 255, red]), "plain GLB");
        let mut bytes = Vec::new();
        write_rigged_glb_with(&body.bones, &pieces, &options, &stub, &mut bytes)?;
        let glb = check_glb(&bytes)?;
        let base = base_image(&glb, &material(&glb, "hair_scalp_m")?)?;
        assert_eq!(
            base.pixel(0, 0),
            Some([255, 255, 255, expected]),
            "red={red}, alpha={alpha}"
        );
    }
    Ok(())
}

#[test]
fn only_opted_in_rigs_carry_the_authored_skin_shader() -> TestResult {
    let (body, piece) = (body()?, piece()?);
    let status = library(&skin_material())?;
    let pieces = [RigPiece::new("head", &piece, &status)];
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_rig_shaders(),
    ] {
        let mut bytes = Vec::new();
        p4kx_gltf::write_rigged_glb(&body.bones, &pieces, &options, &mut bytes)?;
        let glb = check_glb(&bytes)?;
        let head = material(&glb, "shader_head")?;
        if options == GlbOptions::default() {
            assert!(head.extras().is_none());
        } else {
            let extras = head.extras().as_ref().ok_or("shader hint")?;
            let fields: serde_json::Value = serde_json::from_str(extras.get())?;
            assert_eq!(fields["p4kx_shader"], "HumanSkin_V2");
        }
    }
    Ok(())
}
