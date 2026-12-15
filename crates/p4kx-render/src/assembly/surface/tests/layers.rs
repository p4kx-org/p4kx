// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::model::{CompanionError, CompanionPath, MaterialStatus};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use crate::assembly::surface::{LAYERED_PREFIX, surface_of};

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
    let library = TestMtl::multi(&[hull]).cryxml();
    let mut companions = move |path: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(match path {
            CompanionPath::Material("objects/test/hull") => Some(library.clone()),
            CompanionPath::Material("layers/a") => Some(layer.clone()),
            _ => None,
        })
    };
    let status = MaterialStatus::load(Some("objects/test/hull"), &mut companions);
    let material = status
        .library()
        .and_then(|library| library.materials.first())
        .expect("the hull");

    let colours = surface_of(material, ModelMaterials::Colours).expect("a surface");
    let textures = surface_of(material, ModelMaterials::Textures).expect("a surface");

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
