// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_testkit::{TestMtl, TestMtlMaterial};

use crate::MaterialLibrary;

const FLAGS: &str = "%NORMAL_MAP%SPECULAR_MAP%USE_DAMAGE_MAP%VERTCOLORS%DECAL_OPACITY_MAP";

const PAIR_FLAGS: &str = "%VERTCOLORS%NORMAL_MAP%DECAL%USE_DAMAGE_MAP%DECAL_OPACITY_MAP";

fn overlay() -> TestMtlMaterial {
    TestMtlMaterial::new("overlay")
        .string_gen_mask("%DECAL%DECAL_OPACITY_MAP")
        .public_param("DecalDiffuseOpacity", "0.5")
        .texture("TexSlot1", "surface/mark_diff.tif")
}

#[test]
fn continuous_decal_accepts_a_matching_normal_map() -> Result<(), Box<dyn Error>> {
    let pair = overlay()
        .string_gen_mask(PAIR_FLAGS)
        .texture("TexSlot2", "Surface/Mark_DDNA.tif");
    let bytes = TestMtl::multi(&[overlay(), pair]).cryxml();
    let mut library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    assert_eq!(library.materials.len(), 2);
    for surface in &mut library.materials {
        surface.textures.reverse();
        assert_eq!(surface.blended_decal_opacity(), Some(0.5));
        assert_eq!(surface.masked_decal_opacity(), None);
    }
    Ok(())
}

#[test]
fn emissive_and_unmatched_maps_do_not_become_translucent() -> Result<(), Box<dyn Error>> {
    let pair = || overlay().string_gen_mask(PAIR_FLAGS);
    let cases = [
        overlay().glow(0.3),
        overlay().emissive([1.0; 3]),
        pair(),
        overlay().texture("TexSlot2", "surface/mark_ddna.tif"),
        pair().texture("TexSlot2", "other/mark_ddna.tif"),
        pair().texture("TexSlot2", "surface/mark_mask.tif"),
        pair().texture("TexSlot4", "surface/mark_ddna.tif"),
        pair()
            .texture("TexSlot2", "surface/mark_ddna.tif")
            .alpha_test(0.1),
    ];
    let bytes = TestMtl::multi(&cases).cryxml();
    let library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    assert_eq!(library.materials.len(), cases.len());
    for (case, material) in cases.iter().zip(library.materials) {
        assert_eq!(material.blended_decal_opacity(), None, "{case:?}");
        assert_eq!(material.masked_decal_opacity(), None, "{case:?}");
    }
    Ok(())
}

fn stain() -> TestMtlMaterial {
    overlay()
        .string_gen_mask("%USE_DAMAGE_MAP%VERTCOLORS%DECAL")
        .alpha_test(0.01)
        .opacity(0.05)
        .specular([0.0; 3])
}

#[test]
fn thin_stain_needs_a_static_diffuse_mask_and_partial_opacity() -> Result<(), Box<dyn Error>> {
    let cases = [
        stain(),
        stain().alpha_test(0.0),
        stain().alpha_test(0.06),
        stain().opacity(1.0),
        stain().glow(0.1),
        stain().emissive([0.1; 3]),
        stain().specular([0.1; 3]),
        stain().layer("paint", "0"),
        stain().texture("TexSlot2", "surface/mark_ddna.tif"),
        stain().string_gen_mask("%USE_DAMAGE_MAP%DECAL"),
        stain().string_gen_mask("%USE_DAMAGE_MAP%VERTCOLORS%DECAL%NORMAL_MAP"),
    ];
    let bytes = TestMtl::multi(&cases).cryxml();
    let mut library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    assert_eq!(library.materials.len(), cases.len());
    let (stain, others) = library.materials.split_first_mut().ok_or("missing stain")?;
    assert_eq!(stain.masked_decal_opacity(), Some(0.025));
    assert!(stain.is_masked_illum_decal());
    assert_eq!(stain.blended_decal_opacity(), None);
    for other in others {
        assert!(!other.is_masked_illum_decal(), "{other:?}");
    }
    for file in ["$overlay_diff.tif", "surface/mark_ddna.tif", ""] {
        file.clone_into(&mut stain.textures.first_mut().ok_or("missing map")?.file);
        assert!(!stain.is_masked_illum_decal());
    }
    Ok(())
}

fn insignia() -> TestMtlMaterial {
    overlay()
        .diffuse([0.0; 3])
        .alpha_test(0.01)
        .string_gen_mask("%NORMAL_MAP%USE_DAMAGE_MAP%VERTCOLORS%DECAL")
        .texture("TexSlot2", "surface/mark_ddna.tif")
}

