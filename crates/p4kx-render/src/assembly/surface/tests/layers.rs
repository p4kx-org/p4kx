// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::{
    CompanionError, CompanionPath, MaterialStatus, TintEntry, TintPalette,
};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use crate::assembly::surface::{self, LAYERED_PREFIX};

fn layered_hull(hull: TestMtlMaterial, layer: Vec<u8>) -> MaterialStatus {
    let mut library = Some(TestMtl::multi(&[hull]).cryxml());
    let mut layer = Some(layer);
    let mut companions = move |path: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(match path {
            CompanionPath::Material("objects/test/hull") => library.take(),
            CompanionPath::Material("layers/a") => layer.take(),
            _ => None,
        })
    };
    MaterialStatus::load(Some("objects/test/hull"), &mut companions)
}

#[test]
fn flat_palette_coats_use_only_an_opaque_macro_map() {
    let entry = TintEntry {
        tint: [0.5; 3],
        specular: [0.04; 3],
        glossiness: 128.0,
    };
    let palette = TintPalette::new("paint", [entry; 3], [1.0; 3]);
    let coat = TestMtl::single(
        &TestMtlMaterial::new("paint")
            .shader("Layer")
            .diffuse([1.0; 3]),
    );
    let path = "objects/test/shade_diff.dds";
    let macro_map = "%MACRO_AO_MAP";
    for (flags, file, cutoff, expected) in [
        (macro_map, path, 0.0, Some(path)),
        ("", path, 0.0, None),
        (macro_map, path, 0.5, None),
        (macro_map, "objects/test/panel_atlas_diff.dds", 0.0, None),
        ("%MACRO_AO_MAP%STENCIL_MAP", path, 0.0, None),
    ] {
        let hull = TestMtlMaterial::new("hull")
            .shader("HardSurface")
            .string_gen_mask(flags)
            .alpha_test(cutoff)
            .texture("TexSlot1", file)
            .layer_with(&[
                ("Name", "Primary"),
                ("Path", "layers/a.mtl"),
                ("PaletteTint", "1"),
            ]);
        let status = layered_hull(hull, coat.cryxml());
        let material = status
            .library()
            .and_then(|lib| lib.material(0))
            .expect("hull");
        let paint = palette.apply(material).expect("palette entry");
        let colours = surface::surface_of(&paint, ModelMaterials::Colours).expect("coat");
        assert_eq!(
            colours.texture.as_deref(),
            expected,
            "{flags} {file} {cutoff}"
        );
        if expected.is_some() {
            let textured = surface::surface_of(&paint, ModelMaterials::Textures).expect("texture");
            assert_eq!(textured.texture, colours.texture);
            assert_eq!(
                colours.sampled_colour([0.25; 3]),
                [0.125, 0.125, 0.125, 0.04]
            );
            assert_eq!(colours.draw_colour(None), textured.draw_colour(Some(0)));
        }
    }
}

#[test]
fn a_layered_material_in_the_textures_mode_is_drawn_with_its_blended_image() {
    let layer = TestMtl::single(
        &TestMtlMaterial::new("layer")
            .shader("Layer")
            .diffuse([1.0; 3])
            .texture("TexSlot1", "Objects/Test/a_diff.tif"),
    )
    .cryxml();
    let hull = TestMtlMaterial::new("hull")
        .shader("HardSurface")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/a.mtl"),
            ("TintColor", "0.5,0.5,0.5"),
        ]);
    let status = layered_hull(hull, layer);
    let material = status
        .library()
        .and_then(|library| library.materials.first())
        .expect("the hull");

    let colours = surface::surface_of(material, ModelMaterials::Colours).expect("a surface");
    let textures = surface::surface_of(material, ModelMaterials::Textures).expect("a surface");

    assert_eq!(colours.texture, textures.texture);
    assert!(colours.layered.is_some());
    assert_eq!(colours.colour, [0.5, 0.5, 0.5, 1.0]);
    assert!(
        textures
            .texture
            .as_deref()
            .is_some_and(|key| key.starts_with(LAYERED_PREFIX))
    );
    assert_eq!(
        textures.draw_colour(Some(0)),
        [1.0, 1.0, 1.0, 1.0],
        "the colours are in the image"
    );
    assert!(textures.layered.is_some());
}
