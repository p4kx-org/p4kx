// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_assembly::ArchiveModels;
use p4kx_blender::{Manifest, PackageInfo, write_package};
use p4kx_extraction::Archive;
use p4kx_model::Transform;
use p4kx_testkit::gltf::{binary::Glb, material::AlphaMode};
use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry, TestModel, TestMtl,
    TestMtlMaterial, TestNode, check_glb, entity_schema,
};

use crate::support::{TestResult, assemble, fixture, glb_options, never};

const MODEL: &str = "Objects/Test/proxy.cgf";
const ROOT: &str = "TEST_Parent";

fn entries() -> Vec<TestEntry> {
    let attach = |name| TestLoadout::Manual(vec![TestLoadoutEntry::class("port", name)]);
    let parent = TestEntity::new(1, ROOT, "entities/parent.xml")
        .geometry(MODEL, None)
        .loadout(attach("TEST_Proxy"));
    let proxy = TestEntity::new(2, "TEST_Proxy", "entities/proxy.xml")
        .geometry(MODEL, None)
        .loadout(attach("TEST_Painted"));
    let painted = TestEntity::new(3, "TEST_Painted", "entities/painted.xml")
        .geometry(MODEL, Some("Objects/Test/paint"));
    let database = entity_schema(DataForgeBuilder::new())
        .record(parent.record())
        .record(proxy.record())
        .record(painted.record())
        .build();
    let model = TestModel::cube().with_material_library("").with_nodes(vec![
        TestNode {
            name: "Root".to_owned(),
            parent: None,
            local: Transform::IDENTITY.rows,
            kind: 2,
        },
        TestNode {
            name: "TempBox".to_owned(),
            parent: Some(0),
            local: Transform::IDENTITY.rows,
            kind: 0,
        },
    ]);
    let library = |name| TestMtl::single(&TestMtlMaterial::new(name)).cryxml();
    vec![
        TestEntry::stored("Data/Game2.dcb", database),
        TestEntry::stored(format!("Data/{MODEL}"), model.single_file().cgf()),
        TestEntry::stored("Data/Materials/material_default.mtl", library("fallback")),
        TestEntry::stored("Data/Objects/Test/paint.mtl", library("paint")),
    ]
}

fn check_meshes(bytes: &[u8], transparent: &[bool]) -> TestResult {
    let checked = check_glb(bytes)?;
    let json: serde_json::Value = serde_json::from_slice(&Glb::from_slice(bytes)?.json)?;
    assert_eq!(
        checked.document.meshes().len(),
        transparent.len(),
        "mesh count"
    );
    for (mesh, &proxy) in checked.document.meshes().zip(transparent) {
        let mut indices = 0;
        for primitive in mesh.primitives() {
            indices += primitive.indices().ok_or("indexed box")?.count();
            let material = primitive.material();
            let slot = material.index().ok_or("material")?;
            let extras = json
                .pointer(&format!("/materials/{slot}/extras"))
                .ok_or("material extras")?;
            assert_eq!(
                extras.get("p4kx_index"),
                Some(&serde_json::Value::from(slot)),
                "package slot {slot}"
            );
            assert_eq!(
                extras
                    .get("p4kx_static_overlay")
                    .and_then(serde_json::Value::as_bool),
                proxy.then_some(true),
                "overlay flag at slot {slot}"
            );
            let mode = if proxy {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            };
            assert_eq!(material.alpha_mode(), mode, "coverage mode at slot {slot}");
            let [_, _, _, alpha] = material.pbr_metallic_roughness().base_color_factor();
            assert_eq!(
                alpha,
                if proxy { 0.0 } else { 1.0 },
                "coverage at slot {slot}"
            );
        }
        assert_eq!(indices, 36, "the whole cube remains available");
    }
    Ok(())
}

#[test]
fn only_an_unassigned_child_box_is_transparent_in_scene_and_package() -> TestResult {
    let fixture = fixture(entries())?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = assemble(&archive, ROOT)?;
    let [parent, proxy, painted] = assembly.parts() else {
        return Err("expected the root, its placeholder and the painted child".into());
    };
    assert!(std::ptr::eq(
        parent.model().ok_or("root model")?,
        proxy.model().ok_or("proxy model")?,
    ));
    assert!(!parent.is_placeholder_box());
    assert!(proxy.is_placeholder_box());
    assert!(!painted.is_placeholder_box());
    assert_eq!(painted.parent(), Some(1));

    let mut scene = Vec::new();
    assembly.write_glb(&glb_options(0).with_material_indices(), &mut scene)?;
    check_meshes(&scene, &[false, true, false])?;

    let folder = tempfile::tempdir()?;
    let out = folder.path().join("package");
    let models = ArchiveModels::new(&archive);
    write_package(
        &assembly,
        &models,
        &models.textures(),
        &glb_options(0),
        &PackageInfo::default(),
        &out,
        &never,
    )?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(out.join("scene.json"))?)?;
    assert_eq!(manifest.meshes.len(), 3);
    for (mesh, proxy) in manifest.meshes.iter().zip([false, true, false]) {
        assert_eq!(mesh.triangles, 12);
        assert_eq!(mesh.instances, 1);
        let slot = mesh
            .materials
            .first()
            .ok_or("authored material or fallback")?;
        assert_eq!(slot.source_material_ids.len(), 2);
        if proxy {
            assert!(slot.archive_default);
            assert!(slot.material.is_some());
        }
        check_meshes(&fs::read(out.join(&mesh.file))?, &[proxy])?;
    }
    Ok(())
}
