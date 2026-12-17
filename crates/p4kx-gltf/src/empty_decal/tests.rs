// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::MaterialLibrary;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{DECAL, LIBRARIES};
use crate::display_material;

fn library(decal: TestMtlMaterial) -> Result<MaterialLibrary, Box<dyn Error>> {
    let mut entries = vec![TestMtlMaterial::new("other"); usize::from(DECAL)];
    entries[1] = TestMtlMaterial::new("hull_metal_a").shader("HardSurface");
    entries[3] = TestMtlMaterial::new("hull_metal_c").shader("HardSurface");
    entries.push(decal);
    let file = TestMtl::multi(&entries);
    Ok(MaterialLibrary::parse(LIBRARIES[0], &file.cryxml())?)
}

fn blank() -> TestMtlMaterial {
    TestMtlMaterial::new("SubMtl30")
        .flags(50_331_776)
        .diffuse([1.0; 3])
        .specular([0.0; 3])
        .public_param("AlphaGlowCutoff", "0")
}

#[test]
fn an_empty_wing_slot_requires_both_opaque_finishes() -> Result<(), Box<dyn Error>> {
    let mut source = library(blank())?;
    assert!(display_material::display_needs_geometry(&source, DECAL));
    assert!(!display_material::display_needs_geometry(&source, 1));
    for path in LIBRARIES {
        source.path = path.to_owned();
        assert!(super::matches_library(&source), "{path}");
    }
    source.materials[1].opacity = 0.5;
    assert!(!super::matches_library(&source));
    source.materials[1].opacity = 1.0;
    source.path = "other".to_owned();
    assert!(!super::matches_library(&source));
    Ok(())
}

#[test]
fn an_authored_motif_or_tint_keeps_the_wing_slot_visible() -> Result<(), Box<dyn Error>> {
    for changed in [
        blank().texture("TexSlot1", "marking_diff.tif"),
        blank().layer("Paint", "1"),
        blank().diffuse([1.0, 0.9, 0.9]),
        blank().emissive([1.0; 3]),
        blank().string_gen_mask("%VERTCOLORS"),
        blank().public_param("DecalDiffuseOpacity", "1"),
        blank().surface_type("metal_dense"),
    ] {
        assert!(!super::matches_library(&library(changed)?));
    }
    Ok(())
}
