// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::{ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver};
use p4kx_extraction::model::{MaterialLibrary, MaterialStatus};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_settings::ModelMaterials;
use p4kx_testkit::{
    self as testkit, ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestModel, TestMtl,
    TestMtlMaterial, TestNode, TestSubmesh,
};

use super::BoundsExclusions;
use crate::MeshNodeInput;
use crate::assembly::{
    AssemblyScene, BuildOptions, Hooks, MaterialSuppressionEffect, MaterialSuppressionReason,
};
use crate::scene::IDENTITY;

const OFFSET: f32 = 20.0;

fn model(label_name: &str) -> TestModel {
    let node = |name: &str, parent: Option<u16>, x| {
        let mut local = IDENTITY;
        local[0][3] = x;
        TestNode {
            name: name.to_owned(),
            kind: if parent.is_some() { 0 } else { 2 },
            parent,
            local,
        }
    };
    TestModel::cube()
        .with_nodes(vec![
            node("root", None, 0.0),
            node("hull", Some(0), 0.0),
            node(label_name, Some(0), OFFSET),
        ])
        .with_submeshes(vec![
            TestSubmesh {
                material_id: 1,
                node: 1,
                first_index: 0,
                index_count: 12,
                first_vertex: 0,
                vertex_count: 8,
            },
            TestSubmesh {
                material_id: 2,
                node: 2,
                first_index: 12,
                index_count: 24,
                first_vertex: 8,
                vertex_count: 16,
            },
        ])
}

fn label() -> TestMtlMaterial {
    TestMtlMaterial::new("plate")
        .shader("MeshDecal")
        .texture("TexSlot1", "$RenderToTexture")
}

fn assembly(ship: &TestModel, surface: TestMtlMaterial) -> Result<Assembly, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let entity = TestEntity::new(1, "TEST_Ship", "entities/spaceships/test_ship.xml")
        .geometry("objects/test/ship.cgf", None);
    let database = testkit::entity_schema(DataForgeBuilder::new()).record(entity.record());
    let library = TestMtl::multi(&[
        TestMtlMaterial::new("unused"),
        TestMtlMaterial::new("hull"),
        surface,
    ]);
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data\\Game2.dcb", database.build()))
        .entry(TestEntry::stored(
            "Data\\objects\\test\\ship.cgf",
            ship.cgf(),
        ))
        .entry(TestEntry::stored(
            "Data\\objects\\test\\ship.cgfm",
            ship.cgfm(),
        ))
        .entry(TestEntry::stored(
            "Data\\objects\\test\\cube.mtl",
            library.cryxml(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut resolver = LoadoutResolver::new(&forge);
    let entity = resolver.entities().find("TEST_Ship")?;
    let tree = resolver.resolve(&entity)?;
    Ok(Assembly::build(
        &tree,
        &ArchiveModels::new(&archive),
        &AssemblyOptions::default(),
    )?)
}

#[test]
fn invisible_geometry_preserves_meshes_and_suppression_without_moving_camera()
-> Result<(), Box<dyn Error>> {
    check_framing(&assembly(&model("label"), label())?)?;
    let helper = TestMtlMaterial::new("grid").shader("NoDraw");
    check_framing(&assembly(&model("BBox_hack"), helper)?)
}

fn check_framing(ship: &Assembly) -> Result<(), Box<dyn Error>> {
    let hooks = Hooks {
        cancelled: &|| false,
        progress: &|_| {},
    };
    for materials in [ModelMaterials::Colours, ModelMaterials::Textures] {
        let options = BuildOptions {
            materials,
            textures: None,
        };
        let observed = AssemblyScene::build_observed(ship, &options, &hooks)?;
        let ordinary = AssemblyScene::build(ship, &options, &hooks)?;
        assert_eq!(observed.bounds(), ordinary.bounds());
        assert_eq!(observed.draws(), ordinary.draws());
        assert!(observed.vertices().iter().any(|v| v[0] > OFFSET));
        assert_eq!(observed.indices().len(), 36);
        assert!(observed.bounds_of(false).max[0] < 3.0);
        let piece = observed.placed_inputs().next().ok_or("missing hull")?;
        assert!(piece.bound_mesh_nodes().map(MeshNodeInput::node).eq([1]));
        assert!(piece.drawn_mesh_nodes().map(MeshNodeInput::node).eq([1]));
        assert!(
            observed
                .material_suppressions()
                .map(|m| (m.slot(), m.reason(), m.effect()))
                .eq([(
                    2,
                    MaterialSuppressionReason::Hidden,
                    MaterialSuppressionEffect::DrawRange
                )])
        );
    }
    Ok(())
}

#[test]
fn every_instance_must_bind_the_entire_mesh_as_a_runtime_decal() -> Result<(), Box<dyn Error>> {
    const NO_EXCLUSIONS: &[usize] = &[];

    let ship = assembly(&model("label"), label())?;
    let root = ship.parts().first().ok_or("missing root")?;
    let model = root.model().ok_or("missing model")?;
    let mut decals = BoundsExclusions::new(model, 0, root.materials());
    decals.retain_shared(root.materials());
    assert_eq!(decals.ordinals(), [1]);
    let paint = TestMtl::single(&TestMtlMaterial::new("paint"));
    decals.retain_shared(&MaterialStatus::Loaded(MaterialLibrary::parse(
        "paint",
        &paint.cryxml(),
    )?));
    assert_eq!(decals.ordinals(), NO_EXCLUSIONS);
    let mut unknown = BoundsExclusions::new(model, 0, root.materials());
    unknown.retain_shared(&MaterialStatus::Unnamed);
    assert_eq!(unknown.ordinals(), NO_EXCLUSIONS);
    let all = TestMtl::single(&label());
    let hidden = MaterialStatus::Loaded(MaterialLibrary::parse("all", &all.cryxml())?);
    assert_eq!(
        BoundsExclusions::new(model, 0, &hidden).ordinals(),
        NO_EXCLUSIONS
    );
    Ok(())
}

#[test]
fn a_runtime_decal_drawn_on_a_hull_mesh_cannot_remove_the_hull_from_bounds()
-> Result<(), Box<dyn Error>> {
    let mixed = assembly(&TestModel::cube(), label())?;
    let root = mixed.parts().first().ok_or("missing mixed root")?;
    let model = root.model().ok_or("missing mixed model")?;
    let level = model.nearest_lod(0);
    let mesh = level
        .and_then(|lod| lod.meshes.first())
        .ok_or("missing mixed mesh")?;
    assert_eq!(mesh.submeshes.len(), 2);
    assert!(!super::excluded(&model.nodes, mesh, root.materials()));
    Ok(())
}

#[test]
fn a_box_helper_needs_the_exact_node_name_and_no_draw_shader() -> Result<(), Box<dyn Error>> {
    for (name, shader) in [("bbox_hack", "Illum"), ("bbox_hack_extra", "NoDraw")] {
        let ship = assembly(&model(name), TestMtlMaterial::new("other").shader(shader))?;
        let root = ship.parts().first().ok_or("missing root")?;
        let model = root.model().ok_or("missing model")?;
        let exclusions = BoundsExclusions::new(model, 0, root.materials());
        assert_eq!(exclusions.ordinals(), [] as [usize; 0], "{name} {shader}");
    }
    Ok(())
}
