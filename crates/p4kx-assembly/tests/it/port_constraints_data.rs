// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Port constraints and static attachment transforms.

use std::error::Error;

use p4kx_assembly::{Assembly, EntityNode, LoadoutResolver, Placement, PortDefinition};
use p4kx_dataforge::DataForge;
use p4kx_extraction::Archive;
use p4kx_gltf::GlbOptions;
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestEntry, TestModel, TestNode, TestPort};

use crate::assembly_support::{assemble, fixture};

type TestResult = Result<(), Box<dyn Error>>;

fn resolve(ports: Vec<TestPort>) -> Result<EntityNode, Box<dyn Error>> {
    let ship = ports.into_iter().fold(
        TestEntity::new(0x1000, "TEST_Ship", "entities/test_ship.xml"),
        TestEntity::port,
    );
    let bytes = p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(ship.record())
        .build();
    let forge = DataForge::open(&bytes)?;
    let mut resolver = LoadoutResolver::new(&forge);
    let entity = resolver.entities().find("TEST_Ship")?;
    Ok(resolver.resolve(&entity)?)
}

fn definition<'n>(node: &'n EntityNode, port: &str) -> Result<&'n PortDefinition, Box<dyn Error>> {
    node.ports()
        .iter()
        .find(|candidate| candidate.name() == port)
        .and_then(|candidate| candidate.definition())
        .ok_or_else(|| format!("no definition of {port}").into())
}

#[test]
fn the_entity_attachment_flag_is_read_as_stored() -> TestResult {
    let ship = resolve(vec![
        TestPort::new("gimbal").entity_attachment(true),
        TestPort::new("fixed").entity_attachment(false),
        TestPort::new("plain"),
        TestPort::new("bone").helper("hardpoint_bone", [0.0; 3], [0.0; 3]),
    ])?;
    assert!(definition(&ship, "gimbal")?.no_rotation(), "gimbal");
    assert!(!definition(&ship, "fixed")?.no_rotation(), "entity, unset");
    assert!(!definition(&ship, "plain")?.no_rotation(), "plain");
    assert!(!definition(&ship, "bone")?.no_rotation(), "bone");
    Ok(())
}

#[test]
fn the_detach_direction_is_read_as_stored() -> TestResult {
    let ship = resolve(vec![
        TestPort::new("pod").detach_direction([0.0, -1.0, 0.5]),
        TestPort::new("plain"),
    ])?;
    assert_eq!(
        definition(&ship, "pod")?.detach_direction(),
        [0.0, -1.0, 0.5]
    );
    assert_eq!(definition(&ship, "plain")?.detach_direction(), [0.0; 3]);
    Ok(())
}

#[test]
fn the_tags_of_a_port_are_read_as_stored() -> TestResult {
    let ship = resolve(vec![
        TestPort::new("rack").tags("Missile Rack", "$Paint_Base"),
    ])?;
    let rack = definition(&ship, "rack")?;
    assert_eq!(rack.port_tags(), "Missile Rack");
    assert_eq!(rack.required_tags(), "$Paint_Base");
    Ok(())
}

#[test]
fn a_static_attachment_with_no_rotation_takes_the_rotated_port_node() -> TestResult {
    let fixture = fixture(p4kx_testkit::static_relay_entries())?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = assemble(&archive, "TEST_Relay", 0)?;
    let attached = assembly
        .part_at("slot")
        .ok_or("attached fuse at static slot")?;
    assert_eq!(
        attached.placement(),
        &Placement::PortNode,
        "the model's slot node supplies the placement"
    );
    assert_eq!(
        attached.world().rows,
        [
            [0.0, -1.0, 0.0, 9.0],
            [0.0, 0.0, -1.0, 7.0],
            [1.0, 0.0, 0.0, 16.0],
        ],
        "the static fuse composes the frame's X rotation with the socket's Z rotation and offset"
    );
    verify_glb_socket(&assembly)
}

fn verify_glb_socket(assembly: &Assembly) -> TestResult {
    let mut bytes = Vec::new();
    assembly.write_glb(&GlbOptions::default(), &mut bytes)?;
    let glb = p4kx_testkit::check_glb(&bytes)?;
    let relay = glb
        .document
        .nodes()
        .find(|node| node.name() == Some("TEST_Relay"))
        .ok_or("static GLB relay node")?;
    let fuse = relay
        .children()
        .find(|node| node.name() == Some("slot/TEST_Fuse"))
        .ok_or("GLB fuse attached to its relay")?;
    let model_root = fuse
        .children()
        .find(|node| node.name() == Some("cube"))
        .ok_or("the authored fuse model root is below its attachment")?;
    assert!(
        model_root
            .children()
            .any(|node| node.name() == Some("cube_mesh") && node.mesh().is_some()),
        "the attached model retains its drawable geometry"
    );

    // glTF columns are the original Z-up basis and translation expressed in Y-up axes.
    let expected = [
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
        [9.0, 16.0, -7.0, 1.0],
    ];
    let matrix = fuse.transform().matrix();
    assert!(
        matrix
            .into_iter()
            .flatten()
            .zip(expected.into_iter().flatten())
            .all(|(actual, wanted)| (actual - wanted).abs() < 1e-5),
        "the full socket transform reaches GLB: {matrix:?}"
    );
    Ok(())
}

