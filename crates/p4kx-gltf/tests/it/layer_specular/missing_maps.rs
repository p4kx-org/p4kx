// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart, TextureLoadError, layered_base_texture};
use p4kx_model::{MaterialStatus, Transform};
use p4kx_testkit::{TestMtl, TestMtlMaterial};

use super::{
    DIFFUSE, DIFFUSE_PIXEL, NAME, ORIGINAL_SPECULAR, REFLECTED_PIXEL, SPECULAR, cube_materials,
};
use crate::layer_textures::{status, uniform};
use crate::scene_support::{TestResult, read_cube, write};
use crate::textures::support::{Stub, material, textured};

fn panels(specular: [f32; 3]) -> MaterialStatus {
    let parent = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%SECONDARY_LAYER%USE_SPECULAR_MAPS")
        .public_param("WearBlendBase", "0.62")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/base.mtl"),
            ("TintColor", "0.25,0.5,0.75"),
        ])
        .layer_with(&[
            ("Name", "Secondary"),
            ("Path", "layers/trim.mtl"),
            ("TintColor", "0.97,0.63,0.43"),
        ]);
    let base = TestMtlMaterial::new("base")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular([0.038; 3]);
    let trim = TestMtlMaterial::new("trim")
        .shader("Layer")
        .diffuse([1.0; 3])
        .specular(specular)
        .texture("TexSlot1", DIFFUSE)
        .texture("TexSlot6", ORIGINAL_SPECULAR);
    status(
        &cube_materials(parent),
        vec![
            ("layers/base", TestMtl::single(&base).cryxml()),
            ("layers/trim", TestMtl::single(&trim).cryxml()),
        ],
    )
}

#[test]
fn glb_uses_intact_paint_only_for_two_failed_wear_maps() -> TestResult {
    let panel = panels([1.0; 3]);
    let model = read_cube()?;
    let mut scene = Scene::new();
    scene.push(
        SceneNode::new("plate", None, Transform::IDENTITY)
            .with_part(ScenePart::new(&model, &panel)),
    )?;
    let failed = Stub::default().sized();
    let oversized = Stub::default().sized().sized_as(SPECULAR, (16_384, 16_384));
    for (options, loader, intact) in [
        (textured(), &failed, true),
        (textured(), &oversized, false),
        (GlbOptions::default(), &failed, false),
    ] {
        let (glb, _) = write(&scene, &options, loader)?;
        let slot = material(&glb, NAME)?;
        let pbr = slot.pbr_metallic_roughness();
        let base = pbr.base_color_factor();
        assert_eq!(
            base.map(f32::to_bits) == [0.25_f32, 0.5, 0.75, 1.0].map(f32::to_bits),
            intact,
            "primary tint {base:?}"
        );
        if intact {
            assert!(
                pbr.metallic_factor() < f32::EPSILON,
                "the solid paint is dielectric"
            );
        }
    }
    Ok(())
}

#[test]
fn failed_neutral_secondary_maps_leave_the_intact_primary_tint() -> TestResult {
    let panel = panels([1.0; 3]);
    let material = panel
        .library()
        .and_then(|lib| lib.materials.get(1))
        .ok_or("panel")?;
    let loader = Stub::default().sized();
    let texture = layered_base_texture(material, &loader, 2).ok_or("intact primary tint")?;
    assert_eq!(
        texture.image.pixels(),
        [137, 188, 225, 255],
        "sRGB primary tint"
    );
    assert_eq!(
        loader.calls().len(),
        1,
        "failed specular header needs no decode"
    );
    let unreadable = Stub::default()
        .sized()
        .sized_as(SPECULAR, (2, 2))
        .failing(SPECULAR, TextureLoadError::Unreadable("failed read".into()));
    let image = layered_base_texture(material, &unreadable, 2).ok_or("intact primary tint")?;
    assert_eq!(
        image.image.pixels(),
        texture.image.pixels(),
        "decode and header failures agree"
    );
    Ok(())
}

#[test]
fn a_surviving_map_or_a_budget_refusal_is_not_a_missing_layer() -> TestResult {
    let panel = panels([1.0; 3]);
    let material = panel
        .library()
        .and_then(|lib| lib.materials.get(1))
        .ok_or("panel")?;
    for (path, pixel) in [(SPECULAR, REFLECTED_PIXEL), (DIFFUSE, DIFFUSE_PIXEL)] {
        let loader = Stub::default().sized().with(path, &uniform(pixel)?);
        let texture = layered_base_texture(material, &loader, 2).ok_or("sampled colour")?;
        assert_eq!(
            texture.image.width(),
            2,
            "the image at {path} still sizes the blend"
        );
    }
    let too_large = Stub::default().sized().sized_as(SPECULAR, (16_384, 16_384));
    assert!(
        layered_base_texture(material, &too_large, 2).is_none(),
        "specular budget"
    );
    let coloured = panels([0.25, 0.5, 0.75]);
    let material = coloured
        .library()
        .and_then(|lib| lib.materials.get(1))
        .ok_or("coloured")?;
    assert!(
        layered_base_texture(material, &Stub::default().sized(), 2).is_none(),
        "authored non-neutral material keeps the normal colour fallback"
    );
    Ok(())
}
