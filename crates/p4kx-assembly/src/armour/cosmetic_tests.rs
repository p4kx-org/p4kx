// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_character::{
    ColorParam, FloatParam, Guid, Label, Material as Choice, SubMaterial, Texture, lowered_hash,
    name_hash,
};

use super::Look;
use super::tests::library;

const SKIN: &str = r#"<Material><SubMaterials>
  <Material Name="face" Shader="HumanSkin_V2" StringGenMask="%NORMAL_MAP">
    <Textures><Texture Map="TexSlot9" File="old.tif" TexType="0"/></Textures>
    <PublicParams TattooAge="1"/>
  </Material>
  <Material Name="limbs" Shader="HumanSkin_V2"/>
</SubMaterials></Material>"#;

fn scalar(name: &str, value: f32) -> FloatParam {
    FloatParam {
        name: name_hash(name),
        label: Label,
        value,
    }
}

fn choice() -> Choice {
    Choice {
        attachment: 1,
        label: Label,
        base_material: Guid::default(),
        flags: 0,
        sub_materials: vec![SubMaterial {
            name: lowered_hash("face"),
            label: Label,
            textures: [4, 8, 9, 12, 13, 14]
                .map(|slot| Texture {
                    slot,
                    texture: Guid::from_stored([slot; 16]),
                })
                .to_vec(),
            floats: vec![
                scalar("TattooAge", 0.25),
                scalar("TattooHueRotation", -0.75),
                scalar("Makeup1OpacityG", 0.5),
                scalar("Makeup1Opacity", 0.25),
                scalar("FrecklesOpacity", f32::NAN),
            ],
            colors: vec![
                ColorParam {
                    name: 0xe323_0e2f,
                    label: Label,
                    rgba: [255, 0, 0, 255],
                },
                ColorParam {
                    name: name_hash("TattooOffsetU"),
                    label: Label,
                    rgba: (-1_i32).to_le_bytes(),
                },
                ColorParam {
                    name: name_hash("Makeup2NumTilesV"),
                    label: Label,
                    rgba: 4_i32.to_le_bytes(),
                },
            ],
        }],
    }
}

#[test]
fn cosmetics_preserve_slot_modifiers_and_decode_signed_tiles_and_channel_overrides() {
    let choice = choice();
    let mut look = Look::new(&choice).observed_at(3);
    for texture in &choice.sub_materials[0].textures {
        assert!(look.bind_texture(texture, format!("{}.tif", texture.slot)));
    }
    let original = library(SKIN);
    let decorated = look.apply_observed(&original).expect("texture-only choice");
    let materials = &decorated.status.library().expect("library").materials;
    let face = &materials[0];
    assert_eq!(face.string_gen_mask, "%NORMAL_MAP%CUSTOMISATION_ADVANCED");
    assert_eq!(face.textures.len(), 6);
    for slot in [5, 9, 10, 13, 14, 15] {
        assert!(face.textures.iter().any(|t| t.map == format!("TexSlot{slot}") && t.file == format!("{}.tif", slot-1)));
    }
    assert_eq!(face.textures[0].attributes[0].0, "TexType");
    assert_eq!(face.public_param("Makeup1DiffuseG"), Some([1.0, 0.0, 0.0]));
    for (name, value) in [
        ("TattooAge", 0.25),
        ("TattooHueRotation", -0.75),
        ("TattooOffsetU", -1.0),
        ("Makeup2NumTilesV", 4.0),
        ("Makeup1OpacityR", 0.25),
        ("Makeup1OpacityG", 0.5),
        ("Makeup1OpacityB", 0.25),
    ] {
        assert_eq!(face.public_param(name).expect("scalar")[0], value);
    }
    assert_eq!(face.public_param("FrecklesOpacity"), None);
    assert_eq!(
        materials[1],
        original.library().expect("library").materials[1]
    );
    assert_eq!(decorated.fields.len(), 1);
    assert!(decorated.fields[&0].iter().any(|field| matches!(field,
        p4kx_extraction::SourceLocation::Subresource {field, ..} if field == "/character/materials/3/sub_materials/0/textures/1/texture")));
}

#[test]
fn unresolved_textures_and_reserved_slots_leave_the_base_material_intact() {
    let mut look = Look::new(&choice());
    assert!(!look.bind_texture(
        &Texture {
            slot: 0,
            texture: Guid::default()
        },
        "diff.tif".to_owned()
    ));
    assert!(look.apply(&library(SKIN)).is_none());
}
