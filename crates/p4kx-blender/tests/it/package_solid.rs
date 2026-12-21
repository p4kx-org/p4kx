// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Solid viewport colours on indexed package meshes.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use p4kx_assembly::ArchiveModels;
use p4kx_blender::{Manifest, PackageInfo};
use p4kx_extraction::Archive;
use p4kx_gltf::{LoadedTexture, TextureLoadError, TextureLoader};
use p4kx_testkit::gltf::Semantic;
use p4kx_testkit::{
    CUBE_CAPS_MATERIAL, CUBE_SIDES_MATERIAL, CheckedGlb, DataForgeBuilder, TestEntity, TestEntry,
    TestModel, TestMtl, TestMtlMaterial, TestSubmesh,
};
use p4kx_texture::RgbaImage;
use serde::Deserialize;

use crate::support::{self, TestResult};

const CLASS: &str = "TEST_SolidPaint";
const CAPS: &str = "objects/test/caps_diff.dds";
const SIDES: &str = "objects/test/sides_diff.dds";
const LINEAR_MID_GREY: f32 = 0.215_860_5;
const CAP_MEAN: [f32; 3] = [0.5, 0.0, LINEAR_MID_GREY];
const SIDE_MEAN: [f32; 3] = [0.0, 0.5, 0.5];

struct Images {
    calls: AtomicUsize,
    missing: Option<&'static str>,
}

impl TextureLoader for Images {
    fn load(&self, path: &str, mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(mip, 0, "use the package mip");
        if self.missing == Some(path) {
            return Err(TextureLoadError::NotFound);
        }
        let pixels = match path {
            CAPS => vec![255, 0, 128, 255, 0, 0, 128, 255],
            SIDES => vec![0, 255, 0, 255, 0, 0, 255, 255],
            _ => return Err(TextureLoadError::NotFound),
        };
        let image = RgbaImage::new(2, 1, pixels)
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(LoadedTexture::new(image, false))
    }
}

fn paint(name: &str, image: &str) -> TestMtlMaterial {
    TestMtlMaterial::new(name)
        .diffuse([1.0; 3])
        .specular([0.0; 3])
        .texture("TexSlot1", image)
}

fn package(model: TestModel, missing: Option<&'static str>) -> Result<CheckedGlb, Box<dyn Error>> {
    package_with_caps(model, missing, paint("caps", CAPS), Vec::new())
}

fn package_with_caps(
    model: TestModel,
    missing: Option<&'static str>,
    caps: TestMtlMaterial,
    mut entries: Vec<TestEntry>,
) -> Result<CheckedGlb, Box<dyn Error>> {
    let ship = TestEntity::new(1, CLASS, "entities/ship.xml")
        .geometry("objects/test/cube.cgf", Some("objects/test/cube"));
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(ship.record())
        .build();
    let library = TestMtl::multi(&[TestMtlMaterial::new("unused"), caps, paint("sides", SIDES)]);
    entries.extend([
        TestEntry::stored("Data/Game2.dcb", database),
        TestEntry::stored("Data/objects/test/cube.cgf", model.single_file().cgf()),
        TestEntry::stored("Data/objects/test/cube.mtl", library.cryxml()),
    ]);
    let fixture = support::fixture(entries)?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = support::assemble(&archive, CLASS)?;
    let images = Images {
        calls: AtomicUsize::new(0),
        missing,
    };
    let dir = tempfile::tempdir()?;
    let folder = dir.path().join("package");
    let summary = p4kx_blender::write_package(
        &assembly,
        &ArchiveModels::new(&archive),
        &images,
        &support::glb_options(0),
        &PackageInfo::default(),
        &folder,
        &support::never,
    )?;
    assert_eq!(
        images.calls.load(Ordering::Relaxed),
        2,
        "one read per image"
    );
    assert_eq!(
        summary.texture_failures,
        usize::from(missing.is_some()),
        "report each missing image once"
    );
    read_mesh(&folder)
}

fn read_mesh(folder: &Path) -> Result<CheckedGlb, Box<dyn Error>> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(folder.join("scene.json"))?)?;
    let cache = manifest.import_cache.as_ref().ok_or("PNG facts")?;
    assert_eq!(
        cache.get("schema"),
        Some(&serde_json::json!(1)),
        "import schema"
    );
    let facts = cache
        .get("textures")
        .and_then(serde_json::Value::as_object)
        .ok_or("texture rows")?;
    for texture in &manifest.textures {
        let row = facts.get(&texture.id).ok_or("facts by texture ID")?;
        assert_eq!(
            row.get("min_alpha"),
            Some(&serde_json::json!(255)),
            "opaque PNG"
        );
        assert_eq!(
            row.get("unused_red"),
            Some(&serde_json::json!(false)),
            "colour input"
        );
    }
    let [mesh] = manifest.meshes.as_slice() else {
        return Err("expected one packaged cube".into());
    };
    let [caps, sides] = mesh.materials.as_slice() else {
        return Err("expected two dense material slots".into());
    };
    assert_eq!(
        (caps.index, sides.index),
        (0, 1),
        "dense indices follow the mesh"
    );
    assert_eq!(
        caps.source_material_ids,
        [CUBE_CAPS_MATERIAL],
        "caps keep the source ID"
    );
    assert_eq!(
        sides.source_material_ids,
        [CUBE_SIDES_MATERIAL],
        "sides keep the source ID"
    );
    Ok(p4kx_testkit::check_glb(&fs::read(
        folder.join(&mesh.file),
    )?)?)
}

#[derive(Deserialize)]
struct Extras {
    p4kx_index: usize,
    p4kx_solid: Option<Swatch>,
}

#[derive(Deserialize)]
struct Swatch {
    colour: [f32; 3],
    factor: [f32; 3],
    metallic: f32,
}

