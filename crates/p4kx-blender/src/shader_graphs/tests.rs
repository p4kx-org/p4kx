// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::MaterialLibrary;

use super::{authored_layers, shader_mask, tables};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn description(xml: &str) -> Result<crate::MaterialDescription> {
    let lib = MaterialLibrary::parse("test", xml.as_bytes())?;
    let material = lib.materials.first().ok_or("missing test material")?;
    Ok(crate::describe::describe(
        "x".into(),
        "test",
        Some(0),
        material,
        None,
    ))
}

#[test]
fn empty_layer_entries_allow_defaults_and_wear_copies() -> Result {
    let desc = description(
        r#"<Material Shader="LayerBlend_V2"><MatLayers>
        <Layer Name="BaseLayer1" Path="" Submtl=""/>
        <Layer Name="BaseLayer2" Path="" Submtl="Light"/>
        <Layer Name="BaseLayer3" Path="missing.mtl"/>
        <Layer Name="WearLayer1" Path=""/>
    </MatLayers></Material>"#,
    )?;
    let names: Vec<_> = authored_layers(&desc).map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["BaseLayer2", "BaseLayer3"]);
    Ok(())
}

#[test]
fn only_an_explicit_zero_without_a_height_map_disables_parallax() -> Result {
    let table = tables()?
        .into_iter()
        .find(|t| t.family == "Illum")
        .ok_or("no Illum table")?;
    for (scale, file, enabled) in [
        ("0", "", false),
        ("0", "height.tif", true),
        ("0.2", "", true),
        ("", "", true),
    ] {
        let desc = description(&format!(
            r#"<Material Shader="Illum" StringGenMask="%NORMAL_MAP%PARALLAX_OCCLUSION_MAPPING">
            <Textures><Texture Map="TexSlot8" File="{file}"/></Textures>
            <PublicParams PomDisplacement="{scale}"/>
        </Material>"#
        ))?;
        let flags = shader_mask(&desc, &table);
        assert!(flags.iter().any(|f| f == "NORMAL_MAP"));
        assert_eq!(
            flags.iter().any(|f| f == "PARALLAX_OCCLUSION_MAPPING"),
            enabled
        );
    }
    Ok(())
}
