// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_gltf::{GlbOptions, Scene, SceneNode, ScenePart, TextureLoadError, layered_base_texture};
use p4kx_model::{MaterialStatus, Model, Transform};
use p4kx_testkit::gltf::{Primitive, Semantic};
use p4kx_testkit::{TestModel, TestMtl, TestMtlMaterial};

use super::{
    DIFFUSE, DIFFUSE_PIXEL, NAME, ORIGINAL_SPECULAR, REFLECTED_PIXEL, SPECULAR, cube_materials,
};
use crate::layer_textures::{status, uniform};
use crate::scene_support::{TestResult, read_cube, write};
use crate::textures::support::{self, Stub, material, textured};

const PAINT_NORMAL: &str = "objects/test/paint_ddna.dds";

fn plate<'a>(
    model: &'a Model,
    panel: &'a MaterialStatus,
) -> Result<Scene<'a>, Box<dyn std::error::Error>> {
    let mut scene = Scene::new();
    scene.push(
        SceneNode::new("plate", None, Transform::IDENTITY).with_part(ScenePart::new(model, panel)),
    )?;
    Ok(scene)
}

fn painted_panel() -> MaterialStatus {
    panels_with_base(
        [1.0; 3],
        TestMtlMaterial::new("base").texture("TexSlot2", PAINT_NORMAL),
    )
}

fn panels(specular: [f32; 3]) -> MaterialStatus {
    panels_with_base(specular, TestMtlMaterial::new("base"))
}