fn check_slots(glb: &CheckedGlb, cap: Option<[f32; 3]>) -> TestResult {
    check_colours(glb, [cap, Some(SIDE_MEAN)], 1e-6)
}

fn check_colours(glb: &CheckedGlb, expected: [Option<[f32; 3]>; 2], tolerance: f32) -> TestResult {
    let materials = glb.document.materials();
    assert_eq!(materials.len(), 2, "shared slots retain one GLB index");
    let slots = materials.zip(expected).enumerate();
    for (index, (material, expected)) in slots {
        let pbr = material.pbr_metallic_roughness();
        assert_eq!(
            pbr.base_color_factor().map(f32::to_bits),
            [1.0_f32.to_bits(); 4],
            "sampled colour must not tint the shader"
        );
        assert_eq!(
            pbr.metallic_factor().to_bits(),
            0.0_f32.to_bits(),
            "paint stays dielectric"
        );
        assert!(
            pbr.base_color_texture().is_none(),
            "package images stay external"
        );
        let raw = material
            .extras()
            .as_ref()
            .ok_or("missing material extras")?;
        let extras: Extras = serde_json::from_str(raw.get())?;
        assert_eq!(extras.p4kx_index, index, "manifest and GLB indices agree");
        let Some(expected) = expected else {
            assert!(
                extras.p4kx_solid.is_none(),
                "no usable image at slot {index}"
            );
            continue;
        };
        let swatch = extras.p4kx_solid.ok_or("missing solid colour")?;
        assert_eq!(
            swatch.factor.map(f32::to_bits),
            [1.0_f32.to_bits(); 3],
            "swatch records the source tint"
        );
        assert_eq!(
            swatch.metallic.to_bits(),
            pbr.metallic_factor().to_bits(),
            "swatch records the source metallic factor"
        );
        let channels = swatch.colour.into_iter().zip(expected);
        for (actual, wanted) in channels {
            assert!(
                (actual - wanted).abs() < tolerance,
                "slot {index}: {actual} vs {wanted}"
            );
        }
    }
    Ok(())
}

#[test]
fn solid_colours_use_the_linear_means_of_the_written_images() -> TestResult {
    check_slots(&package(TestModel::cube(), None)?, Some(CAP_MEAN))
}

#[test]
fn missing_image_leaves_only_its_slot_without_a_swatch() -> TestResult {
    check_slots(&package(TestModel::cube(), Some(CAPS))?, None)
}

const fn faces(material_id: u16, first: u32, count: u32) -> TestSubmesh {
    const INDICES_PER_FACE: u32 = 6;
    const VERTICES_PER_FACE: u32 = 4;
    TestSubmesh {
        material_id,
        node: 1,
        first_index: first * INDICES_PER_FACE,
        index_count: count * INDICES_PER_FACE,
        first_vertex: first * VERTICES_PER_FACE,
        vertex_count: count * VERTICES_PER_FACE,
    }
}

#[test]
fn mixed_uvs_suppress_the_entire_shared_slot_without_splitting_it() -> TestResult {
    let cube = TestModel::cube()
        .with_submeshes(vec![
            faces(CUBE_CAPS_MATERIAL, 0, 1),
            faces(CUBE_CAPS_MATERIAL, 1, 1),
            faces(CUBE_SIDES_MATERIAL, 2, 4),
        ])
        .with_uv(0, [0.0, f32::NAN]);
    let glb = package(cube, None)?;
    let mesh = glb.document.meshes().next().ok_or("cube mesh")?;
    let actual: Vec<_> = mesh
        .primitives()
        .map(|primitive| {
            let mapped = primitive.get(&Semantic::TexCoords(0)).is_some();
            (primitive.material().index(), mapped)
        })
        .collect();
    assert_eq!(actual, [(Some(0), false), (Some(0), true), (Some(1), true)]);
    check_slots(&glb, None)
}

fn layered_package(missing: Option<&'static str>) -> Result<CheckedGlb, Box<dyn Error>> {
    const PRIMARY: &str = "objects/test/primary.mtl";
    const WEAR: &str = "objects/test/wear.mtl";
    let caps = TestMtlMaterial::new("caps")
        .shader("HardSurface")
        .diffuse([1.0; 3])
        .specular([0.0; 3])
        .layer_with(&[("Name", "Primary"), ("Path", PRIMARY)])
        .layer_with(&[("Name", "Wear"), ("Path", WEAR)])
        .public_param("WearBlendBase", "0.25");
    let layer = |path: &str, image: &str| {
        let surface = paint("layer", image).shader("Layer");
        TestEntry::stored(format!("Data/{path}"), TestMtl::single(&surface).cryxml())
    };
    package_with_caps(
        TestModel::cube(),
        missing,
        caps,
        vec![layer(PRIMARY, CAPS), layer(WEAR, SIDES)],
    )
}

#[test]
fn solid_layered_paint_blends_both_images_and_requires_each_of_them() -> TestResult {
    // The layered bake rounds each linear blend to an 8-bit sRGB texel.
    const BAKE_TOLERANCE: f32 = 0.005;
    let [red, green, blue] = CAP_MEAN;
    let [wear_red, wear_green, wear_blue] = SIDE_MEAN;
    let blended = [(red, wear_red), (green, wear_green), (blue, wear_blue)]
        .map(|(base, wear)| base.mul_add(0.75, wear * 0.25));
    check_colours(
        &layered_package(None)?,
        [Some(blended), Some(SIDE_MEAN)],
        BAKE_TOLERANCE,
    )?;
    check_slots(&layered_package(Some(CAPS))?, None)?;
    check_colours(&layered_package(Some(SIDES))?, [None, None], 1e-6)
}
