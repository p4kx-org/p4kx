// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_extraction::{Archive, OpenOptions};
use p4kx_testkit::test_key;

use super::{fixture_with_materials, validate_material, write_glow_fixture};
use crate::support::TestResult;

#[test]
fn layered_macro_emission_preserves_the_preview_and_its_source() -> TestResult {
    let library = br#"<Material><SubMaterials><Material/><Material Shader="Illum" MtlFlags="1024"/>
        <Material Shader="HardSurface" StringGenMask="%MACRO_EMISSIVE_MAP" Glow="2" Emissive="0.2,0.4,0.8">
        <Textures><Texture Map="TexSlot14" File="objects/test/emission.dds"/></Textures>
        <PublicParams EmissiveTiling="2"/>
        <MatLayers><Layer Name="Panel" Path="layers/panel.mtl"/></MatLayers>
        </Material></SubMaterials></Material>"#;
    let fixture = fixture_with_materials(&["Glow"], library)?;
    let archive = Archive::open_with(fixture.path, OpenOptions::new().key(Some(test_key())))?;
    let out = tempfile::tempdir()?;
    let package = out.path().join("scene");
    write_glow_fixture(&archive, &package)?;
    validate_material(&fs::read(package.join("scene.json"))?)
}
