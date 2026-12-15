// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_model::{CompanionError, CompanionPath, MaterialLibrary, MaterialStatus};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{LIBRARY, PANEL, TRIM, TRIM_FLAGS};
use crate::display_material;

fn library() -> Result<MaterialLibrary, Box<dyn Error>> {
    let mut entries = vec![TestMtlMaterial::new("other"); usize::from(PANEL) + 1];
    entries[usize::from(TRIM)] = TestMtlMaterial::new("trim_Unused")
        .flags(TRIM_FLAGS)
        .string_gen_mask("%VERTCOLORS")
        .diffuse([1.0; 3]);
    entries[usize::from(PANEL)] = TestMtlMaterial::new("Panel_Dark_Grey")
        .shader("HardSurface")
        .surface_type("plastic_hollow")
        .texture("TexSlot1", "panel_diff.tif")
        .texture("TexSlot3", "panel_ddna.tif")
        .layer("Primary", "0")
        .layer("Wear", "0");
    Ok(MaterialLibrary::parse(
        LIBRARY,
        &TestMtl::multi(&entries).cryxml(),
    )?)
}

#[test]
fn flat_panel_colour_requires_the_neutral_plastic_tile() -> Result<(), Box<dyn Error>> {
    let source = TestMtl::single(
        &TestMtlMaterial::new("Panel_Dark_Grey")
            .shader("HardSurface")
            .surface_type("plastic_hollow")
            .diffuse([0.125; 3])
            .texture("TexSlot1", "panel_diff.tif")
            .texture("TexSlot3", "panel_ddna.tif")
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/plastic.mtl"),
                ("PaletteTint", "0"),
            ])
            .layer("Wear", "0"),
    )
    .cryxml();
    let tile = TestMtl::single(
        &TestMtlMaterial::new("plastic")
            .shader("Layer")
            .diffuse([1.0; 3])
            .specular([0.15; 3])
            .texture("TexSlot1", super::PLASTIC_TILE),
    )
    .cryxml();
    let mut files = |path: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(match path {
            CompanionPath::Material(LIBRARY) => Some(source.clone()),
            CompanionPath::Material("layers/plastic") => Some(tile.clone()),
            _ => None,
        })
    };
    let MaterialStatus::Loaded(mut library) = MaterialStatus::load(Some(LIBRARY), &mut files)
    else {
        return Err("panel library".into());
    };
    let panel = library.materials.first_mut().ok_or("panel")?;
    let colour = |m: &p4kx_model::Material| crate::base_colour_factor(m).map(f32::to_bits);
    assert_eq!(colour(panel), panel.diffuse.map(f32::to_bits));
    panel.layers[0].surface.as_mut().ok_or("plastic")?.textures[0].file =
        "other_diff.tif".to_owned();
    assert_eq!(colour(panel), [1.0_f32.to_bits(); 3]);
    Ok(())
}

#[test]
fn airlock_trim_needs_an_unpainted_slot_and_an_opaque_panel() -> Result<(), Box<dyn Error>> {
    let mut source = library()?;
    assert!(super::matches_library(&source));
    assert!(display_material::display_needs_geometry(&source, TRIM));
    assert!(!display_material::display_needs_geometry(&source, PANEL));
    source.materials[usize::from(TRIM)].diffuse[0] = 0.5;
    assert!(!super::matches_library(&source), "authored colour");
    source.materials[usize::from(TRIM)].diffuse[0] = 1.0;
    source.materials[usize::from(PANEL)].opacity = 0.5;
    assert!(!super::matches_library(&source), "translucent panel");
    source.materials[usize::from(PANEL)].opacity = 1.0;
    source.path = "other".to_owned();
    assert!(!super::matches_library(&source), "unrelated library");
    Ok(())
}
