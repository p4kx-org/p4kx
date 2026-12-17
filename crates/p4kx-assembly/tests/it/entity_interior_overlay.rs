// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{
    ArchiveModels, Assembly, AssemblyOptions, EntityInterior, InteriorOptions, LoadoutResolver,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{
    DataForgeBuilder, SOC_IDENTITY, TestContainer, TestEntity, TestEntry, TestModel, TestNode,
    TestObjectContainer, TestPort, TestSoc, entity_schema,
};

use crate::assembly_support::{TestResult, fixture};

const ROOM: &str = "ObjectContainers/bridge.socpak";
const OVERLAY: &str = "objects/gauge_lights.cgf";

fn hull() -> TestModel {
    let node = |name: &str, parent, kind, x| {
        let mut local = p4kx_model::Transform::IDENTITY.rows;
        local[0][3] = x;
        TestNode {
            name: name.into(),
            parent,
            kind,
            local,
        }
    };
    TestModel::cube().with_nodes(vec![
        node("root", None, 2, 0.0),
        node("mesh", Some(0), 0, 0.0),
        node("room", Some(0), 2, 8.0),
        node("instrument", Some(0), 2, 2.0),
    ])
}

fn entries() -> Vec<TestEntry> {
    let owner = TestEntity::new(1, "TEST_Owner", "entities/owner.xml")
        .geometry("objects/hull.cgf", None)
        .port(
            TestPort::new("port")
                .helper("instrument", [0.0; 3], [0.0; 3])
                .default_item(2),
        )
        .object_container(ROOM, "room", [0.0; 3], [0.0; 3])
        .object_container(ROOM, "room", [1.0, 0.0, 0.0], [0.0; 3]);
    let instrument =
        TestEntity::new(2, "TEST_Gauge", "entities/gauge.xml").geometry("Objects/Gauge.cgf", None);
    let db = entity_schema(DataForgeBuilder::new())
        .record(owner.record())
        .record(instrument.record());
    let mut matched = SOC_IDENTITY;
    matched[0][3] = 2.0;
    let mut other = matched;
    other[0][3] = 3.0;
    let unrelated = "objects/other/gauge_lights.cgf";
    let soc = TestSoc::new()
        .model(OVERLAY)
        .model(unrelated)
        .object(0, matched)
        .object(0, other)
        .object(1, matched);
    let desc = TestObjectContainer::new("bridge").stream("bridge.soc");
    let archive = TestContainer::new()
        .entry(TestEntry::stored("bridge.xml", desc.xml()))
        .entry(TestEntry::stored("bridge.soc", soc.bytes()));
    let mut entries = vec![
        TestEntry::stored("Data/Game2.dcb", db.build()),
        TestEntry::stored(format!("Data/{ROOM}"), archive.build()),
    ];
    for (path, model) in [
        ("objects/hull.cgf", hull()),
        ("Objects/Gauge.cgf", TestModel::cube()),
        (OVERLAY, TestModel::cube()),
        (unrelated, TestModel::cube()),
    ] {
        entries.push(TestEntry::stored(format!("Data/{path}"), model.cgf()));
        entries.push(TestEntry::stored(format!("Data/{path}m"), model.cgfm()));
    }
    entries
}

#[test]
fn only_a_matching_mesh_in_the_instrument_frame_is_rebased() -> TestResult {
    let input = fixture(entries())?;
    let archive = Archive::open(&input.path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut resolver = LoadoutResolver::new(&forge);
    let record = resolver.entities().find("TEST_Owner")?;
    let tree = resolver.resolve(&record)?;
    let models = ArchiveModels::new(&archive);
    let assembly = Assembly::build(&tree, &models, &AssemblyOptions::default())?;
    let interior = EntityInterior::build(&archive, &assembly, &tree, &InteriorOptions::default())?;
    assert_eq!(interior.containers().len(), 2);
    for (room, expected) in interior
        .containers()
        .iter()
        .zip([[-6.0, 3.0, 2.0], [2.0, 3.0, 2.0]])
    {
        let parts: Vec<_> = room
            .interior()
            .parts()
            .iter()
            .filter(|part| part.model().is_some())
            .collect();
        assert_eq!(parts.len(), expected.len());
        for (part, x) in parts.iter().zip(expected) {
            assert_eq!(part.local(), part.world());
            assert!(
                (part.local().translation()[0] - x).abs() < 1e-5,
                "{}",
                part.name()
            );
        }
    }
    Ok(())
}
