// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::Material;
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{ArchiveBuilder, TestEntry, TestMtl, TestMtlMaterial};

use super::{Samples, TestResult};
use crate::assembly::{AssemblyScene, Item};

const DEFAULT: &[u8] = br#"<Material Shader="Illum" Diffuse="0.25,0.5,0.125"/>"#;
const COLOUR: [f32; 4] = [0.25, 0.5, 0.125, 1.0];
const SPARSE: &[u8] = br#"<Material><SubMaterials><Material/><Empty/>
    <Material Shader="Illum" Diffuse="0.75,0.25,0.5"/>
</SubMaterials></Material>"#;

fn ship(library: Option<&[u8]>, default: Option<&[u8]>) -> ArchiveBuilder {
    let mut builder = super::without_ship_library();
    if let Some(bytes) = library {
        builder = builder.entry(TestEntry::stored(r"Data\objects\test\ship.mtl", bytes));
    }
    if let Some(bytes) = default {
        builder = builder.entry(TestEntry::stored(
            "Data/Materials/material_default.mtl",
            bytes,
        ));
    }
    builder
}

fn hull(scene: &AssemblyScene) -> &[Item] {
    let range = &scene.draws.first().expect("ship hull").items;
    &scene.items[range.start as usize..range.end as usize]
}

#[test]
fn a_white_detail_keeps_its_colour_next_to_a_mapped_white_multiplier() -> TestResult {
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        TestMtlMaterial::new("wheel")
            .shader("Illum")
            .diffuse([1.0; 3])
            .texture("TexSlot1", "objects/test/rubber_diff.tif"),
        TestMtlMaterial::new("marking")
            .shader("Illum")
            .diffuse([1.0; 3]),
    ]);
    let archive = super::without_ship_library().entry(TestEntry::stored(
        "Data/Objects/Test/ship.mtl",
        library.cryxml(),
    ));
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let scene = super::build(&archive, mode, &Samples::default())?;
        let [wheel, marking] = hull(&scene) else {
            return Err("both wheel and marking must remain visible".into());
        };
        assert_eq!(marking.colour, [1.0; 4], "authored white in {mode:?}");
        assert_eq!(marking.library_slot, Some(2));
        assert_eq!(wheel.library_slot, Some(1));
        match mode {
            ModelMaterials::Colours => assert_eq!(wheel.colour[1], 0.0, "green sample"),
            ModelMaterials::Textures => {
                assert_eq!(scene.groups[wheel.group as usize].texture, Some(0));
                assert_eq!(scene.groups[marking.group as usize].texture, None);
            }
        }
    }
    Ok(())
}

#[test]
fn archive_default_fills_only_empty_or_missing_slots() -> TestResult {
    let hidden = br#"<Material><SubMaterials><Material/><Material Shader="NoDraw"/>
        </SubMaterials></Material>"#;
    for mode in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let samples = Samples::default();
        let scene = super::build(&ship(Some(SPARSE), Some(DEFAULT)), mode, &samples)?;
        let [caps, sides] = hull(&scene) else {
            return Err("expected two hull ranges".into());
        };
        assert_eq!(caps.colour, COLOUR, "empty authored slot in {mode:?}");
        assert_eq!(caps.library_slot, None, "archive material has no hull slot");
        assert_eq!(sides.library_slot, Some(2), "authored slot stays in place");
        assert_eq!(sides.colour, [0.75, 0.25, 0.5, 1.0], "authored paint");

        let scene = super::build(&ship(Some(hidden), Some(DEFAULT)), mode, &samples)?;
        let [sides] = hull(&scene) else {
            return Err("the hidden caps must stay suppressed".into());
        };
        assert_eq!(sides.colour, COLOUR, "out-of-range slot in {mode:?}");
        assert_eq!(sides.library_slot, None);
    }
    Ok(())
}

#[test]
fn missing_library_uses_only_a_verified_drawable_default() -> TestResult {
    let [red, green, blue] = Material::engine_default().diffuse;
    let synthetic = [red, green, blue, 1.0];
    let unsupported: &[u8] = br#"<Material Shader="NoDraw"/>"#;
    for (case, default, expected) in [
        ("drawable", Some(DEFAULT), COLOUR),
        ("absent", None, synthetic),
        ("hidden", Some(unsupported), synthetic),
    ] {
        let scene = super::build(
            &ship(None, default),
            ModelMaterials::Colours,
            &Samples::default(),
        )?;
        let items = hull(&scene);
        assert_eq!(items.len(), 2, "the hull keeps both material ranges");
        for item in items {
            assert_eq!(item.colour, expected, "{case} archive default");
            assert_eq!(item.library_slot, None);
        }
    }
    Ok(())
}

#[test]
fn archive_default_texture_supplies_the_sample_and_the_draw_image() -> TestResult {
    let default = br#"<Material Shader="Illum" Diffuse="1,1,1"><Textures>
        <Texture Map="TexSlot1" File="objects/test/rubber_diff.tif"/>
    </Textures></Material>"#;
    let builder = ship(Some(SPARSE), Some(default));
    let samples = Samples::default();
    let colours = super::build(&builder, ModelMaterials::Colours, &samples)?;
    let [red, green, _, alpha] = hull(&colours)[0].colour;
    assert_eq!([red, green, alpha], [0.5, 0.0, 1.0], "sampled archive map");
    let textured = super::build(&builder, ModelMaterials::Textures, &samples)?;
    let [caps, sides] = hull(&textured) else {
        return Err("expected two textured hull ranges".into());
    };
    assert_eq!(textured.texture_count(), 1, "one shared archive image");
    assert_eq!(textured.groups[caps.group as usize].texture, Some(0));
    assert_eq!(textured.groups[sides.group as usize].texture, None);
    Ok(())
}
