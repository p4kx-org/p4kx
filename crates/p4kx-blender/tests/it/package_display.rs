// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_extraction::{Archive, OpenOptions};
use p4kx_testkit::test_key;
use serde_json::Value;

use super::{TestResult, fixture_with_materials, write_glow_fixture};

#[test]
fn the_display_motif_uses_the_colour_rendition_of_its_image() -> TestResult {
    let library=br#"<Material><SubMaterials><Material/><Material Shader="Illum" MtlFlags="1024"/>
        <Material Shader="DisplayScreen" StringGenMask="%EMISSIVE_MAP" Glow="0.1" Emissive="1,1,1" Diffuse="1,1,1">
            <Textures><Texture Map="TexSlot9" File="objects/test/emission.dds"/></Textures>
            <PublicParams BackColour="0.01,0.01,0.01"/>
        </Material></SubMaterials></Material>"#;
    let fixture = fixture_with_materials(&["Glow"], library)?;
    let archive = Archive::open_with(fixture.path, OpenOptions::new().key(Some(test_key())))?;
    let out = tempfile::tempdir()?;
    let package = out.path().join("scene");
    write_glow_fixture(&archive, &package)?;
    let manifest: Value = serde_json::from_slice(&fs::read(package.join("scene.json"))?)?;
    let id = manifest["materials"]
        .as_array()
        .ok_or("materials")?
        .iter()
        .find(|row| row["shader"] == "DisplayScreen")
        .and_then(|row| row.pointer("/textures/0/texture"))
        .and_then(Value::as_str)
        .ok_or("display texture")?;
    let texture = manifest["textures"]
        .as_array()
        .ok_or("textures")?
        .iter()
        .find(|row| row["id"] == id)
        .ok_or("image")?;
    assert_eq!(texture["encoding"], "linear_colour");
    assert_eq!(texture["source_rendition"], "colour");
    Ok(())
}
