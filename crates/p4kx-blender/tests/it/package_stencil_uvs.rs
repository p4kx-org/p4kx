// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_assembly::ArchiveModels;
use p4kx_blender::{Manifest, PackageInfo};
use p4kx_extraction::Archive;
use p4kx_testkit::gltf::Semantic;
use p4kx_testkit::{
    DataForgeBuilder, SplitDds, TestEntity, TestEntry, TestModel, TestMtl, TestMtlMaterial,
    TestNormals, TestTextureFormat,
};

use crate::support::{self, TestResult};

const CLASS: &str = "TEST_StencilShip";
const MODEL: &str = "Objects/Test/ship.cgf";
const MASK: &str = "objects/test/hull_mask.dds";

fn entries() -> Vec<TestEntry> {
    let ship =
        TestEntity::new(1, CLASS, "entities/ship.xml").geometry(MODEL, Some("Objects/Test/ship"));
    let database = p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(ship.record())
        .build();
    let model = TestModel::cube()
        .with_normals(TestNormals::Compressed)
        .with_second_uvs([[0.5, 0.25], [0.75, 0.5], [0.0, 0.0], [1.0, 0.0]].repeat(6))
        .single_file();
    let stencil = TestMtlMaterial::new("hull")
        .shader("HardSurface")
        .string_gen_mask("%STENCIL_MAP%VERTCOLORS")
        .public_param("UseUV2ForStencil", "1")
        .texture("TexSlot7", MASK);
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        stencil,
        TestMtlMaterial::new("unmarked"),
    ]);
    let mask = SplitDds::new(TestTextureFormat::LegacyBgra8, 4, 4).mips(1);
    vec![
        TestEntry::stored("Data/Game2.dcb", database),
        TestEntry::stored(format!("Data/{MODEL}"), model.cgf()),
        TestEntry::stored("Data/Objects/Test/ship.mtl", library.cryxml()),
        TestEntry::stored(format!("Data/{MASK}"), mask.merged_bytes()),
    ]
}

#[test]
fn package_stencil_uvs_bind_only_the_surface_requesting_the_second_set() -> TestResult {
    let fixture = support::fixture(entries())?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = support::assemble(&archive, CLASS)?;
    let models = ArchiveModels::new(&archive);
    let folder = tempfile::tempdir()?;
    let package = folder.path().join("package");
    p4kx_blender::write_package(
        &assembly,
        &models,
        &models.textures(),
        &support::glb_options(0),
        &PackageInfo::default(),
        &package,
        &support::never,
    )?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(package.join("scene.json"))?)?;
    let file = &manifest.meshes.first().ok_or("manifest mesh")?.file;
    let glb = p4kx_testkit::check_glb(&fs::read(package.join(file))?)?;
    let mesh = glb.document.meshes().next().ok_or("GLB mesh")?;
    let mut primitives = mesh.primitives();
    let hull = primitives.next().ok_or("hull")?;
    let plain = primitives.next().ok_or("unmarked")?;
    let primary = hull.get(&Semantic::TexCoords(0)).ok_or("primary UV")?;
    let second = hull.get(&Semantic::TexCoords(1)).ok_or("stencil UV")?;
    assert_eq!(primary.count(), second.count());
    assert_eq!(glb.floats(&second).get(..2), Some([0.5, 0.25].as_slice()));
    assert!(
        plain.get(&Semantic::TexCoords(1)).is_none(),
        "unmarked surface"
    );
    assert_eq!(
        plain
            .get(&Semantic::TexCoords(0))
            .ok_or("plain UV")?
            .index(),
        primary.index()
    );
    Ok(())
}
