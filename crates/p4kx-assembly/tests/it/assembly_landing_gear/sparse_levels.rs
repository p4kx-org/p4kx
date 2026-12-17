// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Missing joints in a landing gear with levels 0, 1 and 3.

use p4kx_assembly::Part;
use p4kx_extraction::Archive;
use p4kx_model::Transform;
use p4kx_testkit::{LANDING_GEAR_SHIP, TestEntry, TestModel, TestNode, TestSubmesh};

use crate::assembly_support::{self, TestResult};

fn gear(links: &[u16]) -> TestModel {
    let nodes = (0_u16..3)
        .map(|node| TestNode {
            name: format!("link_{node}"),
            parent: node.checked_sub(1),
            local: Transform::IDENTITY.rows,
            kind: 0,
        })
        .collect();
    // Each link occupies two faces of the test cube.
    let faces = links
        .iter()
        .map(|&node| TestSubmesh {
            material_id: 1,
            node,
            first_index: 12 * u32::from(node),
            index_count: 12,
            first_vertex: 8 * u32::from(node),
            vertex_count: 8,
        })
        .collect();
    TestModel::cube().with_nodes(nodes).with_submeshes(faces)
}

fn check_selection(level_one: &TestModel, expected: u32) -> TestResult {
    let base = gear(&[0, 1, 2]);
    let mut entries = p4kx_testkit::landing_gear_entries();
    entries.retain(|entry| !entry.path().starts_with(r"Data\Objects\Test\gear."));
    entries.extend([
        TestEntry::stored(r"Data\Objects\Test\gear.cgf", base.cgf()),
        TestEntry::stored(r"Data\Objects\Test\gear.cgfm", base.cgfm()),
        TestEntry::stored(r"Data\Objects\Test\gear_lod1.cgfm", level_one.cgfm()),
        TestEntry::stored(r"Data\Objects\Test\gear_lod3.cgfm", gear(&[0, 2]).cgfm()),
    ]);
    let fixture = assembly_support::fixture(entries)?;
    let archive = Archive::open(&fixture.path)?;
    let assembly = assembly_support::assemble(&archive, LANDING_GEAR_SHIP, 3)?;
    let model = assembly
        .part_at("landing_gear/hardpoint_gear_front")
        .and_then(Part::model)
        .ok_or("front gear model")?;
    let [lod] = model.lods.as_slice() else {
        return Err("expected one gear level".into());
    };
    assert_eq!(lod.level, expected, "front gear with no level 2");
    assert_eq!(
        lod.meshes.iter().any(|mesh| mesh.node == 1),
        expected != 3,
        "only the accepted repair should render the middle joint"
    );
    Ok(())
}

#[test]
fn the_nearest_intact_level_restores_the_missing_joint() -> TestResult {
    check_selection(&gear(&[0, 1, 2]), 1)
}

#[test]
fn a_second_missing_joint_falls_back_to_the_base() -> TestResult {
    check_selection(&gear(&[0, 2]), 0)
}

#[test]
fn a_finer_level_with_invalid_primary_uvs_is_rejected() -> TestResult {
    check_selection(&gear(&[0, 1, 2]).with_uv(0, [f32::INFINITY, 0.5]), 3)
}