fn panels_with_base(specular: [f32; 3], base: TestMtlMaterial) -> MaterialStatus {
    let parent = TestMtlMaterial::new(NAME)
        .shader("HardSurface")
        .string_gen_mask("%SECONDARY_LAYER%USE_SPECULAR_MAPS")
        .public_param("WearBlendBase", "0.62")
        .layer_with(&[
            ("Name", "Primary"),
            ("Path", "layers/base.mtl"),
            ("TintColor", "0.25,0.5,0.75"),
            ("GlossMult", "0.8"),
        ])
        .layer_with(&[
            ("Name", "Secondary"),
            ("Path", "layers/trim.mtl"),
            ("TintColor", "0.97,0.63,0.43"),
            ("GlossMult", "0.1"),
        ]);
    let base = base.shader("Layer").diffuse([1.0; 3]).specular([0.038; 3]);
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
    let scene = plate(&model, &panel)?;
    let failed = Stub::default().sized();
    let oversized = Stub::default().sized().sized_as(SPECULAR, (16_384, 16_384));
    let surviving = Stub::default()
        .sized()
        .with(SPECULAR, &uniform(REFLECTED_PIXEL)?);
    for (options, loader, intact) in [
        (
            GlbOptions::default().with_colour_samples(),
            &surviving,
            false,
        ),
        (textured(), &failed, true),
        (textured(), &oversized, false),
        (GlbOptions::default().with_colour_samples(), &failed, true),
        (
            GlbOptions::default().with_colour_samples(),
            &oversized,
            false,
        ),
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

fn split_wear() -> Result<Model, Box<dyn std::error::Error>> {
    with_split_wear(read_cube()?)
}

fn with_split_wear(mut model: Model) -> Result<Model, Box<dyn std::error::Error>> {
    let mesh = model
        .lods
        .first_mut()
        .and_then(|lod| lod.meshes.first_mut())
        .ok_or("cube mesh")?;
    let [caps, sides] = mesh.submeshes.as_mut_slice() else {
        return Err("expected two cube submeshes".into());
    };
    sides.material_id = caps.material_id;
    let first = sides.first_index;
    let vertex = *mesh.indices.get(first).ok_or("side index")?;
    let mut colours = vec![[u8::MAX, 0, 0, u8::MAX]; mesh.positions.len()];
    colours.get_mut(vertex as usize).ok_or("side vertex")?[0] -= 1;
    mesh.colours = Some(colours);
    Ok(model)
}

fn assert_unmapped_caps(caps: &Primitive<'_>) {
    let material = caps.material();
    let paint = material.pbr_metallic_roughness();
    assert!(
        caps.get(&Semantic::TexCoords(0)).is_none(),
        "unusable UVs must be omitted"
    );
    assert!(
        paint.base_color_texture().is_none(),
        "unmapped caps cannot sample a colour map"
    );
    assert!(
        paint.metallic_roughness_texture().is_none(),
        "unmapped caps cannot sample a finish map"
    );
    assert_eq!(
        paint.base_color_factor().map(f32::to_bits),
        [0.25_f32, 0.5, 0.75, 1.0].map(f32::to_bits),
        "unworn caps must keep their solid primary paint"
    );
    assert!(
        (paint.roughness_factor() - 0.6).abs() < 1e-6,
        "unworn caps must keep primary roughness"
    );
    assert!(
        paint.metallic_factor() < f32::EPSILON,
        "the intact paint is dielectric"
    );
}

#[test]
fn textured_paint_without_primary_uvs_keeps_the_unworn_finish() -> TestResult {
    let mut model = split_wear()?;
    model.lods[0].meshes[0].uvs.clear();
    let panel = panels([1.0; 3]);
    let scene = plate(&model, &panel)?;
    let loader = Stub::default();
    let (glb, _) = write(&scene, &textured(), &loader)?;
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    assert_unmapped_caps(&primitives.next().ok_or("missing caps")?);
    let sides = primitives.next().ok_or("missing sides")?.material();
    let mixed = sides.pbr_metallic_roughness().roughness_factor();
    assert!((mixed - 0.817).abs() < 1e-6, "mixed sides yielded {mixed}");
    assert!(loader.calls().is_empty(), "neither range has usable UVs");
    Ok(())
}

#[test]
fn textured_paint_with_repaired_cap_uvs_keeps_the_sides_mapped() -> TestResult {
    let cube = TestModel::cube().with_uv(0, [f32::NAN, 0.0]);
    let model = with_split_wear(crate::rig::piece_model(&cube)?)?;
    let panel = panels([1.0; 3]);
    let scene = plate(&model, &panel)?;
    let loader = Stub::default()
        .sized()
        .with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)
        .with(SPECULAR, &uniform(REFLECTED_PIXEL)?);
    let (glb, _) = write(&scene, &textured(), &loader)?;
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    assert_unmapped_caps(&primitives.next().ok_or("missing caps")?);
    let sides = primitives.next().ok_or("missing sides")?;
    assert!(
        sides.get(&Semantic::TexCoords(0)).is_some(),
        "valid side UVs must survive"
    );
    let material = sides.material();
    let mixed = material.pbr_metallic_roughness();
    assert!(
        mixed.base_color_texture().is_some(),
        "mapped sides lost wear"
    );
    Ok(())
}

#[test]
fn flat_paint_uses_primary_roughness_only_for_unworn_vertices() -> TestResult {
    let panel = panels([1.0; 3]);
    let model = split_wear()?;
    let scene = plate(&model, &panel)?;
    let loader = Stub::default().sized();
    for options in [
        GlbOptions::default(),
        GlbOptions::default().with_colour_samples(),
    ] {
        let (glb, _) = write(&scene, &options, &loader)?;
        let mut factors = glb
            .document
            .meshes()
            .flat_map(|mesh| mesh.primitives())
            .map(|p| p.material().pbr_metallic_roughness().roughness_factor());
        let caps = factors.next().ok_or("missing caps")?;
        let sides = factors.next().ok_or("missing sides")?;
        assert!((caps - 0.6).abs() < 1e-6, "unworn {options:?}: {caps}");
        assert!((sides - 0.817).abs() < 1e-6, "mixed {options:?}: {sides}");
    }
    Ok(())
}

#[test]
fn unworn_paint_keeps_primary_smoothness_when_both_trim_maps_fail() -> TestResult {
    let panel = painted_panel();
    let model = split_wear()?;
    let scene = plate(&model, &panel)?;
    let loader = Stub::default()
        .sized()
        .with(PAINT_NORMAL, &uniform([128, 128, 255, 170])?);
    let (glb, _) = write(&scene, &textured(), &loader)?;
    let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
    let intact = primitives.next().ok_or("missing caps")?.material();
    let roughness = support::packed_image(&glb, &intact)?;
    assert_eq!(
        roughness.pixel(0, 0),
        Some([255, 119, 255, 255]),
        "the green channel retains the primary DDNA finish"
    );
    let mixed = primitives.next().ok_or("missing sides")?.material();
    assert!(
        mixed
            .pbr_metallic_roughness()
            .metallic_roughness_texture()
            .is_none(),
        "one worn vertex prevents the slot from sharing the caps' finish"
    );
    Ok(())
}

#[test]
fn missing_primary_alpha_or_surviving_trim_keeps_one_shared_finish() -> TestResult {
    let panel = painted_panel();
    let model = split_wear()?;
    let scene = plate(&model, &panel)?;
    let normal = uniform([128, 128, 255, 170])?;
    let no_gloss = support::texture([128, 128, 255, 255], false)?;
    let basic = || Stub::default().sized().with(PAINT_NORMAL, &normal);
    for (options, loader) in [
        (
            textured(),
            Stub::default().sized().with(PAINT_NORMAL, &no_gloss),
        ),
        (textured(), basic().with(DIFFUSE, &uniform(DIFFUSE_PIXEL)?)),
        (textured(), basic().sized_as(SPECULAR, (16_384, 16_384))),
        (textured().without_vertex_colours(), basic()),
        (textured().with_layer_vertex_colours(), basic()),
    ] {
        let (glb, _) = write(&scene, &options, &loader)?;
        let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
        let caps = primitives.next().ok_or("missing caps")?.material();
        let sides = primitives.next().ok_or("missing sides")?.material();
        assert_eq!(
            caps.index(),
            sides.index(),
            "a primary finish needs vertex and source evidence"
        );
        assert!(
            caps.pbr_metallic_roughness()
                .metallic_roughness_texture()
                .is_none(),
            "a primary-only finish cannot be inferred"
        );
    }
    Ok(())
}

#[test]
fn unworn_vertices_select_paint_per_primitive_in_a_shared_slot() -> TestResult {
    let panel = panels([1.0; 3]);
    let model = split_wear()?;
    let scene = plate(&model, &panel)?;
    let loader = Stub::default();
    for (options, expected) in [
        (GlbOptions::default(), [true, false]),
        (GlbOptions::default().without_vertex_colours(), [false; 2]),
        (
            GlbOptions::default().with_layer_vertex_colours(),
            [false; 2],
        ),
    ] {
        let (glb, _) = write(&scene, &options, &loader)?;
        let mut primitives = glb.document.meshes().flat_map(|mesh| mesh.primitives());
        for intact in expected {
            let primitive = primitives.next().ok_or("missing primitive")?;
            let base = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_factor();
            assert_eq!(
                base.map(f32::to_bits) == [0.25_f32, 0.5, 0.75, 1.0].map(f32::to_bits),
                intact,
                "{options:?} yielded {base:?}"
            );
        }
    }
    assert!(
        loader.calls().is_empty(),
        "plain colours need no image reads"
    );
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