const SENSOR_POSITION: [f32; 3] = [0.0, -30.0, 5.0];
const SENSOR_TURN: [f32; 3] = [0.0, 0.0, 180.0];

fn sensor_entries(node_turn: [f32; 3]) -> Vec<TestEntry> {
    const SENSOR: u128 = 2;
    const LOCAL: [f32; 3] = [0.0, 2.7, -0.95];
    const FULL: [f32; 3] = [0.0, -27.0, 4.0];
    let sensor = TestEntity::new(SENSOR, "TEST_Sensor", "entities/sensor.xml");
    let mut ship =
        TestEntity::new(1, "TEST_Ship", "entities/ship.xml").geometry("objects/ship.cgf", None);
    let mut nodes = vec![TestNode {
        name: "body".into(),
        parent: None,
        local: p4kx_assembly::offset_transform([0.0, -3.0, 1.0], [0.0; 3]).rows,
        kind: 2,
    }];
    for (name, helper, position, rotation, local) in [
        ("duplicate", "absent", SENSOR_POSITION, SENSOR_TURN, LOCAL),
        ("rotated", "absent", SENSOR_POSITION, [0.0; 3], LOCAL),
        ("shifted", "absent", [0.0, -20.0, 5.0], SENSOR_TURN, LOCAL),
        ("explicit", "explicit", SENSOR_POSITION, SENSOR_TURN, LOCAL),
        ("unnamed", "", SENSOR_POSITION, SENSOR_TURN, LOCAL),
        ("zero", "absent", [0.0; 3], SENSOR_TURN, [0.0, 3.0, -1.0]),
        ("full", "", SENSOR_POSITION, node_turn, [0.0, -27.01, 4.0]),
        ("other_turn", "", SENSOR_POSITION, [0.0; 3], FULL),
        ("other_pose", "", [0.0, -30.5, 5.0], SENSOR_TURN, FULL),
        ("named", "named", SENSOR_POSITION, SENSOR_TURN, FULL),
        ("fallback", "missing", SENSOR_POSITION, SENSOR_TURN, FULL),
        ("origin", "", [0.0; 3], SENSOR_TURN, [0.0, 3.0, -1.0]),
    ] {
        ship = ship.port(
            TestPort::new(name)
                .helper(helper, position, rotation)
                .default_item(SENSOR),
        );
        nodes.push(TestNode {
            name: name.into(),
            parent: Some(0),
            local: p4kx_assembly::offset_transform(local, node_turn).rows,
            kind: 2,
        });
    }
    let forge = p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(ship.record())
        .record(sensor.record())
        .build();
    let model = TestModel::cube().with_nodes(nodes).helpers_only();
    vec![
        TestEntry::stored("Data/Game2.dcb", forge),
        TestEntry::stored("Data/objects/ship.cgf", model.cgf()),
    ]
}

#[test]
fn an_unrotated_port_can_repeat_the_full_node_translation() -> TestResult {
    let fixture = fixture(sensor_entries([0.0; 3]))?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = assemble(&archive, "TEST_Ship", 0)?;
    let port = assembly.part_at("full").ok_or("sensor")?;
    assert_eq!(port.placement(), &Placement::PortNode);
    assert_eq!(port.world().translation(), SENSOR_POSITION);
    Ok(())
}

#[test]
fn a_fallback_node_can_repeat_the_declared_port_pose() -> TestResult {
    let fixture = fixture(sensor_entries(SENSOR_TURN))?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = assemble(&archive, "TEST_Ship", 0)?;

    for (name, position, rotation) in [
        ("duplicate", SENSOR_POSITION, SENSOR_TURN),
        ("rotated", [0.0, 29.7, 5.05], SENSOR_TURN),
        ("shifted", [0.0, 19.7, 5.05], [0.0; 3]),
        ("explicit", [0.0, 29.7, 5.05], [0.0; 3]),
        ("unnamed", [0.0, 29.7, 5.05], [0.0; 3]),
        ("zero", [0.0; 3], [0.0; 3]),
        ("full", SENSOR_POSITION, SENSOR_TURN),
        ("other_turn", [0.0, 0.0, 10.0], SENSOR_TURN),
        ("other_pose", [0.0, 0.5, 10.0], [0.0; 3]),
        ("named", [0.0, 0.0, 10.0], [0.0; 3]),
        ("fallback", [0.0, 0.0, 10.0], [0.0; 3]),
        ("origin", [0.0; 3], [0.0; 3]),
    ] {
        let actual = assembly.part_at(name).ok_or("sensor")?.world();
        let wanted = p4kx_assembly::offset_transform(position, rotation);
        assert!(
            actual
                .rows
                .iter()
                .flatten()
                .zip(wanted.rows.into_iter().flatten())
                .all(|(a, b)| (a - b).abs() < 1e-5),
            "{name} sensor has {actual:?}, expected {wanted:?}"
        );
    }
    Ok(())
}