#[test]
fn paired_black_marking_requires_image_coverage() -> Result<(), Box<dyn Error>> {
    let bytes = TestMtl::single(&insignia()).cryxml();
    let library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    let surface = library.materials.first().ok_or("missing marking")?;
    assert_eq!(surface.masked_decal_opacity(), Some(0.5));
    assert!(surface.is_masked_illum_decal());
    assert_eq!(surface.blended_decal_opacity(), None);
    Ok(())
}

#[test]
fn ordinary_paired_surfaces_keep_their_coverage() -> Result<(), Box<dyn Error>> {
    let cases = [
        insignia().shader("MeshDecal"),
        insignia().diffuse([0.2; 3]),
        insignia().glow(0.5),
        insignia().emissive([0.1; 3]),
        insignia().layer("paint", "0"),
        insignia().alpha_test(0.0),
        insignia().string_gen_mask("%NORMAL_MAP%USE_DAMAGE_MAP%DECAL"),
        insignia().string_gen_mask("%NORMAL_MAP%USE_DAMAGE_MAP%VERTCOLORS"),
    ];
    let bytes = TestMtl::multi(&cases).cryxml();
    let library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    assert_eq!(library.materials.len(), cases.len());
    for (case, material) in cases.iter().zip(library.materials) {
        assert_eq!(material.masked_decal_opacity(), None, "{case:?}");
        assert!(!material.is_masked_illum_decal(), "{case:?}");
    }
    Ok(())
}

fn atlas() -> TestMtlMaterial {
    TestMtlMaterial::new("marking")
        .string_gen_mask(FLAGS)
        .opacity(0.99)
        .public_param("AlphaGlowCutoff", "0")
        .texture("TexSlot2", "surface/mark_ddna.tif")
        .texture("TexSlot1", "Surface/Mark_DIFF.tif")
        .texture("TexSlot4", "surface/mark_spec.tif")
}

#[test]
fn continuous_illum_atlas_preserves_the_authored_opacity() -> Result<(), Box<dyn Error>> {
    let reversed = "%DECAL_OPACITY_MAP%VERTCOLORS%USE_DAMAGE_MAP%SPECULAR_MAP%NORMAL_MAP";
    let bytes = TestMtl::multi(&[atlas(), atlas().string_gen_mask(reversed).opacity(0.5)]).cryxml();
    let library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    for (slot, expected) in [(0, 0.99), (1, 0.5)] {
        let surface = library.material(slot).ok_or("missing atlas")?;
        assert_eq!(surface.blended_decal_opacity(), Some(expected));
        assert_eq!(surface.masked_decal_opacity(), None);
    }
    Ok(())
}

#[test]
fn ordinary_surfaces_and_other_mask_modes_keep_their_coverage() -> Result<(), Box<dyn Error>> {
    let cases = [
        atlas().shader("MeshDecal"),
        atlas().opacity(1.0),
        atlas().opacity(0.0),
        atlas().alpha_test(0.1),
        atlas().string_gen_mask("%NORMAL_MAP%SPECULAR_MAP%USE_DAMAGE_MAP%VERTCOLORS"),
        atlas().string_gen_mask(&format!("{FLAGS}%DECAL")),
        atlas().public_param("DecalDiffuseOpacity", "0.5"),
        atlas().public_param("DecalAlphaMult", "1"),
        atlas().layer("paint", "0"),
        atlas().texture("TexSlot6", "surface/mark_mask.tif"),
        atlas().glow(1.0),
        atlas().emissive([1.0; 3]),
    ];
    let bytes = TestMtl::multi(&cases).cryxml();
    let library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    assert_eq!(library.materials.len(), cases.len());
    for (case, material) in cases.iter().zip(library.materials) {
        assert_eq!(material.blended_decal_opacity(), None, "{case:?}");
    }
    Ok(())
}

#[test]
fn only_static_maps_sharing_the_same_atlas_supply_coverage() -> Result<(), Box<dyn Error>> {
    let bytes = TestMtl::single(&atlas()).cryxml();
    let mut library = MaterialLibrary::parse("synthetic.mtl", &bytes)?;
    let mut material = library.materials.pop().ok_or("missing atlas")?;
    for (slot, path) in [
        ("TexSlot4", "different/mark_spec.tif"),
        ("TexSlot4", "surface/mark_mask.tif"),
        ("TexSlot2", "surface/mark_spec.tif"),
        ("TexSlot4", "$surface/mark_spec.tif"),
    ] {
        let specular = material.textures.last_mut().ok_or("missing specular")?;
        slot.clone_into(&mut specular.map);
        path.clone_into(&mut specular.file);
        assert_eq!(material.blended_decal_opacity(), None, "{slot} {path}");
    }
    Ok(())
}
